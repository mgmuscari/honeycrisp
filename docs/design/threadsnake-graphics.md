# Threadsnake graphics: fast enough to animate

**Status:** ACCEPTED (2026-10-18) · **Weight:** design (new public ROM
APIs: a `bytearray` type, block `peek`/`poke`, `iigs.blit`) · **Test
command:** `scripts/gate.sh` (release, ROMs linked), plus the
measurements below re-run, before and after.

## Situation

Tier 1 is done (T1–T7: containers through ProDOS writes). The `iigs`
module draws on super hi-res (SHR) with plot, line, rect, fill, clear,
palette and scb. Agents and Maddy both found it **too slow to animate**
smoothly.

Measured on 2026-10-18 with `examples/tsrun.rs` (0.2.4 tree). Each row is
frames per call, with the Python loop's own cost subtracted. One frame is
1/60 s; the emulator counts about 37,000 CPU cycles in one.

| Call | Frames | Per frame |
|---|---|---|
| Python loop iteration (`for … pass`) | 0.015 | ~65 |
| `poke(a, v)` / `peek(a)` | 0.03 | ~30 |
| `iigs.plot` / `iigs.pixel` | 0.14 | ~7 |
| `iigs.fill`, 8×8 | 0.22 | ~4.5 |
| `iigs.fill`, 40×40 | 0.67 | 1.5 |
| `iigs.line`, 100 px | 0.68 | 1.5 |
| `iigs.fill`, full screen | 7.4 | — |
| `iigs.clear` | 5.9 | — |

What the numbers say:

1. **Pixels are cheap; calls are expensive.** A full-screen fill costs
   about 5 cycles a pixel, which is good 65816 code. But every `iigs.*`
   call pays about 5,000 to 9,000 cycles before it draws anything: 4 to 6
   times a builtin `poke`, which already includes Python's own call path.
   A frame holds only about 7 `plot`s or 4 small fills. Part 1 (with the
   profile) says where those cycles go.
2. **There's nowhere to keep pixels.** Threadsnake's `str` holds bytes
   but is immutable, and there is no `bytearray`. A program that wants to
   build a frame off-screen and copy it in (Maddy, 2026-10-18) can't. Its
   only route to memory is one `poke` per byte, at about 30 a frame.
3. **The hardware has its own ceiling.** SHR lives in bank `$E1`, the
   1 MHz side. A full 32,000-byte screen is at least about 32 ms to write
   whatever the code: about 2 frames, so full-screen redraws top out near
   30 fps. Smooth IIgs animation redraws only what changed (dirty
   rectangles and sprites), and uses palette and SCB changes, which cost
   almost nothing. The design aims at those patterns, not at faster
   full-screen copies.

## Proposal

Four parts, in order of value per byte of ROM. Each is a unit with its own
before-and-after measurement. Parts 1 and 4 change no public API.

### Part 1. Cut the per-call overhead of `iigs.*`

**Profiled** (2026-10-18; each instruction's cycles charged to its ROM
routine, 2,000 calls, the empty loop's 1,055 cycles subtracted):

| Call | Net cycles | Where they go |
|---|---|---|
| `poke(768, 3)` | 1,270 | bi_poke 456 (int and address checks), LOAD_GLOBAL 160 (site-cached), the call ~300 |
| `iigs.plot(10, 10, 3)` | 4,200 | **attribute lookup 2,313**, dropping the null self 428, drawing 431 |
| `iigs.fill(8, 8, 15, 15, 3)` | 9,990 | attribute lookup 2,313, null self 632, ig_args 1,524, ig_dsync 128, ig_fill 4,052 (of which per-row ticks 1,153) |

The drawing itself is about 430 cycles for plot and 2,300 for an 8×8 fill.
The rest is overhead, from four sources:
- **A. A module attribute re-hashes its name on every call** (~2,300). The
  attribute lookup (`op_load_method`, methods.s:445) reaches
  `mo_getattr` (modules.s:910), which hashes the name byte by byte
  (`gl_key`, modules.s:116: djb2 at ~230 cycles a character; "plot"
  costs 934), then finds and compares it in the module's table (`gl_find`,
  modules.s:154). Globals have a per-site cache (160 cycles); module
  attributes have none. Every module call pays this, `math` too.
- **B. Dropping the null self moves every argument** (~100 an argument).
  The attribute lookup leaves `[f, 0, args…]`; `mc_self`'s loop
  (methods.s:1283) copies each argument down one slot.
- **C1. fill, line and rect parse their arguments generically**
  (`ig_args`, iigs.s:138, ~300 an argument): a spec-table interpreter with
  its state in long-addressed variables, checking keywords, defaults and
  voices for five plain ints. `plot` already has a fast path that skips it
  (iigs.s:433).
- **C2. The frame clock is sampled every row** (`ig_dtick`, iigs.s:2918
  and 2949, 144 a row). With `import iigs`, each row reads `$C02E`, a
  slow I/O access, though an 8-pixel row takes a tiny fraction of a
  frame.

The fixes, with estimated savings:
- **A:** a site cache for the attribute lookup on a module, keyed on the
  module's dict and its version: a hit pushes the function directly.
  ~2,100 a call, for every module. (Cheaper partial fix: keep each
  name's hash in the name table, ~930. Either way, test for a module
  first in `mt_data`, ~100.)
- **B:** CPython 3.11's layout, `[0, f, args…]` for no method: the call
  runs `f` in place and drops one cell after. O(1): ~350 (plot) to ~550
  (fill).
- **C1:** fast paths in fill, line and rect like plot's: five plain small
  ints, no keywords, stored straight. ~1,300 a call.
- **C2:** tick by work done (every ~16 rows, or by a byte budget), not
  every row; the entry's sync already sampled. ~1,100 on an 8×8 fill,
  ~5,600 on 40×40, ~27,000 on a full screen.

**Expected result:** A, B and C1 take plot from ~4,200 to ~1,700 cycles
(poke plus the drawing), about 20 a frame. With C2, an 8×8 fill goes from
~10,000 to ~4,000. A and B speed up every method and module call in
Threadsnake, not just graphics, so the oracle and the corpus suites are
their real test.

**Rule:** behaviour is unchanged. Every existing iigs test, the oracle,
the clipping and refusal pins, and the frame-clock (#69, #72, #75)
semantics hold. The cache must be invalidated by any write to the
module's dict (`iigs.plot = f` takes effect at once), pinned by an oracle
case CPython runs too. C2 keeps the clock's guarantee that a sample
happens well under a frame apart, so the work budget comes from the worst
row's cost.

**Targets:** `iigs.plot` ≤ 2,000 cycles; an 8×8 fill ≤ 4,500; no oracle or
corpus result changes.

### Part 2. `bytearray`: a place to keep pixels

A CPython-compatible subset, so the oracle can check it like any other
type:
- `bytearray(n)` (zeros), `bytearray(s)` (from a str, Threadsnake's
  bytes), `bytearray(iterable of ints)`;
- `len`, `b[i]` (an int), `b[i] = v` (0–255, else ValueError);
- slices: `b[i:j]` (a new bytearray), and `b[i:j] = other` from a
  bytearray or str **of the same length**. CPython allows a resize here.
  Threadsnake refuses it with ValueError, a deviation, so a framebuffer
  never moves under a program;
- `b * n`, `b + c`, `==`, iteration, `in`, `bytes`-style repr
  (`bytearray(b'\x00\x11')`);
- native fills, the fast path: `b[i:j] = bytearray([v]) * (j - i)` is
  recognised by nothing special. Instead, slice assignment and `*` are
  native block operations (MVN), so that idiom runs at memory speed.

Not in this part: `bytes` as a separate type (Threadsnake's `str` already
is bytes; the oracle's CPython side sees `str`), `memoryview`, `bytearray`
methods beyond `append`/`extend`/`pop`/`clear`/`copy`, `bytearray.hex`.
Each is a deviation line.

Heap cost: a 32,000-byte framebuffer is one object, about 4% of a 1 MB
machine's heap.

### Part 3. Block `peek` and `poke`

- `poke(address, data)`, where data is a bytearray or a str: writes
  `len(data)` bytes from `address`, one MVN. `poke(address, byte)` is
  unchanged.
- `peek(address, n)` returns a new bytearray of the `n` bytes from
  `address`. `peek(address)` is unchanged.
- **The same refusals as today:** the protected ranges in the agent's
  reference (zero page, the stacks, banks `$02`–`$04` and the VM's own,
  the I/O page) are refused with ValueError naming the range, checked for
  the whole span before any byte moves.
- **Cost target:** at most 2 cycles a byte to fast RAM plus a fixed
  ~1,500 per call. To `$E1`, whatever the 1 MHz side allows (the
  measurement reports it).

### Part 4. Drawing from a buffer, and timing

- `iigs.blit(x, y, w, h, data, key=None)` draws a `w`×`h` bitmap of SHR
  pixels from `data` (a bytearray or str, packed as the screen packs
  them: two pixels a byte in 320 mode, four in 640), clipped like `fill`.
  With `key` set (a colour 0–15), pixels of that colour are transparent:
  a sprite. **x must be even in 320 mode** (a multiple of 4 in 640), so
  rows copy as whole bytes; an odd x raises ValueError. That's a
  deviation-free choice, since there's no CPython counterpart.
- `iigs.copy(x0, y0, x1, y1, dx, dy)` moves a rectangle of the screen:
  scrolling, without a round trip through Python.
- `iigs.vbl()` returns at the start of the next vertical blank, so a
  program can draw while the beam is off the screen and not tear.
- `iigs.ticks()` returns the frames (60ths of a second) since power-on,
  so a program can time its own frames. There's no `time` module, and
  the boids run's agent spent about 15 steps building both from `$C019`
  and `$C02E` peeks.
- Palette and SCB changes need no new API (`palette`, `scb` exist). The
  reference gains a few lines on colour cycling and per-line palettes, the
  cheap IIgs animations.

**Targets:** a 16×16 masked sprite in under 3,000 cycles (10+ a frame
beside the moves); a full-width 8-line scroll in under a frame.

### Part 5. Compiled sprites (U8; Maddy, 2026-10-18)

blit's keyed draw floors at ~25 cycles a byte (a table-driven mask per
byte). The 65816 answer is code made from the sprite's own bytes, so
each pixel costs one store.

- `s = iigs.sprite(w, h, data, key=None)` takes w, h, data and key as
  blit does. It compiles once, for the mode of line 0 at that moment,
  and returns a sprite: a new heap type, `type(s).__name__ == 'sprite'`.
  `iigs.draw(s, x, y)` draws it. This is a module function rather than
  `s.draw`: it takes U1-A's module-attribute fast path, and no method
  row is added (reviewer #18, #3.2).
- **The object** (TY_SPRITE, which the collector never scans) holds the
  w, h, key and mode, a **snapshot** of the data's bytes taken at
  compile time (so a bytearray changed later changes neither path), and
  the code. Its size is counted in one pass before the allocation and
  checked after the emit. Over one bank: ValueError. The collector
  never moves an object (gc.s), and the code is position-independent
  anyway: long,X addressing only, with no reference to itself.
- **The code** runs with X = the sprite's top-left byte offset in the
  screen. Every instruction is one of these templates, at 16-bit M and
  X throughout (reviewer #18.1):
  - a prologue: `REP #$30`;
  - each byte pair: opaque `LDA #v; STA $E1xxxx,X`; partly keyed
    `LDA $E1xxxx,X; AND #keep; ORA #v; STA $E1xxxx,X`; wholly keyed,
    nothing;
  - `JSL` to the frame clock's tick, after a row once ~6,000 cycles of
    stores have been emitted since the last, so the clock's guarantee
    holds at any size (Part 1's Rule);
  - `RTL`.

  keep and v come from blit's own tables (bl_keep, bl_vk) for the key
  and mode, so the bytes stored are blit's by construction. A row with
  an odd number of bytes ends with a pair whose second byte is kept.
  That byte, one past the sprite's row, is read and written back
  unchanged.
- **mask= (Maddy, 2026-10-18: alpha).** `iigs.sprite(..., mask=m)`
  takes m (a str or bytearray, the same size and packing as data) in
  place of key. Giving both is a ValueError. A pixel shows where its
  mask pixel is nonzero, so the sprite can use all 16 colours. It
  compiles to the same templates: keep is bl_keep's for key 0 of the
  mask's byte, and v is the data's bits outside keep. The draw costs the
  same as a keyed one. The mask is copied with the data. The fallback is
  blit's own path (mode, alignment, clipping, errors) with one extra row
  loop (sprite.s sp_mloop, picked at blit.s bl_core's draw by sp_mk).
  blit gains no mask= of its own: that's the smaller change, and it
  leaves blit's API alone. Pinned against a Rust model of the mask, in
  both modes, under torture.
- **The compiled path runs only when** the sprite is wholly on the
  screen, x is whole bytes, and line y is in the compiled mode.
  Otherwise draw is `blit(x, y, w, h, snapshot, key)`, which has the
  same behaviour, clipping and errors (in blit's words) and is only
  slower.
- **Pins:** draw and blit leave identical screens for random sprites,
  keyed and plain, in both modes, at several positions, off each edge,
  and after a mode change. The snapshot holds after the source is
  mutated. The CPU itself decodes the emitted code as it runs, and only
  template instructions at M = X = 0, ending at the object's RTL, are
  allowed. The clock's gap is checked on the largest sprite. Torture
  runs with sprites alive. help and reference lines are pinned.
- **Target:** a 16×16 keyed sprite in ≤ 3,000 cycles net; the plain one
  lower.

## Consequences

- **New public API in ROM,** documented in the agent's reference
  (8,000-byte cap: it needs about 400 bytes, so something there gets
  tighter) and in help()'s table (every builtin has a line, enforced by
  test).
- **ROM space:** `bytearray` is the largest part, a new type with slices
  and methods, est. 3–5 KB. Block peek/poke ~300 bytes. blit, copy and
  vbl ~1.5 KB. Bank `$FD` has 19 KB free and `$FF` 17 KB; `$FC` is tight
  (1.8 KB), so nothing new goes there.
- **The oracle grows** a bytearray suite that CPython runs too. blit,
  copy, vbl and block peek/poke are machine-only, pinned by Rust tests
  that read the screen memory.
- **Agents:** with blit and bytearray, an agent can precompute sprites
  once and animate by moving them, which fits the 30 s exec limit and the
  source-memory tooling.
- **Not here:** double-buffering by shadow-register tricks (drawing to
  bank `$01` with shadowing off, then the PEI-slam copy). Worth a later
  look if dirty rectangles aren't enough. Also not here: floats, which
  stay Tier 2's first item.

## Verification

- **Each part's measurement table,** re-run with `examples/tsrun.rs`
  before and after, in its commit message. Part 1's target is the gate
  for Part 1.
- **Oracle:** `tests/threadsnake/bytearray*.py` match CPython, normally
  and under torture (collect at every allocation).
- **Rust pins:**
  - block poke/peek round-trip;
  - refused ranges (nothing written when any byte is out of bounds);
  - blit's exact bytes on screen, including the key colour and clipping
    at each edge;
  - copy with overlapping rectangles in both directions;
  - vbl returning in the blank.
- **A demo,** `examples/sprites.py`: 8 sprites bouncing over a scrolling
  starfield at a steady frame rate, measured. That's the acceptance test
  Maddy watches.

## Units

0. **U0, agent tooling, from Maddy's boids run (2026-10-18, 133 steps):**
   - About 45 steps were `source` requests: a source shows for one turn
     only, so the agent re-asked for its working set every other step.
     Requested sources stay in view (a pinned working set, capped) until
     redefined or dropped (`do "unsource"`).
   - The continuation spent its session building a `SRC` list of lines to
     save. A `do "save"` action, input [NAME, def…], writes those
     definitions' sources (in definition order) and its own module-level
     constants to NAME.py, through save(name, src).
   - Add `hex`, `bin` and `oct` (NameError in the run).

   Host-side apart from the three builtins. Pinned by link/machine tests.
1. **U1:** cut the per-call overhead (Part 1): A, then B, then C1 and C2,
   each measured.
2. **U2:** `bytearray`: the type, indexing, len, iteration, repr.
3. **U3:** `bytearray` slices, `*` and `+` as native block operations.
4. **U4:** block `peek` and `poke`.
5. **U5:** `iigs.blit` with clipping, then key colour.
6. **U6:** `iigs.copy` and `iigs.vbl`.
7. **U7:** reference and help lines, the sprite demo, and the
   before-and-after table.

**Rough size:** U1 is four small, measured changes; A and B touch the VM's
general call path, so they need the full oracle and corpus run. U2–U3 are the bulk (a new type
with slicing, like T1's containers). U4–U6 are small natives.

## Decisions (Maddy, 2026-10-18)

1. **No slice resizing:** a size-changing slice assignment raises
   ValueError (a deviation line), so a framebuffer never moves.
2. **blit aligns to whole bytes:** x even in 320 mode, a multiple of 4 in
   640; any other x raises ValueError.
3. **Order:** U1 (Part 1, no API change) lands first and is measured; the
   rest follows in the same run, pipelined.

## As built (2026-10-18, feature/threadsnake-graphics)

U0 0515392, U2 f71a360, U3 a8f2217, U4 5bfee90, U5 3ff72b2; U1 (A, B',
C1, C2, C3) and U6a (vbl, ticks) on feature/threadsnake-graphics-u1,
merged at 89a8e44 with this line's copy (U6); U7 the demo, reference
and this table; C4 (fill's ragged ends). U8 (compiled sprites, Part 5)
is a later addition.

**Before and after** (cycles a call, total with the loop; a frame is
~37,000 cycles; 62c0c1c's from Part 1's profile, after's on U7's tree,
2,000 iterations):

| Call | Before | After |
|---|---|---|
| `for` loop alone | 1,055 | 1,092 |
| `poke(768, 3)` | 2,324 | 2,380 |
| `iigs.plot(10, 10, 3)` | 5,252 | 3,067 (net 1,975; target 2,000) |
| `iigs.fill` 8x8, byte-aligned (8..15) | 11,045 | 5,466 (net 4,374; target 4,500) |
| `iigs.fill` 8x8, ragged (9..16) | 13,355 | 6,067 (net 4,975; C4's target 5,000) |
| `iigs.fill` 1x8 (9..9) | — | 5,369 (6,648 before C4) |
| a 160-byte SHR line from Python | ~227,000 (160 pokes) | 4,765 (`poke(addr, b)`) |
| `iigs.blit` 16x16, no key | — | 7,180 |
| `iigs.blit` 16x16, key | — | 11,736 (target 3,000: not met) |
| `iigs.copy`, a full-width 8-line band | — | 15,959 (target: under a frame, met) |
| `b[i]` of a bytearray | — | 2,341 |

Block moves (bytearray slices, `+`, `*`, block peek/poke, blit's rows,
copy) are MVN at 7.04-8.05 cycles a byte: the design's "2 cycles a
byte" isn't reachable on the 65816.

**The demo,** examples/sprites.py: 8 balls (20x20 compiled sprites,
iigs.sprite once each then iigs.draw, each with a black margin that
erases its last place) over 60 star streaks animated by rotating 8
palette entries with one 16-byte poke, paced by vbl(), timed by ticks():
**30 updates a second, steady** (every update exactly 2 frames; ticks()
agrees with the emulator's count). Unpaced an update is 1.68 frames, so
0.32 of a frame (16%) waits in vbl(). 10 balls is 2.0 frames unpaced and
no longer steady at 2 (2.5 paced), so 8 is the most at 2 frames; 1 frame
isn't reachable. With plain blits it was 20 a second (3 frames).
Pinned by rom.rs the_sprite_demo_runs_steady (at most 2 frames an
update, every update alike).

**Decisions taken in the build** (each in its commit):
- bytearray lives in $FD (bytearray.s): $FF had ~6 KB free, not 17 KB.
- A slice never changes a bytearray's size (Maddy's decision 1),
  including `del` of a non-empty slice; a str is bytes to bytearray(),
  `in`, `+` and slice assignment (deviations doc).
- Block poke/peek refuse the reference's "Don't poke" spans, checked
  whole first (today's single-byte poke refuses nothing, and stays so).
- blit's `w` is byte-aligned like `x`; the mode is line y's. copy's dx,
  dy are a displacement.
- ticks() counts from `import iigs`, not power-on. blit and copy sample
  the counter clock on the way out, so a blank spent inside one is
  counted (the demo's ticks() undercounted by a quarter without it).

**Open:**
- ticks() still undercounts ~8% in an unpaced blit-heavy loop (edges
  that fall between polls in Python code: the edge clock's limit).
- Block peek/poke's fixed cost is ~2,700 cycles, not ~1,500 (the span
  check over 9 ranges and the argument checks).
- Compiled sprites (U8) for the keyed-sprite target.

## U9 on real hardware (checklist, Maddy's IIgs)

- Run `examples/show3200.py`. Every line should show its own colours,
  with no wrong or torn lines anywhere on the screen.
- The emulator puts the last palette 5 lines before the line that
  needs it; that margin rests on its model of slow-RAM timing. If the
  writes run slower than the model, the last lines tear at the bottom.
  An overtake would look different: a repeating 8-line colour pattern
  from the top, not tearing at the bottom. Each palette now waits for
  its own beam check (reviewer #33), so an overtake points to a wrong
  vertical counter read, not to speed.
- Keys: any key ends it, and Ctrl-C raises KeyboardInterrupt.

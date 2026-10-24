# Accelerator cards: the ZipGS first, the TransWarp GS from its schematic

**Status:** DRAFT · **Weight:** design · **Test command:** `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test --release --lib -- accel zip timing --test-threads=4 && cargo test --release --test accel_identity --test accel_zip -- --test-threads=4`

## Situation

Honeycrisp runs a stock IIgs. The 65816 runs at the FPI's speed and nothing
else. Every CPU cycle is charged in one place, `System::charge(slow)`
(`src/system.rs`):
- a fast cycle is 14M/5 (`TICKS_FAST`, `src/timing.rs`), plus a refresh
  cycle every `REFRESH_TICKS`;
- a slow cycle syncs to the Mega II's 1 MHz phase (`SYNC_SETUP`,
  `next_boundary`);
- `$C036` bit 7 and the disk-motor detect bits pick the mode (`fast_mode`).

`Bus for System` (`read`, `write`, `idle`, `read_vector`) is the only path
from the CPU (`src/cpu/mod.rs`, trait `Bus`) to `charge`. DMA comes in
through `dma_write`.

IIgs owners ran accelerators: the TransWarp GS (Applied Engineering, 1989),
the ZipGS family (Zip Technology, ~1990), and today the AppleSqueezer GS.
Some software detects them, configures them, or depends on how they slow
down: the Zip's CDA/CDEV, the TWGS's in-ROM CDA and self-test, GS/OS
AppleTalk, demos. Honeycrisp's rule is to derive behavior from the
hardware, so an accelerator has to behave like the card, not just "run
faster".

The research is in `docs/research/accelerators.md`, with every claim cited
and marked [DOC]/[ROM]/[SCH]/[INF].

Maddy's decisions (2026-10-23):
- **The ZipGS first.** It has no ROM, and its register sheet, manuals and
  FAQ describe it completely enough to build from documentation.
- **The TransWarp GS second, built "from its schematic".** That means:
  - running the real 1.8S ROM;
  - executing the public GAL JEDEC fuse maps as logic;
  - decoding the XC2064 FPGA's bitstream out of the ROM.

  The ROM is user-supplied, in the gitignored `roms/`, and never bundled.
- **No other emulator's source is read or copied** (standing rule).

## Proposal

Part 1 (this document's units) builds the seam and the ZipGS. Part 2, the
TWGS, gets its own design document once Part 1 lands. Its needs on the
seam are listed under Consequences so Part 1 doesn't close them off.

### The seam: `src/accel.rs` (new)

```rust
pub struct Access { kind: Kind, addr: u32, target: Target, slow: bool }
pub enum Kind { Read, Write, Idle, Vector }
pub trait Accelerator {
    /// One CPU cycle. `access` is what the pins show: its kind, the 24-bit
    /// address, the FPI's decode (`mem::Target`, all six variants, with the
    /// storage offset) and whether stock would make it a slow cycle.
    fn cycle(&mut self, access: Access, bus: &BusState) -> Spend;
    /// After a Motherboard cycle: the card's next clock edge.
    fn resync(&mut self, now: u64) -> u64 { now }
    /// The card answers a read itself (the Zip's $C058-$C05F, Part 2's bank
    /// $BC and reset vectors): Some(value). Called before the Target is acted
    /// on, for reads and vector pulls.
    fn read(&mut self, addr: u32, t: &Target, kind: Kind, now: u64) -> Option<u8> { None }
    /// The card takes a write: true, and the motherboard doesn't see it.
    fn write(&mut self, addr: u32, t: &Target, v: u8, now: u64) -> bool { false }
    /// A slot DMA write went by (cache snoop).
    fn dma_write(&mut self, addr: u32, t: &Target, val: u8) {}
    fn reset(&mut self, cold: bool) {}
    fn describe(&self) -> String;
}
pub enum Spend { Card { until: u64 }, Motherboard { slow: bool }, Transparent, Posted { slow: bool, until: u64 } }
```

**What `System` holds:** `accel: Option<Box<dyn Accelerator>>`.

**The read, write, idle and vector paths** in `Bus for System` call
`self.spend(kind, addr, target, slow)`. Then:
- **`None`:** `spend` is today's `charge(slow)`, called as now, so stock
  timing is unchanged.
- **`Some`:** the card decides:
  - **`Card { until }`:** a cycle on the card's own clock, ending at
    `until`. The motherboard bus isn't used. **[INF]** The FPI keeps
    refreshing on its own meanwhile: the next motherboard cycle after bus
    idle time (`bus_start`) skips the refreshes that fell due in the gap
    and pays the 1 MHz setup again (the CPU left the phase). Lines still
    end: one function (`catch_up_lines`) runs `end_line` for every kind
    of cycle (#4).
  - **`Motherboard { slow }`:** the CPU stalls for a real FPI cycle, which is
    today's `charge(slow)` (after any posted write drains), then resyncs to
    its own clock: the floor of its next exact edge, which is never
    before the motherboard cycle ends (pinned).
  - **`Posted { slow, until }`:** a write the card posts (only with
    `write_buffer` > 0; RAM targets only): see the cache below.
  - **`Transparent`:** the card is off the clock (disabled, or CPS follow
    with the FPI slow): exactly `charge(slow)` with no resync, so cycle
    counts are stock's. (A resync after every 1 MHz cycle would push each
    one past its Mega II boundary.)
- **DMA** is the FPI's cycle, not the CPU's: stock `charge(true)`; with a
  card, the same cycle on the card's bus model (`motherboard(true)`: it
  waits for a posted write and marks the bus busy, #18). Then
  `dma_write(addr, &Target, val)` for the snoop (#6, #15).

**Time on the card's clock.** Card clocks (osc ÷ 4) don't divide 14M, so
the card keeps a rational remainder: each card cycle adds
`TICKS_PER_SECOND` to `frac` and moves `ticks` by `frac / hz`, keeping the
remainder.
- **[INF]** Resync after a motherboard cycle waits for the card's next
  clock edge.
- **[INF]** The Zip's 16 speed steps of 6.25% gate the card clock, so the
  effective rate is `hz × (16 − n) / 16`.

  Both are tagged NOT-FROM-SCHEMATIC, in the same style as timing.rs's
  [ASIC] constants.

### The ZipGS: `src/accel/zip.rs`

Every rule here comes from `docs/research/accelerators.md` §2. Each
constant gets a [DOC] or [INF] tag naming its source.

**Configuration:** `ZipConfig { mhz, cache_kb: 8|16|32|64, dips }`.
- The DIP switches give power-up defaults: LC cache, paddle, external and
  counter delays, CPS follow, and slot and speaker delays.
- ZipInit-style overrides are software, so they're not modelled.
- The 64K cache is 32K data + 32K tag [DOC].

**Registers, `$C058–$C05F`, per the register sheet (§2.3):**
- **Unlocking:** `$5x` written to `$C05A` four times unlocks; `$Ax` locks.
- **While unlocked**, the Zip answers the whole range, and the annunciators
  (AN0–AN3) don't see it. **While locked**, accesses fall through to
  today's annunciator handling.
- **Read-backs:**
  - `$C05A`'s low nibble reads `$F`;
  - `$C059` bit 0 = 1 (GS), bit 1 = DMA present (a config bit), bit 2 =
    last reset warm;
  - `$C05B` bits 1–0 = cache size, bit 3 = delay in effect, bit 4 = board
    disabled;
  - `$C05D` = the current 65816 bank;
  - `$C05E`/`$C05F` = the last tag written.
- **Writes (#6):** `$C059` bits 7–3 are R/W (bits 2–0 read-only);
  `$C05D`'s high nibble sets the speed step (read back in `$C05A`'s high
  nibble); `$C05B` ← any value enables the card at the current speed;
  `$C05C` = slot and speaker delay enables.
- **Any write in the range**, locked or not, ends a delay in progress
  [DOC].
- **[INF] The unlock counter** resets on any other `$C05A` value. The
  sheet doesn't say.

**The cache (#3, #7):**
- **Tags only.** The card never holds data: every value comes from the
  motherboard's storage, so a cached read can't return a stale value by
  construction. A coherence gap can only mistime, never misread.
- **[INF] Keyed on the decoded Target** (`Fast(o)`/`Slow(o)`/`Rom(o)`),
  not the 24-bit address: bank, language-card and aux switching then need
  no flush. The real Zip sees only the CPU pins and must track the map
  itself; Target keying assumes it does so perfectly.
- **[INF] Organization:** direct-mapped, 1-byte lines, unified.
- **What's cached:** `Fast`/`Slow`/`Rom` targets. `Io`/`Slot`/`None` never
  fill. With the "Cxxx/Dxxx cache disable" bit (`$C059` bit 7, SW1/1)
  set, addresses `$C000–$DFFF` aren't cached [DOC, manual p. 3: the
  switch's name; the research's "$D000–$FFFF" was a paraphrase].
- **Reads:**
  - **A hit** is `Card`.
  - **A miss** is `Motherboard { slow: decoded slow }`, and fills the line.
- **Writes:**
  - Every write fills the line and also goes to the motherboard (write
    through), because shadowing must see it.
  - **[INF] Synchronous by default (#22, #24):** `write_buffer: 0`, each
    write waits for its FPI cycle. FAQ Q18's period BenchMark times match
    it (5 of 6 within 3.5% at 14 and 16 MHz); the 1-entry buffer below ran
    8–26% fast.
  - **[INF] Posted writes, as a parameter:** with `write_buffer` > 0, RAM
    writes (and writes to ROM/nothing) are posted: `Spend::Posted { slow, until }`. The
    CPU continues on its card cycle; `System` runs the write's FPI cycle
    (`fpi_cycle`, which moves the FPI's sync/refresh state but not
    `ticks`) from `max(ticks, bus_free_at)`, and the next motherboard
    access starts after `bus_free_at`. A full buffer makes the card's
    cycle start when the oldest entry ends. I/O and slot writes run
    synchronously after the buffer drains, so devices see them at their
    real time (#4).
  - **[INF] Bus idle time:** when a motherboard cycle starts after a gap
    (the CPU ran from the card), the FPI has left the 1 MHz phase (it pays
    `SYNC_SETUP` again) and the refreshes that fell due in the gap ran
    there, hidden. Back to back with a posted cycle, it stays in phase.
  - The "single-entry" figure comes from a game author's README, not a
    primary source, and is tagged so; `ZipConfig` keeps the depth as a
    parameter.
- **I/O and slot accesses** always go to the motherboard, except the
  Zip's own registers while unlocked **and the card is on the clock**:
  **[INF]** answered inside the card on its clock. Off the clock
  (disabled, CPS following a slow system, a delay) they're stock cycles
  (#30). The Zip's utility (ZIPGS.SYS16) times its speed loop
  on them: on the card clock it reads 8.20 / 16.40 MHz for 8 / 16 MHz
  cards; with a 1 MHz cycle each it read 5.41 / 8.51.
- **DMA writes** go through `dma_write` (snoop; with tags only, the line
  stays valid and the data is already in the motherboard's storage).

**Slowdowns:**
- **CPS follow** (`$C059` bit 3): when the FPI would run slow (`$C036`
  bit 7 clear, or the motor-detect slowdown, i.e. today's `!fast_mode()`),
  the Zip is transparent and every cycle is today's `charge`.
- **Delays** last 5 ms (slots 53 ms, the middle of the sheet's "52-54
  ms") of "board disabled": uncached, at bus speed (the cycles are
  `Transparent`). A delay that stops only cache reads and keeps the
  card's clock running (#26 hypothesis (c)) was tried and refuted (#32):
  it made self-test 05 fail at 16 MHz with the counter delay on.
  **FAQ Q1 (the XMAS demo needs CPS follow) is reproduced only with the
  counter delay off. At the default DIPs, the demo's $C02E polling keeps
  the Zip in a counter delay, so CPS makes no difference in our model. On
  the real card this is unresolved.** Triggers:
  - paddle: `$C070` and `$C020` [DOC, register sheet];
  - counter: `$C02E`, `$C07E`;
  - speaker: `$C030`, enabled by `$C05C` bit 0;
  - external: [INF] an IRQ taken while it's enabled, per Whitesel's
    AppleTalk note;
  - slot n: an access to `$C0n0–$C0nF` (n≥1) or `$Cn00–$CnFF` in banks
    $00/$01/$E0/$E1, whichever ROM answers, enabled by `$C05C` bit n [INF:
    the trigger addresses].
- **`$C05B` bit 3** reads 1 while a delay runs.
- **Disable** (`$C05A` ← any value but `$5x`/`$Ax`): the Zip is
  transparent until it's enabled again by a write to `$C05B` (#6).

**Reset:** `$C058` written forces the next reset cold (DIP defaults). A
warm reset keeps the register state and sets `$C059` bit 2. The first
reset after the card is fitted is the power-on one (cold). [INF] A reset
locks the registers and ends a delay.

**DIP defaults** [DOC, Instruction Manual v1.04 pp. 3–4]: C/D cache on,
paddle delay on, AppleTalk delay off, counter delay on, CPS follow on,
enabled at power-up, slot delays on for slots 2 and 6 only, speaker delay
on. Cache 8K (ZipChipGS) or 16K (Plus/GSX) as shipped.

**Smaller [INF]s in U3:** `$C058` reads 0 while unlocked (the sheet says
"no-op"); `$C05B` bit 7 is a 1 ms-period square wave on motherboard time;
`$C05D` reads the bank of the previous cycle (for `LDA $C05D`, the operand
fetch from the program bank).

### Wiring

- **Desktop:** `--accel MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]` in
  `src/main.rs`; `Machine` builds the card. A launcher row in
  `src/bin/honeycrisp-launcher.rs`.
- **Web:** `Emulator::set_accel(spec)` in `web/src/lib.rs`, before power
  on. Preferences ▸ Accelerator in `web/www/main.js` (rules in
  `web/www/accel.js`), saved in `S.accel` and applied at power on, like
  RAM. While None is chosen the card's controls are disabled and greyed
  (the launcher hides them).
- **One option list (`src/accel/catalog.rs`):** the models, each with
  its clocks, cache sizes, defaults and DMA, and the DIP switches, each
  with its spec name, label, one-line description (manual, register
  sheet, FAQ) and manual default. The launcher reads it directly; the web
  gets it as `catalog().accel` from the wasm. Neither front end keeps a
  list of its own (`web/tests/accel.test.mjs` checks the web's controls
  are exactly the catalog's; the launcher's tests build every spec from
  it).
- **Models (research §2.1):** `zipgs`, ZipChip GS (1500): CPU socket
  only, 8K as shipped, DMA ($C059 bit 1) only with the 1501 kit (the
  spec's `dma`); `zipplus`, ZipChip GS Plus (1525): 16K, DMA slot card;
  `zipgsx`, ZipGSX (1600): 8/16/32/64K, slot card, DMA present [INF: no
  source says so of the GSX itself]. A spec may name only the model's
  cache sizes. The clock list (7/8/10/12/14/16 MHz menus; 1–20 in a
  spec) is the same for every model [INF]. `zip`, the spec before models,
  is an alias of the ZipGSX, the one model sold with all four sizes, so
  saved settings and old CLI specs still parse (their DMA bit now reads
  1). A launcher setting saved before models reads as the ZipGSX.
- **Status line:** names the model: "ZipGSX 8 MHz 8K" beside the RAM
  (web info bar and summary; the desktop's window title, which has no
  RAM field), then `dma` for a fitted 1501 kit, then the changed switches.
- **The DIP switches (U8, #36):** the spec's SWITCHES, comma-separated
  by name, are the changes from the manual's defaults: `nolc`,
  `nopaddle`, `ext`, `nocounter`, `nocps`, `slotN`/`noslotN` for all
  seven slots (slots 2 and 6 on as shipped), `nospeaker` (and each one's
  opposite). Both front ends show each switch's state as a checkbox
  ("Counter delay", checked as shipped) and save only the differences,
  in the status line's order ("ZipGSX 16 MHz 64K nocounter"). Owners set
  them.
- **Palimpsest's frame clock (U9, #35, #36):** it used to read the beam
  counter `$C02E` thousands of times a second, and every read restarts a
  ZipGS counter delay, so a Zip at its default switches never ran
  Palimpsest fast (a real one wouldn't either). It now counts the Mega II's
  VBL latch (`$C046` bit 3, cleared through `$C047`; iigs.s `fr_latch`)
  into one frame count, `fr_n`, which the iigs clock and `vm_vbl` each
  compare with their own last. A blank between two samples still counts.
  NOT-FROM-SCHEMATIC: the latch with the VBL interrupt off is the
  emulator's Mega II model. show3200's raster still reads `$C02E`.
- **Disk reads hold the frame's work (U10, #38):** with U9's clock counting
  nearly every frame, the frame's work at a disk read's yields (track.s,
  prodos.s) missed address fields and cost revolutions (deck's import from
  the 140K disk 2,526 -> 2,830 real frames). Those yields call
  `vm_poll_io`: KILL and Ctrl-C as ever, but `fr_hold` keeps the VBL latch
  set, so the frame is counted at the first sample after the read. Back to
  2,526. A raise and a reset clear the hold. Palimpsest's emulation-mode
  IRQ handler also clears the latch; that's safe only because the VM runs
  with I set (commented there).
- **Disk reads count their frames (U11, #41-#43):** U10 held the latch,
  which collapsed a read's frames into one (ticks() saw 2.8% of them).
  Now the yields count a pending VBL as everywhere else, `bridge.s
  pd_vbl` counts one at each address field searched for (~12.5 ms
  apart), only the frame's work waits, and ticks() advances by every
  frame counted. Across `import deck`: 39% of the machine's frames,
  import time unchanged. The seek and spin-up waits are cycle-counted
  and still lose theirs; counting inside them cost 1.3% of the import, so
  it isn't done (docs/threadsnake-deviations.md).
- **One spec everywhere:** `accel::from_spec` reads `none` or
  `MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]` for `--accel`, the launcher's
  arguments and the web's `S.accel`, checking the cache size against the
  model. `Machine::set_accel` fits the card and resets (the card's
  power-on).

## Consequences

- **Stock is untouched.** With no card, every cycle count and frame is
  bit-identical to `main`. This is the one invariant that matters most:
  the Diagnostic 3.0 speed windows, the self-test and every timing pin
  depend on it.
- **Shadowing holds.** Every write reaches the motherboard (write through),
  so video, the language card and `shadow_all` see exactly what they
  would without a card. A cached read never returns a value the
  motherboard has since changed. That's why DMA writes snoop and why I/O
  is never cached.
- **Devices keep the motherboard's time.** Sound, IWM, ADB, SCC and video
  still advance on `ticks` (`end_line`). The card makes the CPU faster; it
  doesn't change device timing. A disk read that works only because of
  CPS follow or a delay must fail with them off, as on the real card.
- **The registers are invisible while locked.** A locked Zip makes no
  change to `$C058–$C05F` behavior, so software without Zip support sees
  stock annunciators.
- **Tags are honest.** Every rule not from a primary source is [INF] and
  NOT-FROM-SCHEMATIC in code, as `src/timing.rs` does. The Doom README's
  write-buffer claim is labelled as emulator-adjacent.
- **Part 2 must fit the seam without reshaping it.** The TWGS needs:
  - **Code vs data fetches** (VPA/VDA), for its data-cache disable. U1
    added `Bus::fetch` (default = `read`; `Cpu::fetch` calls it), which
    touches the CPU trait, additively. Part 2 overrides it in `System` and
    adds a `Kind::Fetch`.
  - **The CPU's I flag**, for the IRQ-logic slowdown. Part 2 adds a P
    snapshot to `BusState`.
  - **A bank-`$BC` decode** for its ROM, config register and NOVRAM:
    `Accelerator::read`/`write` see every address with its Target (#5).
  - **A reset-vector overlay** on bank `$00`: `read_vector` calls the same
    hook with `Kind::Vector`.

  None of these changes Part 1's semantics.
- **No one-way doors.** The card is off by default and is never written to
  saved state beyond the web's `S.accel`. The `--accel` flag can grow new
  models.

## Verification

1. **U1, the seam:**
   - RED: the new `tests/accel_identity.rs` boots ROM 03 (or Palimpsest
     without it) for 600 frames and pins `ticks`, `mega2_cycles` and a
     framebuffer hash taken on `main` before the seam;
   - `cargo test --release --lib timing` and the Diagnostic 3.0 speed-window
     pins stay green.
2. **U2, the clock:** unit tests on the rational remainder:
   - 8 MHz for one second of card cycles lands within one tick of
     `TICKS_PER_SECOND`;
   - each speed step's rate is exact.
3. **U3, the Zip's registers** (`--lib zip`), each a row of the sheet:
   - unlock ×4 then reads per bit;
   - lock restores the annunciators (`$C058–$C05F` reach `io_write`'s
     existing path);
   - a non-`$5x` write mid-sequence;
   - delay reset on any write;
   - `$C058` → cold reset;
   - the cache-size bits for 8/16/32/64.
4. **U4, cache and timing** (`--lib zip`):
   - a tight loop in fast RAM runs at card speed after the first pass
     (hit);
   - a loop over 2× the cache size misses every access;
   - a write to `$E0` shadowed video reaches `mem.slow` in the same frame;
   - a DMA write updates a cached byte;
   - CPS follow with `$C036` bit 7 clear gives today's exact cycle counts;
   - each delay trigger slows the card for 5 ms then releases, and
     `$C05B` bit 3 tracks it.
5. **U5, oracles from the real ROM** (`tests/accel_zip.rs`; needs
   `roms/rom01.bin`; skips, as `tests/self_test.rs` does, without it):
   - at 7/16K, 8/8K, 10/32K and 16/64K (#32), since the self-test
     halts at its first failure (#8): with the counter
     delay off it halts on 05xxxxxx; with it on it gets past 05 and halts
     on 0B ("at times", manual p. 2) or 0C, never anything else and never
     System Good (Instruction Manual pp. 2, 4).

   That is a documented behavior of the real card reproduced from the
   real ROM.
6. **U6, wiring:** `--accel zip:8:8` boots Palimpsest and shows the status;
   the web Preference persists and applies at power on (an e2e step in
   `scripts/web-layout.mjs` or a new one, with Chrome muted).
7. **Acceptance, if Maddy supplies the software** (see Open):
   - BenchMark v5.0's Sieve/String/Fib ratios between stock 2.8 MHz and a
     Zip 64K at 16 MHz within ±10% of the FAQ table's ratios
     (`docs/research/accelerators.md` §5). First check that stock
     reproduces the stock row;
   - the Zip CDA 1.3.7 detects the card and shows its speed and cache;
   - the FTA XMAS demo's border text works with CPS follow and breaks
     without it.

**What would show the proposal wrong:**
- the identity pin moving;
- the self-test oracle not reproducing 05/0B/0C;
- benchmark ratios far outside ±10% (the [INF] cache organisation or
  write buffer is wrong).

## Open

- **Test software** (needs Maddy): the BenchMark v5.0 disk, the Zip
  utility disk (CDA/CDEV) and the FTA XMAS demo. They're on the
  apple2.org.za / asimov mirrors, © their authors, and would be kept in
  `roms/` like ROM 01. Without them, item 7 is skipped and the oracles are
  the ROM self-test plus the unit pins.
- **Undocumented** (research §7): the Zip's cache organisation, its write
  buffer depth, how a speed step is produced, the slot-delay trigger
  addresses, and "external delay". Each is an [INF] parameter, and the
  benchmark ratios are the only check. No real card or logic analyzer is
  available: Maddy's IIgs is dead.
- **Part 2, the TWGS "from its schematic",** is its own design after Part
  1. Its long pole is decoding the XC2064 bitstream. The GAL fuse maps
  can be executed directly.
- **Out of scope:**
  - the AppleSqueezer (public API; a later model behind the same seam);
  - ZipInit/ZipFix software behavior;
  - per-card oscillator overclock limits.

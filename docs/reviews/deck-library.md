# Review: the deck library, the disk library, and the natives under them

Run of 2026-10-18 to 2026-10-19. Designs: docs/design/deck-library.md and
docs/design/disk-library.md. Team: deck-impl, lib-impl, deck-verifier and
deck-reviewer, plus helper agents copyfix, inputq, clipnative, trackread and
cachebench. The full exchange is in the run's mailbox (31 entries plus the
lead's rulings #L1-#L13).

## What shipped (main, Honeycrisp 0.2.7)

- **deck** (libs/deck), a cyberdeck UI kit on disk:
  - start, Window, run, every, after and on_key;
  - the widgets Label, Button, TextInput, Checkbox, ProgressBar, Panel,
    ListView, Menu and MenuButton;
  - the layers screen, theme, font, wm, cursor and events beneath them;
  - its own API card, deck/CARD.txt.
- **Library cards in the agent's context.** Any mounted disk whose root
  package holds a CARD.txt puts that card in the prompt, within a 3% budget
  share. Cuts fall only between lines.
- **The stripped deck disk**, built by `honeycrisp-disk --deck`: 66% of the
  source's bytes.
- **The web Disk Library.** library.json format 1 lists the disks. Each
  download is checked by sha256 and cached in IndexedDB, and the last good
  list stays available offline. pack-disk.sh stages the files; R2 belongs to
  the website session.
- **New natives:**
  - `iigs.events()`, a 32-entry queue of mouse edges and keys;
  - `iigs.wait(frames)`, which wakes on an event or a pointer move;
  - `iigs.clip()`, honoured by every drawing native;
  - `iigs.rect(..., xor=True)`.
- **Track reads** on both drives. Disk transfer is 6.3× faster on the 5.25"
  and 5.7× on the 3.5". The seek timing is ProDOS 8's, pinned against
  SYSTEM/P8 on the System Disk.
- **Attribute lookup:** names are hashed once and a type attribute cache
  holds lookups, so a method two classes up costs 6.5K cycles → 3.0K.
- **Fixes along the way:**
  - iigs.copy with dx<0 and dy≠0 now moves the right distance;
  - a 5.25" disk swapped in the middle of a write is now detected (the
    identity check used to read the buffer, not the drive);
  - a class body's locals() is now a copy, as in CPython.

## Measured, from outside the machine (verifier's meters, final tree)

| | Measured | Target |
|---|---|---|
| Idle, the shipped demo, clock running | 11.3–11.6% of a frame | ≤10% |
| Idle, clock off | 1.3% | ≤10% ✓ |
| Pointer's first move after a pause | 2 frames | ≤2 ✓ |
| Outline drag | 15/s (12 at 200×100) | ≥20/s |
| Release across a lower window | 13–14 frames | ≤12 |
| Button press, key echo, menu open | 6, 4–5, 6 frames | 1 |
| Frames with no drag outline | 0 (a brief double outline at 200×100) | none ✓ |
| `import deck`, stripped 800K disk | 27.9 s | — |

Every miss has a pin at its measured value, plus an ignored test that states
the target and why it's missed. Maddy's call (2026-10-19) was to accept the
feel for now and let the agent's cyberdeck run show what it actually needs.

## Review findings that changed what shipped

- **Occlusion is a deck.screen rule (reviewer #2).** Save-under can't be
  the model for exposing windows, because live content underneath goes
  stale. A covered draw marks its window stale instead, and save-under is
  only for transients.
- **Pre-shifted cursor sprites and byte-snapped windows (#3).** The
  verifier's V-a showed that draw raises at odd x.
- **640 mode uses one 4-colour palette (#3),** because per-window SCB bands
  can't coexist with dragging.
- **Input loss is real (#6, #7).** Clicks shorter than one loop pass and
  key bursts were lost, so we built a native queue instead of patching it in
  Python. The 1-frame key-burst loss was then traced to the native itself:
  it captured only at frame crossings.
- **The API card ships on the disk, not in the app (#4).** That turned
  into the generic library-card hook.
- **Disk library (#5, #8):**
  - the format's evolution rules are written down;
  - the last good manifest is cached;
  - the integrity claim is worded honestly (sha256 catches corruption, not a
    compromised bucket);
  - disabled disks are refused at `get()`, not only in the UI.
- **The timer due test (#8)** corrects the lead's own formula.

## What the verifier refuted or corrected

- "9 frames" on the bare-desk release was a run in which the window never
  moved; the meter now asserts the move.
- "Second import is instant" holds only at `>>>`. Under run() it takes 3 s.
- The flicker fix as first written (erase, then redraw, just after vbl)
  still left 42–60 of 120 frames without an outline. The cause: one XOR rect
  outlasts the vertical blank. The fix that holds draws the new outline
  first.
- The idle disagreement (15.2% against 11.6%) was the verifier's own window
  edges. Disk layout and stripped source move idle by ≤0.2 points.
- Track reads were feared to lose time on deck's many small files. They
  don't: the session count is unchanged at 14, and the import is 1.6–1.9×
  faster.
- Re-measured with track reads, the bytecode cache still loses (~1.5×
  slower). Call #99 (ship source only) stands.

## Found after the team closed: the real demo drew no text

Maddy ran the demo windowed. It drew window frames but no text, and the
pointer left a trail of copies. Every test was green.

**The cause.** iigs.clip's lasting state ($03:238E) sat inside the 3.5"
driver's sector buffers ($03:2000-$24E8). The two were given the same bytes
on separate branches. Every read from drive 2 overwrote the clip, so text,
fills and the pointer's restore were clipped away.

**Why no test caught it.** Every test that checks pixels loaded deck from
the 5.25" drive, which uses other buffers. The one test that put deck in
the 3.5" drive 2 checked no pixels.

**The fixes:**
- d2b0213 moves the clip state, and adds a pin over the real path: `import
  demo` from its disk, the stripped deck disk in the 3.5" drive 2, and
  pointer moves through the ADB. It checks text pixels and that the pointer
  leaves no trail.
- 86b4e4f moves blit's key tables out of the same buffer. It also adds
  `ram_lint_no_two_regions_overlap_unless_allowed`, which maps 64 ROM-owned
  RAM regions and fails on any overlap missing from the allow-list (each
  entry gives its reason), on a stale allow-list entry, and on any symbol in
  banks $01-$DF outside every region. Run against the broken layout, it
  names both overlaps.

**The lesson for the next run.** Gates and meters checked the parts. Nobody
ran the shipped demo, from its shipped disks, by eye, before calling it
done. The last step before "done" is now that run, by the lead.

## Process lessons (kept in memory, not standing rules)

- The lead merged iigs.events into main with only name-filtered tests, and
  main went red (every_path). The global-lint filter now includes
  `every_path operands work_area tv_name`, and main takes only gated hashes.
- The corpus suites test the compiler, verifier and cache, not runtime
  semantics. A runtime VM change is covered by the oracle, already in the
  fast gate.

## Reviewer's closing word

It holds. Every accepted finding is in main at f5e2e36. Coverage was
partial: the designs, D1 and U1 were reviewed commit by commit. For the
rest, the reviewer only checked at f5e2e36 that each accepted finding had
shipped. Two design debts remain open:

- **Publish guarantees now cross a boundary.** pack-disk.sh refuses a
  listed version with different bytes. But "image first, list last", "never
  overwrite a key" and the Cache-Control headers are only printed
  instructions for the website session (pack-disk.sh:130-132); nothing in
  the bucket enforces them. A future run with the website session should
  make its upload refuse to overwrite, and upload library.json last.
- **The manifest is unsigned.** A sha256 match means a disk matches the
  list, not that the list came from Maddy. That's fine for guest data, but
  the list should be signed before the library takes third-party disks.

## Open (for a future run, not defects)

- **Responsiveness is now general Python speed**, not any one hot spot.
  The levers are a per-site LOAD_ATTR inline cache (touches the bytecode
  format: design first) or widget painting in native code (cuts into what
  the agent builds with).
- **import deck at ~28 s.** Compile is ~45% of it and opening files ~30%.
  A per-volume directory cache is safe only on the 3.5", which has a
  disk-switched sense.
- **ROM space:** $FD has ~415 B and $FE ~827 B free. $FF has ~3 B below
  $C100 but ~4.5 KB in $FF:D993–EFFF.
- **Real-hardware unknowns for a restomod:**
  - the 3.5" fill loop's margin (34 of 45 cycles a nibble);
  - seeking during spin-up;
  - the $C036 toggle.
- **The deck theme colours** were chosen by the implementer and still need
  Maddy's eye.

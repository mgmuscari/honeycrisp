# Review: Threadsnake graphics, fast enough to animate

Design: `docs/design/threadsnake-graphics.md` (accepted 2026-10-18; its
As-built section has the final tables). Branch
`feature/threadsnake-graphics`, from 62c0c1c, final hash 7c7419e. The
exchange: `docs/reviews/threadsnake-graphics-mailbox.md`. Run in one
evening, 2026-10-18, under Maddy's goal "expedite the graphics module
updates".

## Outcome

Threadsnake can animate. All of these are new: `bytearray`, block
`peek`/`poke`, `iigs.blit`, `iigs.copy`, `iigs.vbl`, `iigs.ticks`,
compiled sprites (`iigs.sprite`/`iigs.draw`, with `key=` or `mask=`) and
`iigs.show3200`. The per-call overhead of every `iigs.*` call was cut by
more than half.

| | Before (62c0c1c) | After |
|---|---|---|
| `iigs.plot` | 4,197 cycles | 1,974 |
| `iigs.fill` 8×8, aligned / ragged | 9,990 / 12,300 | 4,357 / 4,958 |
| 16×16 keyed sprite | — | blit 10,450; compiled ~2,770 typical, ~3,250 worst case |
| Sprite demo, 8 balls | — | steady 30 updates/s (2 frames each; worst headroom 12%, median 24%) |
| `show3200` | — | 200 lines × 16 colours; the last palette 5 lines early |

Cycles are net of the loop, measured with the gfxprof method (each
instruction's cycles charged to its ROM routine). A frame is ~37,000 to
44,000 CPU cycles, depending on slow-RAM traffic.

Also in the run:
- **U0, agent tooling:** pinned sources (`do "unsource"` to drop them),
  `do "save"` (writing the imports the defs use), and `hex`/`bin`/`oct`.
- **One frame clock (C5, C5b):** a crossing test at line 192. GC and the
  EXEC time limit share it, and blit, copy and compiled sprites budget
  their samples by path. Unpaced `ticks()` went from up to −92% to exact
  for natives under a frame.
- **The agent reference's cap** went from 8,000 to 8,600 bytes, a lead
  decision (three lines were trimming useful guidance to fit).

## What the review changed

Only where it changed what shipped:
- **U1-A's cache** reuses the global sites' epoch. The reviewer found the
  freed-module hole before any code existed, and the implementer found
  and pinned a builtin-shadowing hazard (`a.len`).
- **U1-B shipped as B',** a tighter copy in the same layout. The O(1)
  layout change would have meant a new contract across about 8 writers,
  and the targets were met without it.
- **C3 (aligned fill rows) and C4 (ragged ends):** the design's estimate
  left out the loop body, and the verifier found the 8×8 target held only
  for aligned fills.
- **U8's must-fixes, from review before any code:**
  - a single fixed width, so data can never become code (decode pin);
  - the data copied at compile;
  - the compile mode recorded, with a fallback to blit when it differs.
- **The frame clock:** one root bug (level-sampling $C019) explained three
  symptoms. The verifier's baselines showed ticks() −37% in long builtins
  and −92% in a keyed full-screen blit. Fixed with the crossing test plus
  per-path budgets in wall time. Loss within a single builtin longer than
  a frame is documented as a limit.
- **Two test loosenings:** the note deadline (30 → 10 under torture: 30
  made the check vacuous) and the play test (pinned from play()'s entry
  within +3/−1), each settled by the verifier's frame-counter data.
- **U9:** groups of 4 palettes, each waiting for k+GRP+1, so no CPU can
  overtake the beam (pinned by decoding the code). The state moved off the
  shadow range (a stronger pin caught two leaked bytes). Scratch use of
  $01:6000-$A00F is documented.
- **Two final-gate failures, one root:** "mask" missing from the dir
  test's keyword list (caught by gating 1ab47e4 early, fixed in 379a9e7),
  and show3200's `s3_key: M8` failing the width lint (fixed in 7c7419e).
  Both slipped past per-unit name filters (`u9_`), which skip the global
  lints. Per-unit runs now always add the cheap lints (widths, bank,
  never_polls, dir, help, context). The final gate on 7c7419e passed:
  1,031 tests, with the corpus suites green on the same tree.

## Process

- **Three implementers in parallel** (the speedup; bytearray through U7;
  U8 and U9), with the lead merging. Two collisions: U5/U6 were built
  twice; one copy was dropped at the merge.
- **Testing by area (Maddy, 2026-10-18):** per-unit pins only. gate.sh
  runs the corpus suites only for compiler, VM, verifier or cache
  changes. Gates: U1 (beeb5c9), 89a8e44, 1ab47e4 (early), 379a9e7 (final, one
  lint failure), then 7c7419e (fast, against 379a9e7).

## Measured limits and open items

- **Interpreter cost is now the bottleneck:** ~12,000 cycles a ball of
  Python bookkeeping against ~2,700 to draw it. Eight balls hold 2 frames
  an update; ten need 2.5.
- **`ticks()` inside a builtin longer than a frame** loses frames
  (`sorted(range(2000))`: −27%). Fix: a VBL-interrupt counter (a design).
- `sorted(range(2000))` takes ~2.3 s: worth profiling.
- **ROM space:** $FF has 396 bytes free.
- `lib.f(*5)`'s TypeError names `__main__.f()` (an older bug).
- **Translucency** by palette-pair remap (Maddy liked it): not built.

## Real-hardware checklist (Maddy's IIgs)

- **show3200:** look for wrong colours in a pattern repeating every 8
  lines from the top (an overtake), and for torn lines near the bottom
  (the 5-line late margin, about one line less on real hardware).
- **The sprite demo:** a steady 30 updates/s. Its worst-case headroom is
  12% of a frame, so a slower machine drops it to 20.
- **ticks()** against a stopwatch over a minute of the demo.

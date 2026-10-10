# Review: Threadsnake Tier 1, slice T1 (containers and iteration)

Design: `docs/design/threadsnake-tier1.md` · Branch: `feature/threadsnake-tier1`
· 2026-10-09/10 · Rulings: `docs/reviews/threadsnake-tier1-mailbox.md`
(50 numbered entries)

## Outcome

T1 is complete at `0ff2486` (42 commits since `79ddf86`). Threadsnake now has:
- **Containers:** lists, tuples, dicts, sets and frozensets on one hash
  table, `range`, iterators.
- **Syntax:** `for`/`else`; slicing with steps, plus slice assignment and
  deletion; unpacking, including starred targets; `in`/`is`/`del`; inline
  comprehensions; conditional expressions; the bitwise and set operators;
  `**`.
- **Methods:** about 35 str methods, plus list, dict and set methods and
  dict views.
- **Builtins:** `sorted`/`min`/`max` with `key=`, `zip`, `enumerate`,
  `reversed`, `sum`/`any`/`all`, `int()`/`bool()`, `iter`/`next`, and
  `type()` with real type objects.

Final verification (verifier, at `0ff2486`, under the resource limits):

| Item | Result |
|---|---|
| Build and lint | whole workspace: 17 suites, 422 passed, 0 failed, including the width lint, the vector test and real ROM 01/03 (Diagnostics and GS/OS) |
| Oracle | 344 corpus programs match CPython byte for byte, also under torture (a collection at every allocation, freed memory poisoned) |
| Unseen programs | 508 written over T1. 465 match. 35 are pinned deviations; 2 are the open items below |
| T1 acceptance | containers, dict order (including 30 generated mutate-while-iterating programs) and int-set order (200+ fuzz lines) are exact |
| ROM | `$FE` 49,879 B, `$FD` 9,841 B, `$FC` empty. `$FF` is byte-identical to before T1 |
| Speed | while-to-10,000 in 320 frames (slice 1: 355); for-range-10,000 in 127 frames. Boot reaches `>>>` at frame 46 (36 before the `key=` prelude) |
| Ctrl-C | stops every long native loop; no queued input is lost (40-offset race sweep) |

The reviewer checked the Consequences once against the final diff, and
they hold:
- Slice 1's promises still hold.
- No Python code runs inside a native helper, and the seams T2 and T4 need
  are built.
- GC completeness is asserted per type.
- Every deviation is documented and pinned.
- No 64 KB limit wraps.
- New interpreter state stays off the direct page.

## Decisions Maddy made during T1

- **Palimpsest becomes a 256 KB ROM** (banks `$FC`-`$FF`). It was pulled
  into T1 when `$FE` reached 51 KB. The compiler now runs from `$FD`,
  joined to the rest through long-call stubs in `seam.s`.
- **Two builds.** A 128 KB Palimpsest (no Threadsnake) for ROM 01 machines
  like hers, and the 256 KB one.
- **With a 256 KB ROM the emulator models a ROM 03 board,** including its
  text page 2 shadowing. Palimpsest inhibits that shadowing (`$C035` =
  `$28`); otherwise Threadsnake's direct page and stack would run at
  slow-memory speed on real ROM 03 hardware. A test checks the effect, not
  only the register value.

## What changed because of review

Real defects found and fixed. Each is pinned by a test.
- **Silent wrong answers:**
  - `[1] & [2]` and friends returned `False`.
  - Assigning `f.__name__` was accepted and ignored.
  - `list.sort(key=…)` iterated the live list: a key that appended looped
    until MemoryError. It now does CPython's detach, restored on errors.
  - Dict iteration under a same-size mutation skipped a present key and
    chased new entries. Dicts now size and iterate as CPython 3.13's do.
- **Heap-safety and latent wrong-object bugs, closed before they could
  fire:**
  - builders reading fixed GC slots
  - a nested builder overwriting the outer one's base
  - a half-pushed detach entry
  - a stale detach entry clobbering a list after `monitor()`/`run()`
  - temporary GC holds leaking on errors that T3 will make catchable
- **Matching CPython exactly:**
  - Sort comparison order: CPython 3.13's run detection and binary
    insertion below 64 items.
  - Partial repr output before a RecursionError.
  - `str.replace` failing past about 8,190 hits; it's now two passes, as
    CPython does it.
  - Displays over 252 items: they're now built in chunks of 16.
- **Compile cost.** Conditional expressions made ordinary code compile 64%
  slower, and deep nesting quadratic. A per-line token index brought it
  to +15.7%.
- **Design shapes for later slices, settled in T1:**
  - one choke point per element operation, each with a "needs a Python
    frame" exit
  - allowlists asserted at assembly time for restartable and native
    operations
  - a tail-call-into-prelude mechanism (for `key=`, and T2's
    `map`/`filter`)
  - one abandon routine
  - one routine for discarding the frame chain

## Measurement (the slice's purpose)

- **Wall clock:** T1's commits span about 6¼ hours (16:46-22:58), with the
  review loop running concurrently throughout.
- **Unit-Time trailers sum to 1,779 minutes.** That's far more than the
  wall clock, so the implementer's per-unit estimates overstate the real
  time and aren't reliable measurements. Use the wall clock.
- **Effort split:** about half the commits were fixes from review. The
  review found real bugs at roughly the rate units landed, as slice 1
  predicted.
- **ROM:** `$FE` grew about 3.4 KB per unit until the bank split.
- **Estimate for T2-T6:** at this pace each slice is a long day of agent
  time, and the ROM now has room (`$FC`, plus space in `$FD`).

## Process findings (for future team runs)

- **Teammate messages never reach a busy implementer.** It happened in
  slice 1 and again here. The fix that worked: a mailbox file of numbered,
  binding entries, written only by the lead and read by the implementer at
  every unit start, with "applied through #N" acknowledgements. Saved to
  memory.
- **Resource use.** Maddy's Mac reached load average 90-100. Causes: a
  verifier test program that loops forever in CPython itself (it reached
  5 GB), about 350 harness threads at once, and two full test suites
  running concurrently. Limits added mid-run (mailbox #43: nice,
  `-j4`/`--test-threads=4`, one heavy job through a shared lock,
  `ulimit -t`). They belong in briefs from the start; saved to memory.
- **The verifier's exports had no `roms/`.** Real-ROM tests skip silently
  without it, so until `96923b1` its "green" didn't cover real ROM 01/03.
  It found this itself; nothing on that path had changed by then.

## Open: the first fixes of T2

1. **Set displays whose items are constant arithmetic print in a different
   order.** For example `{8 + 0, 16 + 0, 0 + 0, 32, 1 << 6}`: CPython folds
   such expressions into a frozenset constant, while Threadsnake inserts in
   source order. The fix is compile-time constant folding of int
   operators on literals, as CPython's optimizer does, keeping results past
   31 bits as runtime errors.
2. **The 252-argument limit depends on context.** A call nested inside
   another fails at 251-252 arguments with "the program is too big to
   compile". The fix is a specific compile-time stack-depth error, with the
   limit pinned.

## Notes carried in the design doc for later slices

- **T2:**
  - Closures over comprehension variables resolve through `cp_cmap`.
  - `lambda`'s `:` goes in the ternary stop set.
  - A suspended generator's frame must be marked as contents, because
    it's off the `vm_fp` chain.
- **T3:**
  - `list.sort`'s native restore becomes `try`/`finally`.
  - Caught raises restore only the frames they unwind.
- **T4:**
  - an instance check in `ts_binary`'s generic path
  - the capture-during-compile guard
  - the builtin type hierarchy as data an MRO walk reads
  - timsort order from 64 items
  - the restart record and slow path behind `ts_frame_needed`
- **T6:**
  - the prelude gets its own module
  - hash-based constant deduplication: long lines compile superlinearly today
  - T6's ProDOS reader must fit `$FF:D94E`-`$EFFF` (5.8 KB) unless the
    bridge moves

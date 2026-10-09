# Review: Threadsnake slice 1

Design: `docs/design/palimpsest-python.md` · Branch: `feature/palimpsest-python` · 2026-10-09

## Outcome

Palimpsest boots to a `>>>` prompt running Threadsnake, a Python-flavoured
language written in 65816 assembly in ROM bank `$FE`:
- ints, strings, `if`/`elif`/`else`, `while`/`else`, `break`/`continue`
- `def` with recursion and `global`
- a mark-sweep garbage collector
- CPython's error lines, Ctrl-C (`KeyboardInterrupt`)
- `peek`/`poke`
- `monitor()` and the monitor's `Y` to move between the two

All eight Verification items hold at `cd4cf76`, checked from a clean
export:

| # | Evidence | Verdict |
|---|---|---|
| 1 build | `cargo test --release --lib rom`: 55 passed, including `assembles_with_vectors_in_place`; whole workspace green | holds |
| 2 oracle | corpus (44 files) matches CPython byte for byte, also under GC torture (a collection at every allocation, freed memory poisoned); 102 of the verifier's 130 programs the implementer never saw match, and the other 28 are documented deviations or outside slice 1 | holds |
| 3 REPL | echo matches CPython's reprs, `...` blocks, errors return to `>>>` | holds |
| 4 agent path | lines and Ctrl-C through the type-ahead queue reach the REPL | holds |
| 5 memory | free heap 851,904 → 851,856 bytes after `gc_stress.py`, unchanged over 5 more runs | holds |
| 6 limits | `d(10000)` → `RecursionError`, then the REPL works; nesting limits match CPython's | holds |
| 7 speed | `1+2` answered within one frame (≤17 ms); `while` to 10,000 in 355 frames (5.9 s) | measured |
| 8 ROM | 12,942 bytes of bank `$FE`, 39% of the 32 KB budget | holds |

The design's own test of the native-stack promise was measured directly.
Python recursion 1, 10, 100 and 990 deep all use the same 56 bytes of native
stack.

## The measurement (the slice's purpose)

| Unit | Minutes | Bank `$FE` bytes |
|---|---|---|
| S1 multi-file ROM, bridge, serial copy, oracle | 12 | 398 |
| S2 lexer, compiler, VM, ints, print | 19 | 8,375 |
| S3 control flow (tests only; the code came with S2) | 4 | 8,375 |
| S4 strings | 10 | 9,502 |
| S5 functions, recursion, `global` | 2 | 10,006 |
| S6 garbage collector | 5 | 10,912 |
| S7 REPL, boot to `>>>`, error lines | 7 | 11,634 |
| S8 `peek`/`poke` | 3 | 12,062 |
| **S1–S8** | **62** (wall clock 15:00–16:13, about 73) | |
| 14 fix commits after review (no per-unit times recorded) | about 20 (wall clock 16:14–16:34) | 12,942 |

So the slice took about 1½ hours of agent time, a quarter of it fixing what
the review found.

**Where the time went:**
- **Not wrong-width bugs**, the hazard the design feared most. There was one
  (`rp_scan`, 3 minutes), and a width check (`7968f40`) now catches that kind.
- **The assembler sizing operands silently** (`dp,Y` taken as absolute, long
  branches) cost the most.
- **Small logic slips:** an off-by-one in hex literals, `len()` losing bit 15,
  the bridge clobbering X.

**For estimating Tier 1:** at this rate, units of similar size take minutes,
not hours. The review loop (independent programs, predicted failure modes)
found real bugs at about the same rate as units landed. Plan for both.

## What changed because of the review

Six findings broke the design's own commitments. All are fixed and pinned:
1. **A nested function read an enclosing function's local as a global, giving
   a silent wrong answer.** It's now a compile error, "closures are not
   supported yet" (`48fddc0`). A nested helper that calls itself by name is
   rejected too; the workaround is a top-level function.
2. **A collection that ran out of stack while marking raised `MemoryError`
   halfway through.** This was observed as the wrong error at 890–891 nested
   unary minus signs, and could corrupt the heap once state survives errors.
   Marking now uses a worklist, and nothing raises once it starts
   (`f370db2`).
3. **Machines with 320 KB or less hung.** Below 384 KB, Threadsnake now
   prints `THREADSNAKE NEEDS 384K` and stays at the monitor.
4. **`len()` was wrong for strings of 32–64 KB.**
5. **A full name table gave a bare `MemoryError`.** It now says
   `too many names`.
6. **`peek` read two bytes**, so `peek(0xC054)` also flipped page 2.

Also fixed:
- **Monitor `I` then `Y` corrupted the session.** Palimpsest's RAM probe now
  restores what it writes (`22bcd88`).
- **A typed line over 253 characters was split and its tail ran.** It's now
  rejected whole (`a25763a`).
- **Language details:** every CPython string escape, adjacent literals, `007`
  rejected, chained comparisons, `while`/`else`.
- **The design itself:** single-pass scoping couldn't match CPython. The
  compiler now resolves a function's names when its body ends (backpatching).

Thirteen deviations from CPython are documented in
`docs/threadsnake-deviations.md`, each pinned by a test.

## Process note

The implementer received no teammate or lead messages until after S8 was
committed, so every review finding landed as a follow-up commit rather than
inside its unit. The lead caught it by checking the code with grep rather
than trusting the completion report. Next time, ask the implementer for an
acknowledgement of the first message before it starts unit 2.

## Tier 1: what to plan for (not built)

- **Dunder methods** (`__add__`, `__str__`, …) must be dispatched by the
  opcode handler as frame pushes. Binary ops and printing are native routine
  chains, and re-entering the VM from them would break the
  no-hardware-stack-recursion rule. The `str()` capture buffer isn't
  re-entrant.
- **Bytecode refers to names by numbers assigned in the session,** so a
  bytecode file on disk needs its own name table, translated on load. The
  version byte, at offset 4, makes that change survivable.
- **The 1,024-name table must be sized for several libraries,** and names are
  never freed.
- **The GC worklist** extends cleanly to lists and dicts.
- **Performance:** constant deduplication is quadratic; large copies should
  use `MVN`.
- **Real hardware:** the SCC is never programmed (no baud rate set). The
  serial copy works in the emulator only.
- **Ctrl-C from the agent** is seen only at the head of the type-ahead queue.

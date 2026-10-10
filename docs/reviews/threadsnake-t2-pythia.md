# Review: Threadsnake T2 and Pythia P1-P5

Designs:
- `docs/design/threadsnake-tier1.md`: the T2 plan
- `docs/design/pythia-palimpsest.md`

Branch `feature/threadsnake-t2`, 2026-10-09/10. Rulings:
`docs/reviews/threadsnake-t2-pythia-mailbox.md` (94 numbered entries).

## Outcome

T2 (functions, closures, decorators, generators, map/filter, limits) and
Pythia P1-P5 (agent state machine, card protocol, Threadsnake driver,
Palimpsest profile, mouse) are complete at `f591cc2` (64 commits since
`70f903f^`).

**Threadsnake gained:**
- **Arguments:** defaults, keyword and keyword-only arguments, positional-only
  `/`, `*args`/`**kwargs`, `*` and `**` in calls, `lambda`.
- **Closures:** cells, free variables, `nonlocal` checked where it's
  declared; comprehension variables are captured as cells.
- **Decorators** on `def`, any expression (PEP 614).
- **Generators:** `yield`, `yield from`, `send()`, `next()` with a default.
  - Generator expressions are their own scope, with CPython's eager first
    iterable.
  - Every native consumer works over a generator, by redirecting the call
    to the prelude, with no VM re-entry.
- **`map`, `filter`, `iter(callable, sentinel)`,** as prelude generators.
- **`exec`, `eval`, `compile`.**
- **Measured limits,** each a named SyntaxError: 255 locals, 127 free
  variables, 127 cell variables, 52 levels of nested `def`.

**Pythia gained:**
- **P1:** the agent is a state machine with profiles (Keyboard, Applesoft,
  Palimpsest). A new profile needs no change to the machine.
- **P2/P3:** EXEC, EVAL and STATE on the card. The driver is Threadsnake
  source in `$FC`, compiled on first use.
- **P4:** `--agent-palimpsest` and a launcher choice give the model full
  control of a Python REPL.
  - It starts by an attach request, never by typing.
  - STATE is structured and quoted, so program output can't forge it.
  - Each EXEC has 30 s.
- **P5:** the agent clicks, double-clicks, drags and holds menus.
  - Verified on the real GS/OS Finder.
  - The model is told where the pointer is, in screenshot coordinates.
- **KILL beats everything:**
  - F5 or a panel button fires it.
  - In a full-control session, KILL always resets the machine through the
    card, and the code can't disarm it.
  - No key the agent queued lands after KILL, at the prompt, in the monitor
    or on the 128 KB build.
- **`wait n` ends early when the guest settles:** a second of stillness,
  never while the disk controller is enabled, or Applesoft waiting for a
  key (Maddy's request). Verified at an idle GS/OS Finder (1.3 s). A wait
  during a 5.25" disk load is untested: no 5.25" image in `roms/`.

## Final verification

(the verifier, on a clean export of `f591cc2` with roms/, under the
resource limits; the full pass ran at `8daeaa0` and a delta pass at
`f591cc2`)

| Item | Result |
|---|---|
| Workspace | `cargo test --release --workspace --no-fail-fast`: 532 passed, 0 failed, 6 ignored (live-model tests and one singlestep) |
| Oracle | the corpus matches CPython byte for byte, also under torture (a collection at every allocation); the two slow generator programs pass full-size under torture (15 s, 287 s) and have torture-sized twins in the suite |
| Unseen programs | 314 written over T2: 288 match and 10 match by SyntaxError type; all 16 mismatches are pinned deviations or IIgs-only programs. 71 decorator/generator programs also match under torture |
| T2 acceptance | 1,000 suspended generators survive collections made while they are suspended; every consumer over a generator matches CPython; a 500-deep `yield from` chain leaves the native stack flat |
| Web parity | native and wasm reports identical ("parity ok") |
| Pythia Verification 1-4 | P1 behaviour-identical (15 byte-identical model requests); P2/P3 in the emulator (exec/eval/state, errors return CPython's last line, KILL, audit); P4 scripted session (define, call, STATE); the live test is written and ignored by default, since it needs a model and costs money |
| KILL | 0 keys after KILL at 500 consecutive offsets in each of five cases (idle `>>>`, during `run()`, the monitor, a hot-plugged card; 300 on the 128 KB image); forged ack, self-posted result and idle-after-code all reset |
| ROM | `$FE` 55,696 B, `$FD` 16,328 B, `$FC` 9,590 B; the trailers equal the verifier's scan. Boot reaches `>>>` at frame 50. The native stack never goes below the `$1FD5` floor |
| Speed | while 322, for 129, call 159, call kw 221 frames: within 1.5% of before generators. Allocation-heavy loops checked by varying the heap's starting state (#66): no slowdown past 5% |

The reviewer checked both designs' Consequences once against the final
diff. Every Consequence T2 or P1-P5 touches holds, and nothing blocks a merge.
The Pythia design's KILL sentence was corrected to match what was built
(within a frame for cooperative code, within a quarter second through the
card's reset for any code).

## What changed because of review

Each item is pinned by a test.

**KILL that the code couldn't defeat, and that the user could reach.**
- The desktop had no user-reachable KILL at all; F12 left the agent
  running. Fixed: F5, F12 kills first, and a panel button.
- After a KILL, the host never saw the session end, and a drag already in
  progress kept playing.
- A killed job's late "cancelled" ended the next session (reproduced with
  a held TCP reply). Fixed: job generations.
- The unmaskable-KILL fallback could be disarmed by the code it stopped:
  a forged ack, or the code posting its own result. Fixed: once code has
  been posted, KILL always resets the machine.
- Queued keys landed after KILL. A host-side drain raced the guest's
  reader (keys landed at 1,498 of 1,500 offsets). Fixed with take-then-check
  in KEYIN, the one dequeue routine, in both ROM builds.

**Trust primitives.**
- A grant into a closed trust window revoked every capability. Fixed: the
  host asks the card first.
- On 1 boot in 256, writing zero ("revoke") armed a grant instead. Fixed:
  the challenge never makes zero the answer.
- Typing `pythia().serve()` could be intercepted by a shadowing global,
  `input()` or stale type-ahead. Replaced by an attach request picked up
  only at `>>>`.
- STATE was text that program output could forge. Fixed: structured
  fields, with every program string quoted.

**Silent wrong answers and dead sessions.**
- A keyboard Ctrl-C during an EXEC was reported to the agent instead of
  returning `>>>` (it broke R2).
- A deep or failing repr killed the session, in EVAL and in every STATE.
- An oversized EVAL result couldn't be decoded.
- A follow-up session wiped the session's capabilities. The GS/OS mouse
  died because granting left slot 4 switched to the card.
- A wait could end in the middle of a disk load, then never ended early on
  any GS/OS machine (the emulated 3.5" drive's motor flag never drops).
- The guest held the card's `$C800` window for a whole session, so COUT's
  row tables (and, once T6 reads disks, the GCR tables) read the mailbox:
  every newline in a session wrote into the zero page.
- `monitor()` inside an EXEC hung the session.

**Design shapes for later tiers.**
- One routine clears native state.
- "Needs a frame" travels by return, never by jump.
- The hot core never crosses banks.
- `$FC` leaf routines come from one source assembled twice.
- T3 must record frame pointers, not depths, because generators move
  frames between depths.

## Measurement

- **Active wall clock** about 6 hours: 23:41-04:16 (4 h 35 m), then
  12:31-14:10 (about 1 h 40 m), including the final verification.
  - An 8 h 15 m overnight gap (04:16-12:31) is excluded. It was idle:
    the implementer waited on a background run's completion notice that
    never came.
  - Unit-Time trailers overstate again (about 10 h for one stretch alone)
    and aren't used.
- **ROM:** `$FE` grew from 49.9 KB (T1) to 55.7 KB; `$FC` holds the str
  methods and the Pythia driver.
  - `$FE` is past the 55 KB line. Moving the `iters.s` builtins to `$FC` is
    ruled T3's first unit (T3-0).
- **Boot:** 49 → 76 frames with the generator helpers at power-on, then
  back to 50 with lazy compilation.
- **Review found real defects at about the rate units landed,** as in
  slice 1 and T1. The KILL path alone took seven rounds, each settled by a
  measurement rather than an argument.

## Process findings

- **Idle-on-notification stalls.** Twice a teammate waited on a background
  run's completion notice that never arrived (40 min, then 8 h). The fix
  that worked: the lead checks `ps` when a teammate reports "waiting", and
  agents check for themselves after 10 minutes. Saved to memory.
- **Two implementers in one tree.**
  - A whole-file stage swept another implementer's work in progress and
    dropped two committed tests.
  - An amend landed on the other implementer's commit.
  - A half-finished change left the tree not compiling.
  - Rules that worked: stage by hunk after `git diff HEAD`; never amend,
    rebase or reset; keep the tree compiling (trait defaults first).
- **Messages crossing commits.** Rulings that changed course (#72 → #76 →
  #77) reached implementers after they had committed the earlier version,
  costing a commit and its revert. A course change should name the commit
  it supersedes and ask for an acknowledgement before work starts.
- **A long verifier sweep held the shared lock for 20+ minutes** while the
  implementer was blocked. Rule: sweeps over 10 minutes are cleared with
  the lead first, and the lock is held per case.

## Open, for T3 and later

- **T3-0:** move the `iters.s` builtins to `$FC` (THUNK/LONG macros) before
  exceptions go into the hot core.
- **In T3:** the interim error hook (`; T3-HOOK`) gives way to
  `try`/`except`; generator `close()`/`throw()`.
- **Deviations to revisit:**
  - `*`/`**` in displays;
  - exec/eval inside functions see the session's globals;
  - consumers drain a generator first.
- **Pythia:**
  - a live `--agent-palimpsest` run against a real model (needs Maddy's
    endpoint);
  - the ROM's documentation strings in the prompt;
  - driving a running program (games, `input()`) needs its own design,
    and is Maddy's call.

# Review: Threadsnake T3 and Pythia P6–P7

Designs:
- `docs/design/threadsnake-tier1.md`: the T3 plan (exceptions)
- `docs/design/pythia-palimpsest.md`: P6 (exceptions to the agent) and
  P7 (interjection, context, take-over)

Branch `feature/threadsnake-t3`, 2026-10-10/11. Rulings:
`docs/reviews/threadsnake-t3-pythia-p6-mailbox.md` (74 numbered entries).

## Outcome

T3 and Pythia P6–P7 are complete: 119 commits since T2's merge (`52b8fa0`). `0e38634` doesn't build on its own (`d38984f` fixes it); it was left unsquashed, because a squash would rewrite the ~90 later hashes these documents cite.

**Threadsnake gained:**
- **Exceptions:** `try`/`except`/`else`/`finally`, `raise`, `raise from`
  and `assert`, on CPython 3.11-style static exception tables.
  - Tracebacks are recorded on arrival, and every code object has a line
    table (bytecode version 3).
  - Hard stops (KILL, the user's Ctrl-C in agent code, the timeout) pass
    `except` clauses but run `finally` blocks.
- **Limits match CPython 3.13:** 21 nested blocks counted per code unit,
  and 99 indentation levels.

**Pythia gained:**
- **P6, exceptions to the agent:**
  - Triggers: the agent's own errors; the user's uncaught errors with the
    debugger toggle on (F6 brings Pythia in, never unasked);
    `breakpoint()`; and per-session catch filters.
  - The agent can inspect frames and run code inside any of them.
  - Steering: `unwind`, `continue`, `return N`, `raise N` and `retry N`.
    The steer is the paused exception itself, travelling through the one
    unwinder (Definitions 3, as amended by #56, #62, #70 and #74).
- **P7:**
  - The user can interject in a running session, as "User" unless a
    name is configured.
  - Pythia gets a Threadsnake/Palimpsest reference, kept honest by a test
    that every builtin and method is named.
  - Take Over / Resume Agent on F4 hands back the keyboard and mouse.
- **Card fixes:**
  - The busy flag clears at every session end.
  - SOFT_RESET reaches the guest (#52).
  - A follow-up session waits for the card (#53).
  - Two gates keep agent code from starting a nested model call (#46).

**Verified at the end** (verifier's final pass, clean exports):
- The whole workspace passes, including web parity.
- ai_card passed 53/53 twice; threadsnake_pythia passes 70.
- The corpus is 511/511 identical to `817ba92`.
- 21/21 unseen T3 programs match CPython, also under torture.

## What T3 cost

| | Change over the slice |
|---|---|
| Plain benchmarks | +0–2 frames (≤0.6%) |
| `sorted` / iterable builtins | +3.7% / +4.6% |
| `sorted(key=)` | +7.1%, over #27's 5% budget (bank crossings plus the try/finally `<sort>`, #42) |
| ROM | $FE +2,071 (57,767), $FD +3,100 (19,428), $FC +11,937 (21,527) |
| Boot | 50 → 54 frames |

## What the review changed

These are the findings that changed what shipped, not the ones that were
merely confirmed:

- **#65, the user's Ctrl-C lost to the agent.** A Ctrl-C taken during the
  agent code's last long native op (`'ab' * 30000`, `join`, a constant set)
  landed after PYDONE in the driver. There it was ordinary, and
  `serve()`'s `except BaseException` made it the EXEC's result. Now Ctrl-C
  is hard anywhere while a session is live. The cost is a deviation line:
  a user program around `pythia().agent()` can't catch its own Ctrl-C. A
  press-time latch can't be built, and a session's teardown lives at
  `>>>` (#67).
- **#74, steering silently became an unwind.** An exception raised and
  caught inside a discarded frame's `finally` ended the steer, so
  `return`/`retry` quietly became an unwind. Fixed before it shipped.
- **#70, four steering objections** made before the P6c ROM was built:
  - only a bare raise re-arms the steer;
  - landing tests identity;
  - `raise N`'s value is checked first;
  - the PEP 479 exemption.
- **#62, RESULT values became a bitset** (PAUSED, CANCELLED, NOT_APPLIED),
  because "cancelled, then paused again" was otherwise unreportable.
- **#59 and #68, limits:** block depth crossed `def` boundaries (a false
  SyntaxError on valid code), and 100 indentation levels compiled.
- **#72, a test contradicted the design.** The `raise 1` test assumed a
  pause that Definitions 1 rules out, and the ROM's refusal hid it. Every
  P6c test now asserts its pause's frame before steering.
- **Earlier verifier refutations:** a quadratic compile, a 2 KB heap leak
  per unwind RESULT, long messages cut at 16 KB, F4 during a wait, the
  busy flag stuck after an error, the follow-up race, a nested
  `pythia().ask()`, `continue` with a loop frame, a double
  KeyboardInterrupt, and `done()`'s unwind re-pausing.
- **Unpinned code found by mutation:**
  - `px_hidden`'s CF_DRIVER branch and the `py_endsess` filter clear
    (#68), now pinned;
  - `px_is_token`'s identity test, settled in the close-out commit.

## Accepted deviations (pinned)

- Ctrl-C during a Pythia session is a hard stop (#67).
- Prelude generators' `throw()` and `close()` (#48).
- `return`, `raise` and `retry` aren't offered at a `breakpoint()` pause
  (#62). It's an extension later, not a change to the door.
- There's no user-side `pythia.catch` (#64).

## Process notes

- **Busy agents don't get messages mid-turn.** Lead messages to a busy
  implementer arrived only when its turn ended. The first implementer
  built four units over a held batch and was replaced (implementer2,
  briefed one unit at a time, re-reading the mailbox per commit).
- **The shared index swept other agents' work three times:**
  `6939fc3` (staged hunks), and the lead's own `7e675ec` and `468c42c`.
  `git commit -- <path>` commits the whole file, not one's own hunks.
  No history was rewritten; each sweep was recorded (#57, #62, #73).
- **Stalls on completion notices** recurred. The fix that worked was to
  check `ps` and the build lock, then nudge.
- **Wall clock is about 8 h from design to final pass,** with idle gaps.
  try/except itself landed about 90 minutes after the design. Most of
  the time went to P6c steering, which has no CPython reference
  semantics, and to P7 and the card fixes.

# The agent drives a running program

**Status:** BUILT (see "As built", at the end) · **Weight:** design · **Test command:** `cargo test --release --test threadsnake_input --test threadsnake_pythia --test threadsnake_harness && cargo test --release --lib slot::pythia`

Builds on `feature/input`. Answers the "later design" named in
`docs/design/pythia-palimpsest.md` (P4, and the `input()` note in Open).

## Situation

A Palimpsest agent acts by proposing code. The guest's `serve()` runs each
EXEC or EVAL and answers it (`rom/threadsnake/pythia.s` `py_driver`). While one
runs, `serve()` can't answer anything else, so:

- **No keys.** `Palimpsest` has no `key` action, and
  `there_is_no_key_action_and_an_exec_has_30_seconds`
  (`src/slot/pythia/palimpsest.rs`) pins that. Nothing fills the `$03B0` queue
  in a session: only the test harness does (`src/threadsnake.rs` `queue_keys`).
- **No program outlives a turn.** `run` (`CodeAct::Run`) is an EXEC stopped
  after at most 20 s. The agent sees one screen, then the program is gone.
- **`input()` can't be answered.** It raises EOFError inside any EXEC
  (`rom/threadsnake/input.s` `il_getline`, mailbox #61, #65), and `run` is an
  EXEC.
- **`getkey()`-style programs can't be reached.** They spin on `peek(0xC000)`,
  which never shows the queue. `iigs.events` does take queued keys.

What already works while an EXEC runs, without the mailbox:

- `look` and `picture`: the vision and picture taps in `src/system.rs`, which
  `run` already uses mid-program.
- `stop_code`: the stop tap in `src/system.rs` sets `rom::PY_TICKS` so the ROM's
  own timeout fires. The verdict stays owed until the program ends
  (`Env::propose_until`, `Env::verdict`).

## Proposal

`run` changes meaning: the program it starts stays running across model turns, as
one EXEC whose verdict is owed, until it ends or the agent stops it. Between turns it can look, type, wait and stop. Keys go
through System taps, not through `serve()`, on the pattern of the stop tap.

### 1. The agent's actions

In `src/slot/pythia/palimpsest.rs`. `run` is the only way to start a program:
there is no separate `start`.

| `do` | Input | Effect |
|---|---|---|
| `run` | a statement, then seconds (5 unless given, at most 20) | Starts it driven and watches that long. Returns its result if it ended, or the screen if it's still running. **It is no longer stopped** |
| `type` | text | Types the text, with no Return, unless the text says so |
| `key` | key names | `RETURN ESC TAB DELETE SPACE LEFT RIGHT UP DOWN`, names as `profile.rs` `key_name` |
| `stop` | none | The stop tap, then the owed verdict, then the result as `run` reports it |

`look`, `wait`, `note`, `patch` and `revise` keep working while a program runs.

The seconds now mean "how long to watch before the next turn", not "how long it may
live". So `CodeAct::Run` stops calling `stop_code`, and the "still running at n s, so
it was stopped there" path moves to `stop`. `Palimpsest.seen`, which keeps the screen
from before a stop, goes too: nothing was stopped, so a look is simply now.

- **Refused while one runs:** every action that needs `serve()` (`exec`, `eval`,
  `read`, `write`, `edit`, `frames` and the rest), and a second `run`. The result line
  says so and names `stop`. Nothing is posted, so nothing can hang.
- **Refused when none runs:** `type`, `key` and `stop`, with a line that names `run`.
- **`done` while one runs:** stops it first, then ends as usual.
- **CTRL-C is not offered.** A Ctrl-C at the queue's head counts as the user's
  in `vm_poll`: a hard stop, with no result for the EXEC (#52), which would end
  the session. `stop` is the agent's way. `type` and `key` refuse code 3 before
  anything is sent.

The profile holds `running: Option<String>` (the statement). A verdict arriving at any
time clears it. If it's a pause's, the statement moves to `parked`: a steer of that pause
takes the lease up again, and the program is `running` once more (Maddy's goal: a program
with a `breakpoint()` before its `input()` must still be answerable). A pause closed some
other way, by an exec at the globals, clears `parked`.

### 2. Observing without `serve()`

`Palimpsest::observe` calls `env.propose(Action::State)`, which would hang. While
a program runs it instead reports, from taps:

```
RUNNING: MINES.main(), 41 s; waiting in input(): yes; a key unread: no
TEXT SCREEN: (the 24 lines, quoted as a program's writing is)
SCREEN / PICTURE: as now
```

- **Text screen:** a new tap, on the picture tap's pattern, because an agent
  without vision has no other view. It reads what `threadsnake::screen` reads.
- **Running status:** `PY_INEXEC`, `rh_noh` and the queue's head and tail, read
  from `mem.fast` by the same tap.
- **The program's output:** the EXEC's capture still comes with the final
  result. Mid-run, the screen is the view.
- **The end:** each observe polls a new `Env::verdict_within(d)`. An owed verdict
  becomes "the program ended: ..." using the existing `ran`.

### 3. A driven EXEC

- **New `Action::Drive { source }`, wire kind 13,** with the shape of EXEC. The
  driver's `handle` treats it as kind 7 with `py_inexec = 2`, not 1. Every
  existing test of `py_inexec` is nonzero or zero, so all of them keep working,
  and every path that clears it clears this too. `Action::is_code` is true, so it
  is audited as `Code` and sets `code_posted`.
- **`input()`:** `il_getline` raises EOFError only when `py_inexec` is 1. `exec` and
  `eval` keep mailbox #65's rule; `run` no longer does. **This narrows that rule
  rather than dropping it:** a verdict can only be owed for this long in a driven
  program, because the agent is known to be holding it open.
- **`monitor()` and `run()`** stay refused inside it (`py_agent_code`).
- **A stopped program never waits:** once `py_stop` is set (the user's hard stop, a
  finally's grace) `input()` raises EOFError, driven or not.

### 4. The clock: a lease, not a removal

The 30 s limit stays armed. A new `keep` tap writes 0 to `PY_TICKS` once a frame
while `wants_keep()` is true and `PY_INEXEC` is 2, beside the stop tap.

`wants_keep` has the same card gate as `wants_stop` (`!killed && code_posted &&
!outstanding.is_empty()`) and is held by an RAII guard in the worker. So if the
worker exits, panics or is cancelled, the kicks stop, the program gets its
TimeoutError within 30 s, and the verdict arrives. That needs no ROM change, and
a dead agent can't leave a program running forever. There's no other time limit:
each turn costs a step, so `max_steps` bounds a session.

### 5. Keys: one in the queue at a time

`Env::send_keys(&[u8]) -> KeysSent { read, stuck }`. The backend holds the keys.
A new tap, once a frame:

1. Does nothing unless `wants_key()` (the `wants_stop` gate) and `PY_INEXEC == 2`.
2. Does nothing while the queue isn't empty.
3. Otherwise writes one key at `KEYQ_BUF + tail` and advances the tail, using
   `threadsnake.rs` `queue_keys`'s direct write (a bus write follows RAMWRT).
4. Logs a new `AuditEntry::Key { key }` on the card.

**Why one at a time:** it's the whole of the flow control. The 15-key limit never
comes up, "read" means read, as in Keyboard mode's `feed_keyboard`, and at most
one key can ever be stale. It gives 60 keys a second, or about 4 s for a 240-key
line, which is fine at model speed.

**Stuck:** if the queue's key is unread for 120 frames (`KEY_HOLD`), `send_keys`
returns what was read so far and drops the rest of the backend's keys. The result
line says the program isn't reading the queue, and that it may be using
`peek(0xC000)`. The one queued key can't be withdrawn, because the head is the
reader's and a tail moved back races it (`drop_agent_input` says why), so the line
says it's still waiting.

**A stale key must never reach `>>>`.** When a driven EXEC ends, by any path, the
guest empties the queue (head = tail) before `serve()` takes the next proposal or the
REPL reads a line (`py_undrive`, from `py_wait` and `py_atprompt`). The verdict can
reach the host just before that, which is harmless: `PY_INEXEC` is no longer 2, so the
key tap has stopped, and nothing but `vm_poll`'s Ctrl-C check reads the queue there.
A pause isn't an end: its key stays queued for the resume, which restores `py_dr` with
`py_inexec`. A pause that never resumes unwinds through the same restore. The guest owns
the head, so this doesn't race. KEYIN's KILLED check (#77) covers the rest.

### 6. Waiting in `input()` stops for the same reasons a loop does

`input()` waits inside the bridge's KSW (`br_tickkey`), where `vm_poll` doesn't
run. That didn't matter while it never waited in an EXEC; it does now:

- **`stop`** only sets `PY_TICKS`, and nothing is counting.
- **A lost lease** would leave it waiting forever.
- **KILL:** the card's `/RES` comes 1/4 s later (`KILL_RESET_TICKS`), which is the
  designed end, but without the "KeyboardInterrupt" the grace exists for.

So `il_getline` sets `rh_noh` to 2 in a session. `br_tick` now calls `il_frame`
(`input.s`, `$FF`), which runs the frame routine and, when `rh_noh` is 2, counts
frames as `vm_poll` does. When the card is KILLED, or the count reaches one short of
the limit, it sets `rh_noh` to 3. `br_tickkey` then returns Ctrl-C ($83), the line is
cancelled, and `il_getline` spins on `vm_poll` until it raises exactly what it raises
for a loop: the TimeoutError (`stop`'s), or the hard stop (KILL's). A real Ctrl-C
takes `il_getline`'s own path, which follows `vm_poll`'s rule for agent code:
`py_stop`, hard, no result. The clock measures 1,800 frames, as for a loop.

### 7. `iigs.key()`

`iigs.key(wait=False, /)`: the next key's code, 0-127, or None; with a true `wait`,
it waits for one. Positional only, as `iigs.wait`. Each call:

1. `vm_poll`, so Ctrl-C, KILL, the clock and the voices all work.
2. The latch: a key there is taken and its strobe cleared. A Ctrl-C in either form is
   left for `vm_poll`.
3. The queue, unless `py_inexec` is 1: a key at its head is taken, then `vm_poll` runs
   again (take it, then check KILLED: #77), and a Ctrl-C is left. An exec's code sees the
   latch only, so an `exec_in` can't take a key parked for a paused program.
4. Nothing: None, or with `wait`, back to 1.

While `iigs.events` captures, the keys are the capture's: it returns None, as
`peek(0xC000)` sees nothing then, and `key(True)` raises RuntimeError, since it could never
return. `key(True)` in an exec or eval is EOFError, as `input()` is: nothing can send those
keys. There are no modifiers and no key-up: `iigs.events` has those. An agent's keys arrive
at most one a frame.

- A `<key>` native in `ig_names`, with `IG_N` + 1, in `input.s` (`$FF`).
- The manual's `getkey()` recipe (`docs/manual/50-iigs.md`) becomes `iigs.key(True)`.
- `examples/paint.py` moves to it, so a shipped example is drivable.
- `libs/deck/events.py` needs nothing: its `peek(0xC000)` is only the fallback
  without native `iigs.events`.

### 8. What each agent target gets

Both `Env` implementations need these: `src/slot/pythia/http.rs` (desktop) and
`src/slot/pythia/link.rs` (web). The taps are in `System`, so both machines get
them. New `Slot` and `Backend` trait methods default to off, as `wants_stop` does.
The Keyboard and Applesoft targets don't change.

## Consequences

**Must hold:**
- **`getpass` stays out of reach.** No agent key ever touches `$C000` or `$C010` in
  a Palimpsest session. `libs/http/CARD.txt` promises this, and it's why this design
  leaves raw `peek(0xC000)` programs undrivable.
- A key is delivered only while a driven EXEC runs: never at `>>>`, in `serve()`,
  during a pause, or after a KILL.
- `exec` and `eval` behave exactly as now, EOFError and the 30 s limit included.
- A lost worker can't leave a program running or a verdict owed forever.
- Every agent key is in the audit log.
- The agent sees the text screen as quoted guest text, so a program can't forge a
  "<name> says:" line (P7, Whose words count).

**Follows from it:**
- The agent can answer any `input()` a program asks, and sees what the user types
  into one on the text screen, as it already does at `>>>`. This gives it no new
  authority, since a Palimpsest session is already full control, but the manual
  should tell people to use `getpass` for secrets, not `input()`.
- **Take-over:** the program keeps running with the keyboard the user's, and the
  lease keeps it alive. The worker sends no keys while held, because it stops at its
  next transition. On resume the agent looks first, and the program may have ended.
- A step is spent per model turn, so a long game costs what it costs. `wait` is
  bounded at 30 s, and `max_steps` still applies.
- `there_is_no_key_action_and_an_exec_has_30_seconds`, the schema's `kinds` golden,
  the `RUN` prompt text and the tests that pin `run`'s stop (in `palimpsest.rs`, and
  `run_stops_a_program_that_loops_forever_at_its_seconds_and_the_session_goes_on` in
  `link.rs`) change on purpose.
- **A loop costs one more turn.** After running a program that doesn't end, the agent
  must spend a turn on `stop` before it can `edit` and run again. Programs that end
  within their seconds cost nothing extra. The refusal says what to do, so it should
  cost at most that one turn; a paid call each time, which real sessions will show.
- **The agent can forget a program.** It stays running until `stop`, `done` or the end
  of the session, which uses the machine but nothing else.

**Must never happen:**
- An agent key at `>>>` runs as a statement.
- `observe` posts STATE while a verdict is owed.
- A Drive's verdict is consumed by a later proposal. The `late` counter in `http.rs`
  already guards `run`'s case.

**One-way doors:**
- **Wire kind 13** and `AuditEntry::Key`: part of the card's interface once shipped.
- **`iigs.key(wait=False)`:** a public API in the manual; programs will depend on it.
- **ROM layout:** `IG_N` + 1 shifts builtin numbers, which the build ID already
  covers for caches.

The rest is internal and reversible, including the action names, which are prompt
text.

## Verification

Each is a RED test first. Units are in dependency order and each gets one commit.

**U1. Waiting in `input()` stops** (`tests/threadsnake_input.rs`, `threadsnake_pythia.rs`)
1. In a session, with `PY_TICKS` set to the limit less 1, a program waiting in
   `input()` gets TimeoutError within 2 frames.
2. KILL during that wait prints `KeyboardInterrupt`, then the card's reset comes
   (`kill_resets`).
3. With no session, a KILLED card doesn't disturb `input()`: the user can answer.
4. Real Ctrl-C in that wait follows `vm_poll`'s rule.

**U2. A driven EXEC** (`threadsnake_pythia.rs`)
5. `Action::Drive("x = input()")`, with a key sequence queued, gives `x` the line
   and owes one verdict. The same source as EXEC still gives EOFError.
6. With no kicks, Drive stops at 30 s with the TimeoutError.
7. `monitor()` inside Drive is still refused.
8. A key queued when Drive ends is gone before the next proposal and before `>>>`,
   including after a pause is resumed.

**U3. The taps** (`src/system.rs` or `threadsnake_pythia.rs`)
9. Keep: a Drive runs past 30 s while `wants_keep`; once it's false, TimeoutError
   within 30 s.
10. Keys arrive one at a time. Ten keys into a program that reads one a second never
    overflow, and all ten arrive in order.
11. No key is written at `>>>`, in `serve()` between proposals, during a pause, or
    after KILL. Each is its own case, with `kqtail` unchanged.
12. Each key has an audit entry.
13. A program spinning on `peek(0xC000)` sees none of them, and `send_keys` reports
    stuck after 120 frames.
14. **`getpass` pin:** driven `http.getpass()` with `send_keys("hunter2\r")` leaves
    `getpass` still waiting, and a real keyboard then completes it.

**U4. The profile** (`palimpsest.rs` unit tests, `link.rs` end to end)
15. Each refusal in Proposal 1 posts nothing: `env.proposals` is unchanged. A `run`
    of a looping program returns at its seconds with the program still running, and
    `stop` then returns the result that `run` used to.
16. `observe` posts no STATE while running. A test env that hangs on STATE proves it.
17. End to end through `link.rs` (following
    `run_stops_a_program_that_loops_forever_at_its_seconds_and_the_session_goes_on`):
    a program asks twice with `input()` across more than 30 s of machine time, with a
    look between, the agent answers from what it sees, and it prints both answers.
18. `stop` on a program waiting in `input()` returns its result, and the session goes
    on with `exec`.
19. `done` while running ends cleanly, and no proposal is left outstanding.
20. Dropping the worker mid-run: the program's TimeoutError arrives and the card goes
    idle.

**U5. `iigs.key`** (`tests/threadsnake_input.rs`, `rom.rs` help checks)
21. None when idle; latch and queue both read; `wait=True` honours Ctrl-C and the
    clock; a queued key after KILL is dropped; None while capturing.

**U6. Docs:** the manual, `docs/pythia/palimpsest-context.md`, the deviations list and
the `pythia-palimpsest.md` notes. `help_lines_agree_with_the_reference` covers the
signature.

**Gates:** the test command for each unit; `cargo test --release --lib bank_report --
--ignored --nocapture` to measure `$FD`, `$FF` and the bridge; then `scripts/gate.sh`
before merge, which includes the corpus suites (about 24 min) because `defs.s` changes.

**What would show this is wrong:**
- Test 10 or 11 can't be made to hold with a tap: the queue needs the guest's help.
- Test 16 needs STATE after all: agents can't work from the screen alone. Try it with
  a real model before U6.
- The bridge can't fit U1's change, which would mean moving more out of it first.

## Open

- **For Maddy, on review, none blocking. These are what I decided; say if you disagree:**
  1. A `run` of a program that's still running is refused rather than restarting it, so
     the agent says `stop` on purpose. The same goes for `edit` and the rest: stopping a
     program silently could lose what the agent wanted to look at.
  2. `type` and `key` are refused rather than queued when no program runs. At `>>>` the
     agent has `exec`, and typing there brings back the attach and `rh_ag` hazards.
  3. Raw `peek(0xC000)` programs stay undrivable, to keep the `getpass` promise.
- **Mouse in a running program:** out of scope, though `MouseTo` is the obvious next
  tap, and a game may need it.
- **Agent `Ctrl-C`:** out of scope; `stop` covers it. Revisit if a program should catch
  `KeyboardInterrupt` from the agent.
- **Output mid-run:** the screen only. If a program scrolls past something, it's lost
  until the final capture (2,000 bytes). Add a tap if real sessions need one.
- **Risk: model behaviour.** Whether a model plays a game well at one action per turn
  isn't known until tried. Each turn is a paid model call, so a real-model trial needs
  Maddy's say-so first.
- **`feature/input` isn't merged.** This branch builds on it and its corpus suites are
  still owed.

## As built

Where the build differs from the proposal above:

- **`start` became `run`** (Maddy): one action, and it no longer stops the program.
- **The order:** U2 before U1, since a waiting `input()` needs a driven EXEC to test.
- **`input.s` is at `$FF:DC00`**, the free run above Palimpsest's firmware. `$FD`, the bridge
  and both other `$FF` runs were too small; `iigs.wait` moved there too, and `msg_hint` to
  `pdbitmap.s`.
- **The lease and status follow the backend, not the card's proposal gate.** The status has
  to see a program's end, past its verdict. Only `next_key` keeps the gate.
- **`send_keys` can't always tell.** A key queued as a program stops was read, or went with
  the queue. It says "may not have read that one" rather than guess.
- **`wait` in `iigs.key` is a bool or an int,** not any truthy value: an instance's `__bool__`
  can't run on that path.
- **Tests the work changed:** `iigs_play` measures from `play()`'s entry, as its torture
  branch and the ROM do (#76): its setup can move the first sound across a frame edge. The
  palette budget test times the PEAs themselves. The harness pins the clock.

**Known limits:**
- A Ctrl-C through the queue (only tests do that) isn't seen behind a stuck agent key: `vm_poll`
  looks only at the head. The real keyboard's goes through the latch.
- Cancel leaves a program up to 30 s of clock. KILL is immediate.
- The lease has no time limit of its own: only its release paths end it. They're the worker's
  exit (a Drop guard on the desktop, `agent()` on the web), a reset and KILL.
- After a Ctrl-C, an error raised in a `finally` prints `RuntimeError: pythia() drives the session`
  at `>>>`. It's misleading, not harmful, and a stopped loop does the same.
- Real-keyboard keys pressed before a program reads them are lost to the one-key latch, as the
  manual says.

**Tried with a real model** (Maddy, in the browser, 2026-12-08): a number-guessing game over
`input()`, played by `type`, and a program moved with the arrow keys through `iigs.key(True)`,
driven by `key`, and a super hi-res game played from `look`. All three worked. Not tried: the
desktop path with a real model, or a long session.


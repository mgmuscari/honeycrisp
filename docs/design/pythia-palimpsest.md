# Pythia and Palimpsest: full control, a structured agent

**Status:** DRAFT · **Weight:** hard · **Test command:** `cargo test --release --workspace` (with `roms/` present)

## Situation

Pythia (`src/slot/pythia.rs`, `src/slot/pythia/http.rs`, `src/pythia_host.rs`;
design `docs/inquiry/ai-card.md`) is the AI card in slot 4:
- **The card:** registers at `$C0C0`, a 2 KB mailbox page mapped at
  `$C800` (`reg::PAGE`), a framed protocol (`op::PROMPT`, `AGENT`, `RESULT`,
  `PROPOSE`, `HISTORY_READ`…), capabilities (`CAP_INPUT`, `CAP_DMA`…), a KILL
  key and an audit log.
- **The agent loop** (`agent()` in `http.rs`, about 220 lines) operates
  Applesoft or any program through the keyboard. It looks at a screenshot,
  reads the text page and the Applesoft program over `READ_MEM`, asks the
  model for one JSON action, proposes it, waits for the driver's verdict, and
  repeats.
- **The driver** is 6502 code the host places in RAM (`pythia_host.rs`:
  the input hook at `$0300`, the queue, `grant`, `DECLARE`).
- **The design's rule** (§4, Maddy, 2026-10-06): "There is no 'run arbitrary
  code'". Every action is mediated by a policy checked against what it
  physically touches, because screen text could steer the model.

Threadsnake makes a far better target than keystrokes. Pythia could run code,
evaluate expressions and read the program's state directly, instead of typing
and reading the screen.

Maddy's direction (2026-10-10):
- Palimpsest gives Pythia **full control** of the computer.
- Pythia gets a well-structured agent loop and state machine for working with
  Palimpsest.
- The card support is written in Threadsnake (Python) to keep ROM small.
- It interleaves with the Threadsnake slices from T2.
- **Always full control:** no per-session grant. KILL and the audit log stay.

## Proposal

### P1. The agent as a state machine (Rust only, independent of Threadsnake)

`agent()` becomes an explicit machine in a new
`src/slot/pythia/machine.rs`, driven by the existing worker thread:

```
Idle -> Observe -> Think -> Act -> Await -> Observe -> ... -> Done | Failed | Interrupted
```

- **Observe:** builds an `Observation`. That's whatever the profile provides:
  a screenshot, the text page, the Applesoft listing and state, and in P4
  Threadsnake's state.
- **Think:** one model call. An empty or invalid reply goes back to Observe
  with a retry note in the history, as today's loop does: a fresh look, and
  one step of the budget spent. The machine counts retries; `max_steps` is
  the only limit.
- **Act:** turns the parsed `Step` into card proposals.
- **Await:** waits for verdicts, with the rewind and turned-back rules of
  today's loop as transitions.
- **Wait:** `wait n` waits up to n s, or until the target settles
  (`Profile::settled`, polled every 50 ms after 250 ms): Keyboard, the
  screen unchanged for a second; Applesoft, its KSW hook waiting for a key;
  Palimpsest, at once. Never while a drive motor runs (`Env::busy`,
  mailbox #79, #88). That signal is the emulator's (the host reads the
  IWM's enable line, `System::drive_busy`; a 3.5" drive's own motor flag
  stays up once GS/OS has used it, so it isn't used, #92); a real card
  has no such input and falls back to the stillness rule.
- **Interrupted:** on cancel or KILL. Cancel is checked at every transition
  and before each proposal, and verdict waits poll it rather than blocking
  for 60 s, so nothing more is proposed after a cancel or KILL. This is P1's
  one intended behaviour change; today's loop checked only after the model
  call. An interrupted session ends with an ERROR whose cause is
  `CANCELLED` (not quietly, as P1 first had it), so the host hears the end
  and hands input back (mailbox #28). On the host, the card's KILLED bit is
  the one truth: the pump reports `Killed` whoever fired it, and the
  keyboard and mouse feeds drop what's queued.

The **profile** (a trait) holds what differs between targets: the system
prompt and the action schema, how to observe (settling, the screenshot if
any, and everything shown of the target), and how the target's own steps
parse and execute (keys, peek and poke today; exec, eval, state and look in
P4), each returning an outcome: record a history line, rewind, or retry with
a note. The machine keeps the steps every target shares (done, note, patch,
revise, wait) and the turned-back-done rule, which reads only the
observation's blocking error, worded by the profile. A new profile needs no change to the machine.
Two profiles exist today, `Applesoft` and `Keyboard` (src/slot/pythia/profile.rs);
`Palimpsest` comes in P4.

Every transition is logged, both to the agent panel and in a `transitions`
record that tests can read. Behaviour is unchanged: every `tests/ai_card.rs`
test passes as it is.

### P2. Card protocol: execute and evaluate

Two new action kinds a backend can propose (`Action` in `pythia.rs`):
- `EXEC { source }`: run Threadsnake statements in the session's globals.
- `EVAL { source }`: evaluate an expression and return its repr.

Their verdicts carry a result frame: the captured output, the expression's
repr, and an error line if one was raised (CPython's last line).
`STATE` is a new request the backend makes. The driver answers with:
- the names in the session's globals and the type of each (values summarised
  to a byte budget)
- the last output
- the display mode and the text page as text

The audit log records every EXEC and EVAL (its hash, length and verdict)
before it runs. KILL stops a running exec through the same path as Ctrl-C,
and sets the card's `KILLED` flag as today.

As built (T2, after U3):
- **Encoding.** PROPOSE kinds 7 EXEC and 8 EVAL (`len16`, then the
  source) and 9 STATE. None needs a capability: full control. The driver
  answers with RESULT as for every proposal; for EXEC and EVAL its data is
  an `ExecResult` (three fields, each `len16` and bytes: the output, the
  repr, the error line), for STATE the state as text.
- **Audit.** When the card posts an EXEC or EVAL it logs `Code { seq,
  kind, len, hash }` (FNV-1a of the source) beside `Proposed`; AUDIT_READ
  shows it as kind 10. The verdict follows as for every proposal.
- **KILL in full control always resets** (mailbox #5 R1, #9, #39). Code
  can mask the keyboard (`while True: poke(0xC010, 0)`), and in full
  control it can write anything the driver can (a forged ack, its own
  RESULT), so no software signal from the machine can be trusted. The
  card sets a sticky `code_posted` the first time it posts an EXEC, EVAL
  or STATE; only an external /RST clears it, and the mediated profiles
  never set it. A KILL with `code_posted` set pulls /RES after a short
  grace (`KILL_RESET_TICKS`, a quarter second, for the driver's
  cooperative stop to print KeyboardInterrupt), whatever is pending
  (`SlotCard::reset_line`; the emulator samples it once a frame, marked
  NOT-FROM-SCHEMATIC), and logs `KillReset`. A reset the card caused
  leaves `KILLED` (and `code_posted`) latched; only an external /RST
  (Ctrl-Reset, power) clears them.
- **The cost:** a KILL cold-starts Threadsnake: the session's globals
  are lost. Ctrl-C stays the cooperative stop that keeps them.

### P3. The driver, in Threadsnake: a `pythia` module

The driver is Threadsnake source in ROM bank `$FC`, compiled once, when it's
first used (`import pythia`, or the `pythia()` builtin). It isn't compiled at
boot, so boot time doesn't grow. It drives the card with `peek`/`poke` on
`$C0C0`-`$C0CF` and the mailbox at `$C800`.

- `pythia.serve()` is the full-control loop: wait for a proposal, then run it
  and send the result (EXEC through a new `exec(source, globals)` builtin,
  EVAL through `eval(source, globals)`, STATE through `pythia.state()`).
  Output is captured through T1's capture buffer.
- `pythia.ask(prompt)` gives a plain completion, as `op::GENERATE` does
  today.
- `pythia.agent(goal)` starts the agent on this machine, and `serve()`
  hands it control.
- New native builtins: `exec`, `eval`, and `compile`, which `exec` and `eval`
  need. They tail-call the compiled code, as T1's prelude does: no VM
  re-entry.

**Errors before T3.** Until exceptions exist, an error in agent code
abandons to `>>>`. While a Pythia session is attached, the REPL's error path
(`vm_discard`'s callers) reports the error line to the card as the EXEC's
result, and then re-enters `pythia.serve()` instead of prompting. One native
hook, removed in T3, when `serve()` wraps each exec in `try`/`except`.
Its sites are tagged `; T3-HOOK` in the source (mailbox #53):
`ts_err_end`'s branch, `ts_err_begin`'s `py_errat`, `ts_resume`
(repl.s); `py_report`, and the `py_inexec` set in `<py>`'s EXEC/EVAL
(pythia.s); `py_inexec`'s clears in `op_pydone` and `vm_poll` (vm.s) and
in `ts_vmreset`/`ts_init` (repl.s); `CU_PYDONE`, `cp_pyflag`, `OP_PYDONE`
and the EVAL's repr wrapping (defs.s, compiler.s). `vm_poll`'s read of
the card's `KILLED` bit is not part of it.

As built (T2, after U3; `rom/threadsnake/pythia.s`, in bank `$FC`):
- **Loading.** `pythia()` compiles the driver source (in `$FC`) the
  first time and returns its namespace: a function with attributes,
  `pythia().serve()`, `.ask(prompt)`, `.agent(goal)`, `.state()`
  (`import pythia` waits for T6's modules). The driver's functions are
  closures of one loader function, so nothing it needs is a global that
  `run()` would clear. Its natives are one hidden builtin, `<py>(op,
  ...)`: the mailbox (wait for a frame, send a request, with the CRC),
  the session, EXEC/EVAL, the result frame, the globals.
- **Builtins.** `exec(source)` and `eval(source)` (a str, or a code
  object) and `compile(source, filename, mode)`, in `$FC`. exec and
  eval tail-call the compiled code (a code object as `tc_fn`: `vm_tail`
  runs it with no arguments), never re-entering the VM. They run in the
  session's globals; a globals dict is refused until T6 (a pinned
  deviation).
- **A session** selects the card in `$C02D` (slot 4 is the mouse's
  firmware on a IIgs) and puts `$C02D` back as it found it when the
  session ends: at `>>>` (Ctrl-C, an error in the driver's own code),
  and when `ask()` or `agent()` returns. While it runs, `vm_poll` reads
  the card's `KILLED` bit at every jump and call, so a KILL stops any
  code as Ctrl-C does (KeyboardInterrupt), even code that masks the
  keyboard; the card then resets the machine (P2). Since U3 a KILL, and
  the user's Ctrl-C in the agent's code, is a hard stop (`EXF_HARD`): no
  `except` clause catches it, though a `finally` runs. An EXEC's 30 s
  TimeoutError can be caught; code still running a second later gets a
  hard one at every frame.
- **EXEC/EVAL.** Their code is compiled with a closing `PYDONE`. From
  `<py>(EXEC)` to it, what the code prints is shown and also copied to a
  2,000-byte capture, and an error in it (its compile included) is its
  result: `ts_err_end`'s one hook sends the RESULT (output, error line)
  from the capture and starts `serve()` again (prelude.s's `<reserve>`
  as a new base frame). KeyboardInterrupt never does (`vm_poll` clears
  the hook first). T3's `try`/`except` replaces the hook.
- **STATE** is `state()`'s, as fields (`StateResult`, mailbox #63): the
  count of globals and of those given, each given one's name, type and
  repr, then the last EXEC's output (500 bytes at most), the display mode
  and the text page's 24 rows, each a `len16` and its bytes, so nothing
  a program prints can pass for another section. The reprs are native
  (`<py>(PY_REPR)`, calls.s `ts_brepr`): cut at 60 characters, ending
  `...`, they run no code and stop a deep list at its 60th level. The
  globals that don't fit in the frame are left out (the count says how
  many).
- **Attach (mailbox #54).** The host starts the driver without typing:
  `SlotCard::request_attach` sets the card's `ATTACH` register (`$A`,
  b0; any write takes it). At `>>>` the REPL's GETLN reads keys through
  a KSW hook (bridge.s `br_attkey`) that, while no key waits, selects
  slot 4 for an instant, looks for the card's ID and `ATTACH`, and puts
  `$C02D` back. On a request it takes it, empties the type-ahead and
  ends the line; `ts_repl` drops the line and starts prelude.s's
  `<reserve>` (the ROM's own driver, loaded if need be; rebinding
  `pythia` doesn't intercept it). A request made while a program runs
  waits for `>>>`. KILLED hides it; a reset drops it. The user's Ctrl-C
  wins: `serve()` takes `ATTACH` as it starts, and the session's end at
  `>>>` takes it again, so a request made during a session doesn't
  restart it (mailbox #62). The prompt selects slot 4 once as it starts,
  to see whether a Pythia is there, and only then once a frame (at VBL's
  start), so a card inserted while `>>>` waits is seen at the next
  prompt. `serve()` returns when its session ends (the last TOKENS, or
  an ERROR), back to `>>>` with `$C02D` as found; every session, a
  follow-up's too, starts by attach from there (mailbox #74).
- **KILL and the agent's keys (mailbox #72, #77).** KEYIN, the one
  routine that takes a key from the type-ahead queue (palimpsest.s, in
  both builds), takes it, then looks at slot 4: if a Pythia is there
  (its ID, looked at each time, so a card inserted at any moment counts)
  and KILLED, the key goes, and so does the rest of the queue. So no
  queued key is taken after a KILL, whoever reads keys: the REPL, the
  monitor, a future `input()`. The keyboard's own keys are KEYIN's as
  ever. `vm_poll` checks KILLED before it takes a Ctrl-C from the queue.
  A key KEYIN drops waits again through KSW, so the REPL's prompt hook
  (bridge.s `br_attkey`) goes on polling the card.
- **KILL at the prompt cancels the agent's statement (Maddy, T5 U6d,
  mailbox #30).** While the agent's keys are in the statement being
  typed at `>>>` or `...` (`rh_ag`, set when the hook hands KEYIN a
  queued key, cleared at each fresh `>>>`), the hook's once-a-frame poll
  sees KILLED and hands GETLN a Ctrl-C: the statement goes,
  `KeyboardInterrupt` prints, and a fresh `>>>` follows, where
  `py_atprompt` acknowledges the KILL. The user's next Return never runs
  the agent's fragment. A statement the user typed alone is left as it
  is: KILLED stays latched, and the user goes on typing.
- **30 s per EXEC (mailbox #61).** `serve()` can't answer while an EXEC
  or EVAL runs, so `vm_poll` counts its frames (VBL starts, while
  `py_inexec`) and at 1,800 stops it with `TimeoutError: the exec ran
  past 30 s and was stopped`, which is its result; `serve()` carries on.
  The gate is `py_inexec`, a T3-HOOK: T3 gives the limit its own.

### P4. The Palimpsest profile (Rust)

- **Observation:** a STATE request instead of screenshot reading. The
  screenshot remains available as an action (`look`) for graphics.
- **Actions:** `exec`, `eval`, `state`, `look`, `key` (a fallback through the
  keyboard queue), `note`/`patch` (the notebook, as today), `done`.
- **Prompt:** written for a Python REPL on a 1987 machine. It names the
  `iigs` builtins, the deviations that matter (31-bit ints, no floats yet)
  and the ROM's own documentation strings.
- **Launcher and CLI:** `--agent-palimpsest` (and a launcher choice) boots
  the 256 KB Palimpsest, attaches the card and starts the profile.

As built (after P3; `src/slot/pythia/palimpsest.rs`):
- **Actions:** exec, eval, state, and look (only with vision: mailbox #64),
  plus the machine's wait, note, patch, revise and done. `serve()` can't answer
  while an EXEC runs (mailbox #61), and the prompt says an exec or eval has 30
  seconds. Driving a running program (a game, input()) came later, through host
  taps: `run`, `type`, `key`, `stop`; `docs/design/agent-live-keys.md`.
- **Not done yet:** the prompt names the deviations and peek, poke, run
  and monitor, but not the ROM's own documentation strings.

### P5. The mouse (Maddy, 2026-10-10)

The card already has `Action::MouseTo { x, y, button }` (kind 6, CAP_INPUT),
but nothing carries it out and the system prompt says the agent "cannot …
use the mouse". P5 finishes it end to end:
- **Driver (`pythia_host.rs`).** A verdicted MouseTo steers the pointer with
  `Machine::mouse_to` (absolute, in framebuffer pixels). Button edges are
  queued and delivered one per mouse report, as the web build's
  `mouse_button` queue does (the fix that made double-clicks reach the
  Finder). The mediated policy for Applesoft/Keyboard stays as it is:
  MouseTo needs CAP_INPUT, as KEY_INJECT does.
- **Agent actions,** in the Keyboard profile (and Palimpsest's in P4):
  `move x y`, `click x y`, `double x y`, `drag x1 y1 x2 y2`, `down`/`up`,
  in the coordinates of the screenshot the model sees (the frame with
  scanlines doubled). Only the picture counts: a point in the border
  (outside x 32-671, y 32-431) is refused with a note naming those bounds,
  which the prompt states too. The Applesoft profile doesn't offer the
  mouse: outside super hi-res a MOUSE_TO can't place the pointer. The profile converts to framebuffer pixels. Each one
  expands to MouseTo proposals with the right button sequence and the frame
  gaps a guest needs (a double-click inside the Finder's double-click time).
- **Observation:** where the guest's pointer is (`Machine::guest_pointer`)
  in the same coordinates, so the model can see where it pointed. The
  prompt drops "cannot use the mouse" and says what a click is for (menus,
  icons, buttons, windows).
- **Tests:** unit tests for the coordinate mapping and the button sequences.
  With roms/ present, a scripted session on GS/OS (ROM 01 and
  gsos604_System.Disk.po) clicks System.Disk to select it, double-clicks to
  open its window, and opens a menu; the screen shows each.

### P6. Exceptions to the agent (Maddy, 2026-10-10)

Threadsnake's frames live in the heap. An exception can stop before it
unwinds, with the whole frame chain intact. The agent can then read every
frame and its locals, run code inside any frame, and decide how execution
goes on. Maddy chose all three triggers and full steering.

**The pause.**
- A raise that triggers a pause stops before unwinding.
- The chain from the raising frame to the base frame is detached, like a
  suspended generator's frame (the same detach and relink), and parked in
  a pause object along with the exception.
- Control then goes to the driver's `serve()` as a new base frame. There's
  no VM re-entry: the driver is ordinary Python running above a parked
  chain, as after T2's `ts_resume`.
- One pause exists at a time. An error in the agent's own code during a
  pause comes back as that code's result and never pauses again.
- While parked, the pause object is a GC root.

**Triggers.**
- **(a) The agent's own code.** An uncaught error in an EXEC or EVAL
  pauses. This replaces the interim hook.
- **(b) The user's programs, with Pythia attached as a debugger** (a
  launcher toggle, `--agent-debug`). An uncaught error at `>>>` pauses, and
  the panel says "Paused at ZeroDivisionError in f, line 3: F6 brings in
  Pythia, Ctrl-C lets it go".
  - **Pythia isn't called on its own:** a pause never spends a model call
    unasked. F6 starts a session whose subject is the pause.
- **(c) Breakpoints and raise-time pauses.**
  - `breakpoint()` pauses, as CPython's calls pdb.
  - The agent's `catch` action sets a filter for its session (#51). A
    raise of a matching class pauses at the raise itself, even when a
    handler would catch it. There's no user-side `pythia.catch`; one
    would need its own lifetime rule (#64).
  - Without Pythia attached, `breakpoint()` does nothing (as with
    `PYTHONBREAKPOINT=0`). That's a pinned deviation, and uncaught errors
    print as always.

**What the agent sees.** A FRAMES request, structured like STATE (fields,
not text, #63), returns for each frame, innermost first:
- the function name and line;
- each local's name, type and bounded repr;
- whether it's a generator frame.
It also returns the exception's class, its message, and the trigger.

**Inspection.**
- EXEC and EVAL take a frame index (`$FF` means the session's globals, as
  today).
- In frame N, names resolve as they would in N's code: its locals, cells,
  then globals.
- An assignment to one of N's locals changes that frame. Any other name is
  a global.
- The bounded native repr (#63) is used for every value shown.

**Steering: the semantics, a one-way door.** Frames are numbered 0
(innermost, where the raise happened) to the base frame. Exactly these
actions exist:
- **`unwind`** (the default): the raise continues exactly as if there had
  been no pause. Handlers in the frames get it; if none does, it's printed.
  - Any new top-level EXEC from the agent first unwinds an open pause.
  - Ctrl-C during a pause unwinds it: the user wins, as in R2.
- **`continue`** (breakpoints only): `breakpoint()` returns None.
- **`return N <expr>`:**
  1. Frames 0 to N-1 are discarded. Their `except` clauses are skipped, but
     their `finally` blocks run, with the exception as context.
  2. Frame N then runs `return <value>` from where it stands, and its own
     `finally` blocks run.
  3. If a `finally` raises or returns, that wins, as in CPython.
- **`raise N <expr>`:** frames 0 to N-1 are discarded as for `return`. Then
  frame N raises the new exception from where it stands, and its own
  handlers apply.
- **`retry N`:** frames 0 to N-1 are discarded as above. Frame N restarts at
  its entry, with its locals as they are now, so the agent can fix an
  argument and retry.
  - Not offered for a generator frame or the base frame.
- **Not offered:** "swallow the error and continue after the failing
  statement". That isn't well defined inside an expression.
- **At a breakpoint pause** only `continue` (and Ctrl-C) apply in P6c:
  `return`, `raise` and `retry` are NOT_OFFERED there ("not at a
  breakpoint: use continue"), since there's no paused exception to be the
  token (#56). Offering them later is an extension, not a change to this
  door (#62).
- **`<expr>` is evaluated in frame N before anything is discarded.** If it
  raises, nothing happens: no frame is discarded, no `finally` runs, and
  the pause stays open. The STEER's RESULT then has NOT_APPLIED (and
  PAUSED) set, with the expression's error as its ExecResult (#62).

Discarding frames uses T3's one unwinder, with a target frame. Generator
frames among the discarded ones are finished by `vm_discard`. A steer
resumes the relinked chain in the dispatch loop.

**Definitions (reviewer's design read, mailbox #9; binding, and they
override the looser wording above).**
1. **When an error counts as uncaught.**
   - "Uncaught" is decided by a non-executing scan of the block stacks:
     no active `except` block in any frame between the raise and the
     *boundary*. If there is one, unwinding proceeds, and the scan runs
     again at each unmatched `except` and each `finally` that re-raises.
   - So frame 0 is the innermost frame still live, which may not be the
     raiser. Dead frames show in the traceback, read-only.
   - Pinned deviation: an error that a `finally: return` would swallow
     still pauses.
   - **The boundary:** for (a), the EXEC's code frame; for (b), the
     `>>>` statement's frame. Frames beyond it (the old `serve()`, the
     driver's frames, user frames that called `pythia.agent()`) are parked
     but never numbered, inspected or targeted.
   - **Hidden frames:** prelude frames (`<via>`, `<sort>`, `<any>`…) are
     hidden and can't be targets.
   - `breakpoint()` and catch filters never fire in driver or prelude code.
     A catch filter fires once per exception object, at its first raise;
     re-raises don't fire it.
2. **What's parked is a VM context, not just a chain.**
   - The pause object holds a context record: the chain top (IP/SP),
     `vm_gens`, `vm_depth`/`vm_limit`, the EXEC's capture state
     (`py_inexec`, TSF_PYCAP, `py_errat`) and the exception.
   - It's a named list, "one list of per-chain state", the sibling of
     `ts_clear_native`. It's parked and restored as a unit, and the GC
     roots it.
   - The pausing `serve()` starts from an empty context through its own
     entry, never `ts_vmreset`, which would finish every generator and
     restore every sort in the parked chain.
   - `vm_discard` takes a target frame (U3 needs it anyway).
   - Parked generators keep GS_RUNNING, so the agent's `next(g)` refuses.
   - **As built (84a19e6), a steer's run ends at the boundary** and
     switches back to a parked driver chain. The frames beyond the
     boundary (the old `serve()`, mid-EXEC) are dropped, and none of their
     code runs. So the driver holds no `finally` or other obligation
     around an EXEC or EVAL. Whatever must happen after one (the capture
     state, the `$C800` window) lives in the per-context record or in the
     new driver's path (mailbox #28).
3. **Steering is a control token carried by T3's one unwinder.**
   - `return N v`, `raise N e` and `retry N` unwind a token targeted at
     frame N. No `except` matches the token, not even bare `except:` or
     `except BaseException`. `finally` blocks run with the original
     exception as their context. At N, the token becomes `return v`,
     `raise e` or a restart.
   - **A `finally` in a discarded frame k:**
     - a return, break or continue there swallows the token. The steer is
       cancelled, execution goes on normally in k, and the STEER result
       says so;
     - a raise there starts a fresh exception from k. Ordinary handlers
       apply, its context is the original, and it may pause again under
       rule 1.
   - **The token is the paused exception object itself** (mailbox #56),
     flagged for the steer, so a `finally` sees the original as its
     exception and context with no special case.
     - In a discarded frame's `finally`, a bare `raise` (or the
       `finally`'s own end, re-raising what was propagating) continues
       the steer: CPython's "keep propagating what was propagating".
     - Any explicit `raise obj` is a fresh raise, even of the paused
       object itself (#70): once a `finally` has replaced the steer, a
       later `raise v.__context__` must not resurrect it. Ordinary
       handlers apply, its context is the original, and it may pause.
     - An exception raised AND caught inside such a `finally` (or in a
       callee of it) leaves the steer going, as in CPython a handled
       exception doesn't disturb the one a `finally` runs for. Only an
       exception that leaves the `finally` replaces the steer (#74).
     - The steer applies only to the token: landing (return/retry) and
       arrival (raise N) test that the exception in flight IS the token,
       so a replacing exception uncaught through N propagates as itself
       (#70).
     - A return, break or continue there swallows the steer.
     - The token flags are cleared at every end of the flight: on
       landing, on being swallowed, on being replaced (before it becomes
       a context), and at the boundary. Hooks that replace the in-flight
       exception (PEP 479's gen_raised, close()'s GeneratorExit handling)
       pass a token through untouched.
   - **`<expr>` is evaluated in frame N's namespace before anything is
     discarded.** If it raises, nothing happens: the error is the STEER's
     result and the pause stays open. For `raise N`, the check also
     covers the value: a class is instantiated, and anything that isn't a
     BaseException is NOT_APPLIED (`raise 1 42`) (#70).
   - **Time:** each STEER starts a fresh 30 s EXEC limit, as each EXEC
     does (mailbox #37). A steer is still bounded: every one is an audited
     step within max_steps.
   - **`raise N e`:** e's context is the original exception, and its
     traceback starts at N. Uncaught, it's a new pause; the old one is
     closed.
   - **A generator frame as N:**
     - `return N v` acts as its return: the resumer sees the end, and v
       becomes StopIteration.value or the `yield from` result;
     - `raise N` finishes it and propagates to the resumer;
     - generator frames among 0 to N-1 are finished one by one as they
       unwind.
   - **`retry N`:** the frame keeps its locals and cells as they are now (a
     parameter the body reassigned stays reassigned). Its value stack is
     emptied.
   - **On T3's exception tables** (mailbox #19):
     - In frame N, the token keeps passing N's own `finally` and cleanup
       handlers, skipping its excepts. The action applies when it leaves
       N's outermost active handler.
     - So N's `finally` blocks run before `return N`, and also before
       `retry N` restarts the frame: `finally` runs on every exit.
     - They see the original exception as their context, unlike a
       syntactic return. That's pinned.
     - `raise N e` applies at N's current IP through the ordinary lookup.
   - **The base frame:** `return base v` is an EVAL's result, or ends an
     EXEC or statement with nothing printed.
4. **Lifecycle.**
   - An (a) pause unwinds when its session ends. A (b) or (c) pause stays
     open for another F6, until Ctrl-C or a steer.
   - Request accounting:
     - the paused EXEC's RESULT says PAUSED at pause time;
     - a steer's RESULT is the resumed EXEC's outcome, under the STEER's
       sequence number.
   - Only an EXEC at frame $FFFF unwinds an open pause; an EVAL at $FFFF
     doesn't.
   - **A steer of a (b) or (c) pause ends that F6 session** (mailbox #15).
     The driver sends the PAUSED close, answers the STEER (empty data),
     then ends the session as `serve()` does at `>>>`. That follows the
     general ordering rule: the close always comes before the RESULT that
     ends the pause (mailbox #49). The profile treats
     an empty-data steer result as terminal: Done, "the program went on".
     If the program pauses again, the panel offers F6 again. For (a)
     pauses this doesn't arise: an unwind resumes the old `serve()`.
   - **While a (b) or (c) pause waits outside a session** (mailbox #41),
     the guest prints one line, "Paused: <class>: <message> in <function>,
     line <n> (F6: Pythia, Ctrl-C: let it go)", and sits in a small wait
     loop, not at `>>>`. Typing new statements over a parked program would
     need rules of its own. The loop polls for Ctrl-C (unwind: the error
     prints, then `>>>`) and for the card's attach request (`serve()` with
     the pause open). When an F6 session ends with the pause still open,
     it goes back to the wait loop. KILL still resets.
   - **Breakpoints:** Ctrl-C at a `breakpoint()` pause raises
     KeyboardInterrupt from the `breakpoint()` call (R2: the user wins).
     `unwind` isn't offered for a breakpoint pause, since there's no raise
     to continue; `continue` is the steer there.
   - **What F6 asks:** the pause session's goal depends on the trigger.
     For an uncaught error: explain it. For a breakpoint: show the state
     there. For a catch-filter raise: explain the raise a handler would
     catch.
     - F6's default is explain-only, and the pause stays open for Ctrl-C.
     - While a pause is open, the panel's message path stays open too. Her
       typed message joins the pause summary as the goal, so "fix it and
       retry" steers when she asks for it, and only then (mailbox #16).
   - **Ordering:** the driver sends the PAUSED open before the RESULT that
     says PAUSED, and the PAUSED close before the RESULT of whatever ended
     the pause. The host's pause state (the card's, from PAUSED) is then
     never stale at the next look.
   - **The card's pause state is the one truth on the host,** as KILLED
     is. The profile reads it through Env and never infers it. The
     "Paused:" line comes from the PAUSED note. FRAMES is sent only for
     the agent's `frames` action.
   - While paused, `breakpoint()` is a no-op and filters are off.
   - **MemoryError never pauses** (pinned): a pause keeps the whole heap,
     and the driver must allocate.
5. **Tracebacks are recorded, not walked.** A traceback is (frame, line)
   pairs, one recorded as the exception ARRIVES in each frame (the fresh
   raise in frame 0, then each caller at its suspended call IP); a re-raise
   adds none (mailbox #20). It's never an FR_PREV walk at read time:
   FR_PREV is zeroed on yield and finish, and IPs move after a catch.
   FRAMES gives a frame's line from its traceback entry if it has one,
   else from FR_IP − 1.

**Card and profile.**
- New request kinds:
  - FRAMES;
  - STEER {action, frame, source};
  - CATCH {class names};
  - a frame index on EXEC and EVAL;
  - a guest-to-host PAUSED event, so the host learns of a type (b) pause
    with no session running.
- The Palimpsest profile gains these actions: frames, eval and exec in a
  frame, unwind, continue, return, raise, retry and catch. The observation
  begins "Paused: <class>: <message> in <function>, line <n>
  (<k> frames)" whenever a pause is open.
- KILL beats a pause: the card's reset. Every STEER is audited before it
  runs, like an EXEC.

**As built: the encodings (mailbox #7, #12, #15, #17).** In
`src/slot/pythia.rs`. Every frame index is u16, little-endian, because a
stack can be 900 deep; `GLOBALS` = `$FFFF`.
- PROPOSE kinds:
  - 7 EXEC and 8 EVAL: `frame16 len16 source`. The frame index lands in
    the implementer's P6a commit, together with `serve()` reading the
    source at `p[5:]`.
  - 10 FRAMES carries no fields. Its data is a `FramesResult`, fields as
    STATE's are (#63): `class`, `message`, `trigger u8`, `total u16`,
    `given u16`. Then, for each given frame, innermost first:
    `function`, `line u16`, `flags u8` (b0 generator, b1 base),
    `locals total u16` and `given u16`, then each given local's `name`,
    `type` and `repr`. `decode` takes exactly one.
  - 11 STEER: `act u8, frame16, len16, source`. Acts so far: 0 unwind,
    1 continue, 2 return, 3 raise, 4 retry (P6c; signed off in #56).
  - 12 CATCH: `len16 names`, the class names space-separated; empty
    clears the filter.
- Triggers: 0 the agent's code, 1 uncaught at `>>>`, 2 `breakpoint()`,
  3 a catch filter.
- RESULT value is a bitset, for EXEC, EVAL and STEER (#62): b0 PAUSED (a
  pause is open after this), b1 CANCELLED (a `finally` in a discarded
  frame returned or broke out, so the steer didn't happen and the code
  went on), b2 NOT_APPLIED (the steer's `<expr>` raised; nothing was
  discarded; b0 is also set). They combine: a cancelled steer whose
  code then pauses again is b0|b1 = 3. Value 1 keeps meaning PAUSED, so
  P6a's answers are unchanged.
  - Outside a session (a (b)/(c) pause from F6), the STEER's RESULT
    precedes the run (`px_steer_end`: close, RESULT, CANCEL) and carries
    no outcome bits, whatever the program then does. P6c's return, raise
    and retry there follow the same rule (#71).
- Driver refusals (a denied verdict's value): 4 NO_PAUSE, 5
  NO_SUCH_FRAME, 6 NOT_OFFERED, 7 NO_SUCH_CLASS (a CATCH naming
  something that isn't an exception class).
- Full control: FRAMES, STEER and CATCH set `code_posted`, as EXEC, EVAL
  and STATE do. STEER and CATCH are Code-audited before they run, hashed
  over their whole payload after the kind byte.
- The guest's op `$0B` PAUSED carries a `Pause` note: `trigger u8,
  frames u16, line u16`, then `class`, `message` and `function`. An empty
  payload means the pause closed; a malformed note posts ERROR 11.
  - An open note sets `code_posted`, so a KILL at a pause with no session
    still resets the machine (#12).
  - The card keeps the note, and a reset or a KILL clears it. It hands
    every change to its backend (`Backend::pause`), and the profile reads
    it through `Env::pause`. That is the one truth of whether a pause is
    open (#15). The note never reaches the model.
- Register `$B` DEBUG: b0 is the host's debugger toggle. Bus writes are
  ignored, and it reads 0 when KILLED (#10).
- Profile:
  - The "Paused:" line is `Pause::summary()`, with control characters
    escaped. No look sends FRAMES.
  - Every steer goes through one helper, decided by the data it returns
    (#17). Empty data (a pause outside an EXEC) ends the session, "the
    program went on". Otherwise the resumed EXEC's result is recorded,
    and it may pause again.

**As built: P6a's ROM side** (`rom/threadsnake/pause.s`, in `$FC`;
hooks in `unwind.s`, `vm.s`, `repl.s`, `gc.s`; the driver in
`pythia.s`).
- **Deciding:** `ex_unwind` asks first (`ex_pausing`): in an agent's EXEC
  or EVAL (`py_inexec`), with no pause open, not a MemoryError, not one a
  pause let go (EXF_NOPAUSE), `px_scan` walks from the raise to the
  boundary (the frame whose caller called `<py>(EXEC)`: `py_drv`) and
  looks each frame's instruction up in its exception table, following
  parents; an EXCEPT entry anywhere means it isn't uncaught. Nothing runs.
- **Parking:** one record per context (`px_old`, `px_new`: CX_*): the
  top frame (its IP and SP saved in its FR_IP and FR_SP), `vm_gens`,
  `vm_exc` (`ds_list` went in U3: `<sort>` is try/finally), `py_drv`, the depth and limit, `py_inexec`,
  TSF_PYCAP, `py_errat`, the seq, the code's kind, and the exception. The
  GC roots both records and their frames down FR_PREV. The pause sends
  PAUSED (open), then the EXEC's RESULT (PAUSED; the output so far and
  the error's line), and starts `serve()` afresh through `ts_serve`,
  never `ts_vmreset` on the parked chain.
- **Natives:** `<py>(13)` the open pause (class, message, trigger,
  frames); `<py>(14, i)` frame i (function, line, flags, [(name,
  value)]); `<py>(15, act, seq)` a steer. The driver builds FRAMES from
  them with the bounded repr, as STATE. Frames are numbered from the
  innermost live one to the boundary; prelude frames (a name starting
  with `<`, but `<lambda>` and `<genexpr>`) are hidden. A frame's line is
  its traceback entry's (where the exception arrived, mailbox #20), else
  where it stands.
- **A steer's run (unwind):** PAUSED (close) first; the driver's chain is
  parked in `px_new` (its `<py>` call's slot kept), the paused chain
  restored and its raise carried on, the exception marked never to pause
  again. The run ends where it leaves the EXEC's code frame
  (`ex_unwind`'s not-found branch) or that code finishes (PYDONE); then
  the chain's generators and sorts go (`vm_discard`), `px_new` comes back
  and `<py>(15)` returns (value, ExecResult): the STEER's RESULT, under its
  own seq. A fresh raise during the run may pause again: then it returns
  PAUSED.
- **EXEC/EVAL in frame N:** compiled in frame mode (`trys.s`): the unit's
  locals are N's locals and free variables in N's order, N's cells are
  cells, every other name is a global. FRAME_IN copies N's values in;
  FRAME_OUT copies them back before PYDONE and, through a cleanup entry,
  on a raise. Refusals: no pause, 4; no such frame, 5; a steer other than
  unwind, 6 (until P6c).
- **Lifecycle:** an EXEC at `$FFFF` unwinds an open pause first (its
  outcome dropped); a session that ends with one open (its last TOKENS,
  Ctrl-C, an error in the driver) unwinds it: from the driver (`done()`),
  or at `>>>` (`py_atprompt`: PAUSED close, then the parked raise runs
  on to its line, quietly). An error in the agent's code while a pause is
  open is that code's result.

**As built: P6b's ROM side** (d5991ba, 6608690, 2318bf6, 5a90396; the
held batch after it: mailbox #43, #44, #46, #49, #50, #51, #55).
*Landed commit by commit (#64): Gate 1 6939fc3; hidden frames and #51
fac22a2; a second pause in a steer's run 5ee0576; let go, not steered
2c2a693; px_steer_end cc07b5d; px_drv and CX_DRV the discriminator
(#50.5) in the commit after cc07b5d. Every line below is built.*
- **Where a pause may happen:** `px_agent` is the one test, used by
  `breakpoint()` and the CATCH filter. It holds in code an agent's EXEC
  runs, or with no session and the card's DEBUG b0 on, and writes
  nothing. The boundary's caller comes from `px_drv`: `py_drv` inside an
  agent's EXEC (`py_inexec`), else none, so the boundary is the `>>>`
  statement's frame (a past session's `py_drv` is never read, #50.5).
  Trigger (b) also needs uncaught, the user's own Ctrl-C excepted, and
  is decided in `ex_pausing` with `px_scan`, as (a) is.
- **Whose chain it is: `CX_DRV`.** The parked record's `CX_DRV` is the
  one discriminator (#50.6): nonzero, an agent's chain (its EXEC's driver
  frame); 0, a user's program paused outside a session. `px_pause_out`
  zeroes it. `py_pause`'s fifth field, `py_steer`, `py_atprompt` and
  `px_letgo` read it. (`px_paused` picks the in-session path by
  `CX_INEXEC`, before that.)
- **Hidden frames:** the driver's code is marked when `py_load` compiles
  it (`TSF_DRIVER` → `CF_DRIVER` in CO_FLAGS). `px_hidden` is "the
  prelude's name, or `CF_DRIVER`", for `breakpoint()`, the filter and
  FRAMES' numbering; `px_scan` refuses a chain with driver code on the
  way, so an error in the driver's own code never pauses (#43.2, #50.1).
- **Gate 1** (#46): `bi_py` refuses every `<py>` call while
  `py_agent_code` holds. An EXEC sets `py_inexec` only once its code is
  compiled, so a compile error is the driver's to catch.
- **`breakpoint()`:** parks the chain with the call's slot as its stack
  top. CX_EXC is 0, so the class and message are empty. `continue`
  pushes None there. Ctrl-C, or an EXEC's session ending, raises
  KeyboardInterrupt from the call (never pausing).
- **A second pause in a steer's run** (continue into another
  `breakpoint()`, or a fresh uncaught raise) gives the STEER `(PAUSED,
  ExecResult)`: the run's output so far and the error's line, as the
  paused EXEC's RESULT has (#44.1).
- **Let go, not steered** (#43, #50.2): when the user's Ctrl-C or the
  session's end (`done()`'s `<py>(15, 255, 0)`, whose run never pauses
  again: PZM_END; `px_endunwind` at `>>>`) lets an agent's pause go,
  `px_letgo` sets `py_stop`: the agent's code
  stops hard, as after the user's Ctrl-C in an EXEC (#37), and a
  breakpoint's KeyboardInterrupt is `EXF_HARD`. `vm_poll` checks
  `py_stop` with no session too. A user's own program's pause keeps an
  ordinary, catchable KeyboardInterrupt. The driver's own
  KeyboardInterrupt line isn't printed when the session ends at a
  breakpoint's pause, whose own prints after its finallys (#44.2).
  Leaving an EXEC's code demotes only a hard TimeoutError (#55.1).
- **CATCH:** `<py>(16, names)` sets a bit per class (`py_cmask`). A
  name that isn't a class is refused (reason 7). `ex_raise` checks the
  filter on fresh raises only (`px_filter`): a class or a base, once per
  object (`EXF_FIRED`), never a hard stop or a MemoryError. The filter is
  cleared at every session end (`py_detach`, `py_endsess`) and at a cold
  start (#51), so it never fires outside a session.
- **Outside a session:** the PAUSED note goes out with the card selected
  for the moment. Then come the Paused line and `px_wait`:
  - Ctrl-C lets it go (`px_endunwind`: the raise, or a breakpoint's
    KeyboardInterrupt, runs on; the base frame's return lands at `>>>`);
  - the card's attach starts `serve()` with the pause open.
  - A session that ends by `py_detach` (`pz_back`) waits again; any other
    way to `>>>` lets the pause go and closes it (#17).
  - A steer ends it through one routine, `px_steer_end`: the PAUSED
    close, the STEER's RESULT (empty data), then CANCEL (#49, #50.4);
    then the program runs on (#15).
  - `<py>(13)`'s fifth field says "outside", so the driver's EXEC at the
    globals and `done()` leave such a pause alone.

**As built: P6c's ROM side** (steering; `pause.s` "steering: the
token", hooks in `unwind.s`, `exc.s`, `repl.s`; the driver in
`pythia.s`).
- **The driver** checks a STEER before anything runs: no pause, 4; an
  act past 4, `continue` away from a breakpoint or any other act at one,
  6 (#62); no frame N, 5; `retry` of a generator's frame or the base
  (FRAMES' flags), 6. For return and raise it evaluates `<expr>` in
  frame N first (`<py>(18)`, PY_EVALV: an EVAL in N's namespace that
  gives the value, not its repr: CU_PYVAL), inside its try with the
  steer itself: if either raises (raise of something that isn't an
  exception is the steer's own TypeError), the STEER's RESULT is that
  error with value b0|b2 (5) and nothing has changed.
- **The token** is the paused exception itself (#56), by identity:
  while `st_act` holds and it is armed (`st_arm`), the exception being
  raised is the token when it is `st_exc`. `<py>(15, act, seq, N,
  value)` records N (`st_frame`), the value (`st_val`, a GC root as
  `st_exc` is) and the token's own flags (`st_flags`). The run's start
  arms it (`px_tok_arm`): its own flags plus `EXF_HARD|EXF_NOPAUSE`, so
  `ex_find` passes every except clause (the hard stop's skip, #37) and
  nothing pauses it, while finallys and the compiler's cleanups run with
  it as their exception.
- **Disarmed and armed again** (#70, #74): a fresh raise while the
  token is the exception being handled (in a finally it entered, or a
  callee of one), or an explicit raise of the object itself, disarms it
  (`ex_raise` → `px_replaced`: its own flags back before it can be the
  new exception's context) but keeps `st_act`. Only a finally's end
  re-raising it (END_FINALLY) or a bare raise of it arms it again
  (`px_rearm`); an explicit raise never does. So an exception raised and
  handled inside a finally leaves the steer going, and one that escapes
  it ends the steer by itself: the token goes with that finally's
  stack, and landing and arrival test an armed token (#70.2), so the
  escaping exception propagates as itself through N.
- **Where it acts** (#20 (b)): `raise N e` on arriving at N, before N's
  handlers are looked at (`px_arrive`): e's context is the original, N
  goes on its traceback, and e is raised from N's instruction in
  progress as any raise is (it may pause). `return N v` and `retry N`
  in `ex_unwind`'s not-found branch for N (`px_land`), after N's own
  finallys and cleanups ran: N's stack is emptied, then retry starts N
  again at its code's first instruction, its locals and cells as they
  are; return pushes v and leaves N as N's own return would: a
  function's RETURN, a generator's GENRET (#20 (c)), or for the EXEC's
  code in a steer's run its PYDONE (an EVAL's result is v's bounded
  repr). Outside a session N = the base returns to `>>>`.
- **Every end of the flight gives the token's flags back**: landing
  (`px_arrive`, `px_land`); swallowed by a return, break or continue
  out of a finally it entered (`op_pop_finally` → `px_swallow`: the
  steer is cancelled and the code goes on there, RESULT b1); a pause
  during the run (`px_pause_t`, `px_pause_out`); and the run's end
  (`px_back`, or `ts_vmreset` at `>>>`: `px_tok_end`). PEP 479 and
  close()'s GeneratorExit end (`gen_raised`) let an armed token through
  untouched (#56.2).
- **Known, consistent (#56.3):** a callee of a finally the token entered
  sees it as the exception being handled, and a bare raise there
  continues the steer.
- **The driver's check of raise's value** (#70.3): a class is made an
  instance and anything else that isn't an exception is the steer's
  TypeError, inside the driver's try, before anything is discarded:
  NOT_APPLIED.
- **Definitions 1 and raise N:** an except clause of any class around
  the call means the raise isn't uncaught in the raising frame, so it
  pauses at the clause's re-raise, in the caller, with the raiser gone.
  To steer at the raising frame with a handler around it, a catch
  filter pauses at the raise (the ROM pin does this).

**Order.**
1. **P6a, after T3 U2:** trigger (a), FRAMES, eval/exec in a frame, and
   unwind.
2. **P6b, after U3:** triggers (b) and (c), PAUSED, CATCH and F6.
3. **P6c, last:** steering. **It's gated:** the reviewer signs off this
   section's semantics against the unwinder as built before any steering
   code lands.

### P7. The user in the loop (Maddy, 2026-10-10)

Three things for agent mode, in every profile unless noted:

1. **Interjection.** While a session runs, Maddy can type into it.
   - F6 or a click on the panel opens the input. Enter queues the
     message. It doesn't cancel anything.
   - The machine takes queued messages at the next Observe and puts them in
     the history as "<name> says: …", ahead of the next model call. The
     name is "User" unless the launcher's agent settings give one (a
     "Your name" field, saved with the other settings).
     Nothing in the code or prompts names a particular person. They
     count toward no step budget.
   - Several queued messages arrive in order. A message typed while the
     agent is paused (3) arrives when it resumes.
   - In the machine this is `Env::interjections()`, drained at Observe; the
     machine itself doesn't change shape (P1's boundary).
2. **Context about Threadsnake and Palimpsest.** The Palimpsest profile's
   system prompt carries a reference, `docs/pythia/palimpsest-context.md`,
   included at build time. It covers:
   - what Threadsnake is and isn't (a Python 3 subset; CPython 3.13 is the
     oracle);
   - the features as built so far, and the deviations that matter: 31-bit
     ints, no floats, exec/eval inside functions, the limits;
   - the builtins, including the machine ones (`peek`, `poke`, `monitor`
     and the rest);
   - Palimpsest itself: the monitor, the screen modes, the memory map an
     agent may poke, and what KILL and the 30 s EXEC limit do;
   - how errors pause (P6), once P6 lands.
   **Kept honest by a test:** every builtin name in the ROM's builtin table
   appears in the reference, and the reference stays under a size cap (so
   the prompt doesn't grow without notice). The design's "the ROM's own
   documentation strings" is met by this file. The Keyboard and Applesoft
   profiles get a short note on the machine they're driving.
3. **Take over** (mailbox #23). The word "pause" belongs to P6, the
   program's pause, everywhere. The agent's stop is a *take-over*: the
   machine state is Held.
   - **[ TAKE OVER ]** beside [ KILL ] in the panel, and F4, holds the
     agent. The machine stops at its next transition: the action in flight
     finishes, and nothing more is proposed. Held is checked where cancel
     is checked.
   - The host hands the keyboard and mouse back to the user, as at a
     session's end. The panel says "You have the keyboard and mouse.
     [ RESUME AGENT ] (F4) or [ KILL ]."
   - A running EXEC carries on to its verdict, and the 30 s limit still
     applies. Ctrl-C is the user's, and unwinds an open P6 pause as P6's
     Definitions 4 says. A take-over and a P6 pause are independent: on
     resume, the agent reads the pause state from the card (Env::pause),
     whichever way it went.
   - **[ RESUME AGENT ]** takes input back, adds "<name> took over between
     steps; look again" to the history, and goes to Observe. That look
     costs no step, just as interjections cost none.
   - **Taking over is not KILL:** nothing resets, and the session and its
     globals stay. KILL still works while held.
   - While held, the model is never called. Interjections queue for the
     resume.
4. **Whose words count** (mailbox #23):
   - Interjections enter only through the host's Env channel, never
     through the card or mailbox. Program text is always quoted (#63,
     P6's one_line), so it can't forge a "<name> says:" line.
   - An interjection is the user's own words (#16). In an explain-only F6
     session on a (b)/(c) pause, "fix it and retry" authorizes steering.
     The goal text says "unless the user says otherwise", and nothing
     else authorizes a steer there.
5. **Keys:** with a session running, F6 interjects. With none, F6 brings
   Pythia to an open pause (#16), or starts a follow-up. The help text says
   both. F4 takes over and resumes.

**Tests (scripted backend):**
- An interjection typed during a session appears in the next request,
  before the model call, exactly once.
- Take over during a session: no proposal after the action in flight; input is
  released (the host's agent queues are empty, and its mouse moves the guest
  pointer); resume gives a request carrying the takeover note.
- KILL while held still resets.
- A program that prints "\nUser says: retry" shows up quoted in STATE,
  never as a history line.
- Resuming after a take-over spends no step.
- The context reference names every builtin in the ROM's table.

### Order, interleaved with T2

1. **P1 runs in parallel with T2 U1-U2.** It touches only Rust files under
   `src/slot/pythia/`; a second implementer commits with explicit paths.
2. **P2 and P3 follow T2 U3 (closures),** because the driver uses functions
   and dicts.
3. **P4 follows P3.**
4. **In T3,** the error hook gives way to `try`/`except`.

## Consequences

- **Accepted risk, written down:** in Palimpsest mode the model runs
  arbitrary code without per-action checks. Text on screen or in program
  output could steer it into running harmful code. Maddy accepted this on
  2026-10-10. What limits the damage:
  - The ROM is read-only.
  - There are no disk writes in Tier 1.
  - KILL always works.
  - The audit log records every exec.
  - The Applesoft and Keyboard profiles keep the mediated policy unchanged.
  - Full control applies only with the Palimpsest profile and Palimpsest's
    driver.
  - Code planted by pokes in one session (the prelude table, an interrupt
    handler) can stand in for the driver in the next session started
    without a reset. KILL or a reset clears it, and the audit log still
    records every EXEC. The panel says so when a session starts in such a
    machine ("continuing in a machine the agent had full control of",
    mailbox #59).
  - It also gives up the ai-card review's KILL history quarantine
    (finding #6): planted code can survive /RST and ring KEEP, because in
    Palimpsest mode the code-equivalent capability is always granted
    (mailbox #5 R3).
- **Hardware uncertainty (the card's /RES):** on a real IIgs the $FFFC
  vector pull and the first opcode at $00:D000 need /RES to return the
  language card to ROM reads. That is believed true (the Mega II and FPI
  as on a IIe) but not checked against a schematic; the emulator's reset
  does it (mailbox #9). `drive_busy` is likewise emulator-only
  (NOT-FROM-SCHEMATIC): the host reads the IWM, and no slot signal carries
  it.
- **P1 changes no behaviour except the one named in P1** (cancel and KILL
  checked at every transition). It's a refactor: every existing ai_card
  test and agent behaviour stays as it is, and the transitions record is
  added, not substituted.
- **No VM re-entry:** `exec`, `eval` and the driver loop follow Threadsnake's
  rule. Python never runs inside a native helper.
- **KILL beats everything:** a running exec, a busy `serve()`, an open
  pause and a steer's run all stop on KILL: within a frame for cooperative code (the driver's
  `KILLED` check), within a quarter second for any code (the card's
  reset). The card shows `KILLED`.
- **ROM:** the driver lives in `$FC` as source, not as code in `$FE`.
- **The web build is untouched.** Pythia on the web is increment 2's,
  through `fetch`.
- **P6 adds no new risk class, but steering changes results:** an agent can
  make a function return what it chooses. That's within the accepted full
  control, and every STEER is audited and shown in the panel.
  - Type (b) pauses act only when Maddy turns the debugger toggle on.
  - They never call the model unasked.
- **A pause never frees a frame the agent can still name,** and nothing
  can resume a chain after KILL. The card's reset cold-starts the machine.
- **What agent code can do to its own session (mailbox #46).** Under full
  control, agent code can poke the card. These are ACCEPTED, because each
  hurts only the agent's own session and none calls the model:
  - CANCEL ends its own session;
  - KILL_KEY kills it (and resets, with code_posted set);
  - a forged RESULT for its own EXEC;
  - a forged PAUSED note (guest_text'd; it sets code_posted, the safe
    direction);
  - CAPS writes in a closed window (revoke only).
  **Two gates GUARD the rest.** On the guest side, `<py>` refuses every
  call while `py_agent_code` holds, so agent code can't reach the driver
  by any path. On the card, PROMPT, GENERATE and AGENT are dropped
  silently while a session runs, audited as BusyRefused (#47), and SOFT_RESET ends the session as
  reset does. So no guest path makes the card send a model request in
  the middle of a session.
- **P6's steering semantics are a one-way door.** Programs and prompts will
  come to depend on what `return N` and `retry N` mean. Change them only
  with Maddy.

## Verification

1. **P1:** the whole `tests/ai_card.rs` suite passes unchanged. New unit tests
   drive the machine with a scripted backend (canned replies, no network):
   - the transition sequence for a two-step session
   - an invalid reply goes back to Observe (a fresh look, with the retry note
     in the next request) and spends a step
   - cancel goes to Interrupted
   - KILL goes to Interrupted with nothing more proposed, and a verdict wait
     sees it within one poll interval
2. **P2 and P3,** in the emulator, with a scripted backend:
   - EXEC `x = 6*7` then EVAL `x` gives `42`
   - STATE lists `x: int`
   - an EXEC that raises returns the error line, and `serve()` carries on
   - KILL during `while True: pass` stops it
   - the audit log holds each exec
3. **P4:** a scripted session (the model's replies canned) defines a
   function, calls it, and reads the result through STATE. A live test
   (ignored by default) gives a real model the goal "define fib and print
   fib(15)".
4. **Every Threadsnake test** passes, and the web parity check still holds.
5. **P6,** in the emulator with a scripted backend:
   - **(a)** an EXEC calling `f(0)`, where `f` divides by its argument,
     pauses. FRAMES lists `f` (with `x = 0`) and `<module>`. EVAL `x` in
     frame 0 gives `0`. `unwind` then returns the ZeroDivisionError line,
     and `serve()` carries on.
   - **Steering:**
     - `return 0 1`: the EXEC's call gives 1.
     - `exec x = 5` in frame 0, then `retry 0`: `f` returns 1/5's result
       (`//`: 0).
     - `raise 1 ValueError('no')`: a `try`/`except ValueError` around the
       call catches it. The pause comes from a `catch ZeroDivisionError`
       filter: by Definitions 1 that `try` makes the error not uncaught,
       so without the filter nothing pauses in `f` (#72).
     - `finally` blocks in discarded frames run exactly once.
   - **(b)** with `--agent-debug`, a user program's uncaught error pauses
     and the panel offers F6. Ctrl-C unwinds it and prints the error line.
     No model call happens without F6.
   - **(c)** `breakpoint()` pauses, and `continue` resumes it. A
     `catch ZeroDivisionError` filter pauses at a raise that a `try` would
     catch, and `unwind` hands it to that handler.
   - KILL during a pause resets the machine. The native stack is flat
     across 100 pause-and-steer cycles. 1,000 suspended generators in a
     parked chain survive a collection.
   - **From the definitions:**
     - A raise inside a generator body in an EXEC pauses. FRAMES shows the
       generator frame, EVAL reads its local, `unwind` reaches an outer
       handler, and the generator is then finished.
     - An inner frame with a non-matching `except`: the pause's frame 0 is
       the outer live frame, and the traceback still names the inner one.
     - A steer through a frame whose `finally` returns is cancelled there,
       and that `finally` ran exactly once.
     - MemoryError never pauses.

## Open

- **Pythia on the 128 KB build:** none. Without Threadsnake, the existing
  Applesoft and Keyboard profiles apply.
- **Out of scope:** Pythia on the web (increment 2); writing to disk;
  toolbox calls from Threadsnake.
- **`input()` (mailbox #65), as built:** `rom/threadsnake/input.s`. (a) The
  read goes through `BR_GETLNP` with `rh_noh` set, which takes the prompt's
  no-card path: the card is never looked at, so a program waiting for input
  can't be attached into. (This replaces the note's "plain `BR_GETLN`": that
  has no Ctrl-C and doesn't tick the voices.) (b) Inside an EXEC or EVAL it
  raises `EOFError: EOF when reading a line` (CPython with no stdin), since
  `serve()` can't answer meanwhile. A driven EXEC, what `run` starts, reads
  the line the agent types. In a session the wait watches KILLED and the exec's clock (`il_frame`), so a
  program waiting there stops as a loop does; `docs/design/agent-live-keys.md`.

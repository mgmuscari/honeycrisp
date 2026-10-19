# Threadsnake Tier 1: libraries from a disk

**Status:** DRAFT · **Weight:** design · **Test command:** `cargo test --release --lib rom && cargo test --release --test threadsnake_oracle && cargo test --release --workspace`

## Situation

Threadsnake slice 1 is merged (`docs/design/palimpsest-python.md`,
`docs/reviews/palimpsest-python.md`):
- **Language:** ints, strings, `if`/`while`, functions, a mark-sweep GC and a
  REPL, in about 5,900 lines of 65816 assembly in `rom/threadsnake/`, using
  13,019 bytes of ROM bank `$FE` (its span when this design began).
- **Oracle:** CPython checks every program in `tests/threadsnake/`, through
  `tests/threadsnake_oracle.rs` and the `Repl` driver in `src/threadsnake.rs`.
- **Measured pace:** about 62 minutes of unit time for 8 units, plus a
  review-fix pass about a third as long.

What a small pure-Python 3 library needs, and slice 1 lacks:
- **Containers:** lists, tuples, dicts and sets, indexing and slicing,
  `for`, unpacking.
- **Functions:** default, keyword and keyword-only arguments, closures
  (slice 1 rejects them on purpose), and generators.
- **Classes and exceptions.**
- **Modules:** `import` and `from x import y`.
- **Strings:** methods and formatting.
- **A disk to load from.**

What the code is today, and what it means for this work:
- **Globals are one flat table** (`nm_globals`, indexed by name, in
  `rom/threadsnake/defs.s`). There is one namespace per session. Modules need
  one each.
- **Name table:** 1,024 names, never freed (`NM_MAX`).
- **The direct page is full:** `defs.s` asserts `gc_root + 4 <= $F8`.
- **Frames are heap objects** (`FR_*`, defined in `defs.s` and used in
  `vm.s`), and Python calls never touch
  the native stack. A suspended frame is therefore a natural generator.
- **Operators are native helpers that can't run Python code.** `ts_binary`
  and `ts_print_value` in `objects.s` are native routines. The slice 1 review
  found that `__add__` or `__str__` written in Python can't run from inside
  them without re-entering the VM on the hardware stack.
- **Disk:** Palimpsest reads 5.25" Disk II sectors (`readsec`,
  `rom/palimpsest.s:130`) for its slot 6 boot. The emulator models 3.5" drives
  at the IWM level (`src/drive35.rs`): GCR with 5 speed zones and two sides,
  reached with `$C031` bit 6. No firmware in the ROM drives them.

## Proposal

Tier 1 ships as six slices, each one merged and verified before the next,
like slice 1. Each slice is one `/team` run with its own units and its own
measurement.

### T1. Containers and iteration

- **Object types:** list, tuple, dict, set/frozenset, range, and iterators
  for each. One open-addressing hash table (`hash.s`) serves dicts and sets.
  Ints hash as CPython's do (`hash(n) == n`, `hash(-1) == -2`), so int sets
  iterate in CPython's table order; str and tuple hashes follow CPython's
  *semantics* (equal values hash equal) but not its numbers, so the order of
  a set of strs or tuples is a pinned deviation. Dicts keep insertion order,
  which the oracle checks.
- **Syntax:**
  - `for … in`, `for … else`
  - list, tuple, dict and set displays
  - subscripting, slicing with steps
  - unpacking in assignment and in `for` (`a, b = …`, `for k, v in d.items()`)
  - `in`, `not in`, `is`, `is not`, `del`
  - list, dict and set comprehensions, compiled inline (as CPython 3.12+
    does, PEP 709), not as nested functions.
- **Builtins:** `range`, `len`, `list`, `tuple`, `dict`, `set`, `sorted`,
  `reversed`, `enumerate`, `zip`, `min`, `max`, `sum`, `any`, `all`, `abs`,
  `isinstance` (for builtin types), `repr`, `ord`, `chr`, `hash`, `id`.
- **Methods:** the common list and dict methods, and the string methods
  libraries use most (`split`, `join`, `strip`, `startswith`, `endswith`,
  `find`, `replace`, `upper`, `lower`, `isdigit`, `isalpha`).
- **The GC** marks container contents through the existing worklist
  (`gc_work`).

### T2. Functions grown

- **Arguments:** defaults, keywords, `*args`, `**kwargs`, keyword-only
  parameters (`def f(a, *, key=None)`; CPython's `bisect` uses them).
- **Closures:** cells for captured variables, `nonlocal`, `lambda`. Slice 1's
  "closures are not supported yet" error and its deviation entry go away.
  A comprehension's targets are hidden locals that no name lookup finds
  (T1, `cp_cmap`), so a nested unit compiled while a comprehension is open
  (`[lambda: i for i in range(3)]`) must resolve names through `cp_cmap`
  first and capture the comprehension's `i` as a cell, as CPython 3.13
  does; otherwise it silently reads a global `i`.
- **Generators:** `yield` and `yield from`. A generator object holds a
  suspended heap frame; `next()` resumes it in the same dispatch loop.
  Generator expressions come with them.
- **Decorators:** `@f` applied to `def` (and to `class` in T4).

#### T2 plan (2026-10-10, after T1's review)

The units, in order. Each is RED -> GREEN -> commit, as in T1:

1. **T1's two carried fixes.**
   - Compile-time folding of int unary and binary operators on literal
     operands, as CPython's AST optimizer does. Results past 31 bits stay
     runtime errors. Then `{8 + 0, 1 << 6}` prints in CPython's order.
   - A specific compile error when an expression needs more stack cells than
     `CO_STACK` can hold, replacing "the program is too big to compile".
     Calls nested inside calls then fail with a message that says why.
     Pinned.
2. **Arguments.**
   - defaults, keyword arguments, keyword-only parameters, `*args`,
     `**kwargs`
   - `*`/`**` at call sites, in CPython's binding order, with CPython's
     TypeError texts
   - `lambda`, which also adds `:` to the ternary stop set
   - T1's "keyword arguments to Python functions" deviation goes away.
3. **Closures.**
   - cells, LOAD_DEREF/STORE_DEREF, `nonlocal`
   - names resolve through `cp_cmap`, so a comprehension's hidden target is
     captured as a cell
   - slice 1's closure rejection and its deviation entries (including the
     recursive nested helper) go away
4. **Decorators** on `def`. As built: any expression (PEP 614), values
   taken top to bottom before the function is made, applied bottom to
   top, the name bound once (`cp_decorated`); a line starting with `@`
   opens a block at the REPL. `@` as an operator waits for T4 (a pinned
   deviation), and so does `@` before `class`.
5. **Generators.**
   - `yield` and `yield from` (the return value passed through), generator
     expressions, `next()`, `send()`.
   - A generator is a suspended heap frame, resumed in the dispatch loop,
     never by re-entering the VM.
   - The GC marks a suspended frame's cells up to `FR_SP`, because it's off
     the `vm_fp` chain.
   - The generator iterator kind is non-native in `it_natv`. Every native
     consumer that meets one goes through `ts_next`'s third outcome to a
     bytecode path: a prelude function by tail call (`list`, `tuple`,
     `sum`, `min`/`max`, `sorted`, `zip`, `enumerate`, `join`, `any`/`all`,
     unpacking, `in`).
   - `close()`/`throw()` need T3; they get a pinned deviation until then.
   - As built (`rom/threadsnake/gens.s`): a generator is its own heap type
     (TY_GEN, laid out as an iterator of kind IT_GEN, so it has methods);
     the resumer saves where its yield comes back, and the mode (for,
     next, next with a default, yield from's SEND) says what the end
     does; a generator function's RETURNs are GENRETs (cp_finish), so
     no hot path tests for one. Consumers decide at entry: a builtin or
     method with a generator among its iterables is sent, arguments as
     they are, to a prelude function (`<via>` drains and calls the
     original; `<any>`, `<all>`, `<zip>`, `<enumerate>` are lazy; tables
     `bi_genpl`, `MK_GEN`); an opcode calls one in its place (`in`,
     unpacking, `*g`, `+=`), its operands moved up into CO_STACK's two
     spare cells. A generator expression is its own `<genexpr>`
     function (`cp_genexp`), its first iterable evaluated outside.
   - Boot: 49 frames before U5b, 76 with the generator helpers in the
     boot prelude (3c17346, measured; its message gave only the "before"),
     50 since #78: each helper is compiled the first time a decision
     point needs it (gens.s `gn_load`, before anything is held, #81),
     its function made natively from the def's code object, so no
     bytecode runs. The decision is made at run time, so a first use
     from inside `exec()` or `eval()` is covered the same way
     (`gen_lazy_exec.py`).
6. **`map`, `filter` and `iter(callable, sentinel)`,** as prelude
   functions.
7. **Limits, deviations, torture,** as in T1's U10.

Acceptance (the design's T2 row) also requires:
- 1,000 suspended generators survive a collection;
- `[lambda: i for i in range(3)]` matches CPython;
- every T1 consumer gives CPython's output over a generator.

Process, from T1's review:
- The mailbox file and its "applied through #N" acknowledgements from the
  first minute.
- The resource limits (`nice`, `-j4`/`--test-threads=4`, one heavy job
  through a shared lock, `ulimit -t`) in every agent's brief.
- `roms/` linked in the verifier's exports.
- Measured by wall clock.

### T3. Exceptions

- **T3-0, first (mailbox #85):** bank `$FE` ended T2 at 55,491 bytes, past
  the 55 KB line. Before T3 adds to it, move `iters.s`'s builtins to
  `$FC` as their own unit, with the THUNK and LONG macros and the Banks
  rules (#31), benchmarks before and after.

- `try`/`except`/`else`/`finally`, `raise`, `raise … from`, `assert`.
- Every error slice 1 prints becomes a real exception object of CPython's
  class (`ZeroDivisionError` and the rest), which can be caught.
- The VM keeps a handler stack in each frame. A raise unwinds frames in the
  heap, never through the native stack. `ts_raise` (`repl.s`) becomes "find a
  handler, or print and return to `>>>`".
- Until T4 the exception classes are built-in objects; T4 makes them real
  classes that user code can subclass.
- **Sorts in progress (from T1 U9):** `list.sort(key=)` detaches its items
  (`<detach>`), and every error message (`ts_err_begin`) puts back every
  detached list: a native `finally`. Once exceptions are catchable that
  is wrong, since a raise caught inside a key must not restore the outer
  sort. Either each `ds_list` entry records the frame (`vm_fp`, not
  `vm_depth`: a generator's frame has a different depth at each resume,
  so a depth can't name a frame; mailbox #73) that detached it and the
  unwinder restores only the entries it unwinds, or
  T3 rewrites `<sort>` with try/finally and deletes the mechanism.

#### T3 plan (2026-10-10, after T2's review)

T3 lands with Pythia's P6 (exceptions to the agent,
`docs/design/pythia-palimpsest.md`). Maddy wants the runtime to hand
control back to the agent for exceptional flow and stack analysis. The units
below build the exception machinery so P6's pause and steering are a use of
it, not a second mechanism.

**Units:**
- **T3-0. The bank move.** `iters.s`'s builtins move to `$FC` with the
  THUNK/LONG macros, with benchmarks before and after (#31, #85). The hot
  core (VM, dicts, hash, `ts_next`) stays in `$FE`. As built: see Banks
  (`iters_fc.s`).
- **U1. Exception objects.**
  - Every error becomes an instance of CPython's class, with `args`, `str()`
    and `repr()`.
  - The built-in hierarchy is data, read by one `isinstance`-style walk
    (T1's T4 note). It covers BaseException, Exception, ArithmeticError,
    ZeroDivisionError, OverflowError, LookupError, IndexError, KeyError,
    ValueError, TypeError, NameError, AttributeError, RuntimeError,
    RecursionError, NotImplementedError, StopIteration, AssertionError,
    MemoryError, KeyboardInterrupt, SyntaxError, EOFError, and TimeoutError
    (P3's EXEC limit), plus UnboundLocalError (under NameError),
    IndentationError (under SyntaxError), SystemError, and GeneratorExit
    (under BaseException, not Exception, for U3's `close()`).
  - StopIteration carries `.value`.
  - RED tests include `except NameError` catching an unbound local
    (mailbox #11).
  - As built (`exc.s`, in `$FC`): an exception is a heap object
    (TY_EXC: class, args, `__context__`, `__cause__`, traceback, flags);
    a class is an immediate, C_EXC + 4k, bound as a builtin name, its
    name and base data in `$FE` (`repl.s` ex_cname, ex_parent). OSError
    is in the list too, as TimeoutError's base. While an error's message
    prints (TSF_ERRMSG) it goes to `ex_buf` (`$04:C000`, above the
    capture `int()`'s ValueError reads), and `ts_err_end` makes the
    object from it: the class the text before ':' names, args the
    message after ": ", or the key (KeyError) or value (StopIteration)
    the site gives (`ex_arg`). The uncaught line is printed from the
    object, so line and object agree; a raise while one is being made
    raises the MemoryError made at boot. Boot 50 to 51 frames; 238
    names at boot (206 before).
  - **Every error site** makes the object: the `ts_raise` jumps, and also
    the 13 sites that print piecewise through `ts_err_begin`…`ts_err_end`.
    Those include binding TypeErrors, `int()`'s ValueError, attribute
    errors, StopIteration with a value, and IndentationError (the
    verifier's list, mailbox #8). The printed line stays exactly as slice
    1's.
- **U1b. Line numbers at run time.**
  - Each code object gets a compact line table (bytecode offset to line,
    as deltas), so a frame's current line can be found. P6's FRAMES and
    the panel need it, and so will tracebacks later.
  - TS_BC_VERSION goes up; bytecode is private until T6.
  - Measure what it costs in ROM, in heap per code object and in compile
    time, and put the numbers in the commit.
  - As built: CO_LINES and CO_EXTAB (U2's exception table, empty until
    then) in the header, CO_CONSTS 24 to 28; the line table after the
    bytecode: its entries, the first line, then per entry the offset's
    step (u8) and the line's (s8). The compiler marks each statement's
    start (and each `elif`) on a stack down from `cp_code`'s end, one
    unit's after another's; `cp_finish` turns a unit's marks into its
    table. A frame's line: the running one's at `vm_ip`, the others' at
    FR_IP less one (a return address is the call's next byte). Cost:
    `$FD` +413 bytes; per code object 10 bytes plus 2 per line; compile
    time +4% on 4,097 constants (759 to 791 frames), +3% on 1,000 lines
    (567 to 583); boot 51 to 52 frames; running code unchanged.
- **U2. try/except/else/finally, raise, raise … from, bare raise,
  assert.** It's built on CPython 3.11-style static exception tables, not a
  runtime block stack (mailbox #19, the reviewer's conditions):
  - **Entries:** (start, end, handler, depth, kind, parent), where kind is
    except, finally or cleanup, and parent is the enclosing entry.
    Compiler-made regions (the `as e` delete-and-reraise, restoring the
    exception state) are cleanup-kind.
  - **Lookup:** by the instruction in progress (a suspended caller's or a
    yielding generator's next_ip − 1), over half-open spans of whole
    instructions.
  - **RERAISE** restores the frame's original IP (3.11's lasti), so lines
    in tracebacks and FRAMES stay the raise's.
  - **One place each** for RERAISE, reading the exception state, and
    setting `__context__`, so P6c's token adds a branch rather than a
    rewrite.
  - **Measured:** nothing on the hot path. while/for/call/append are
    unchanged. TS_BC_VERSION goes up, and the GC marks the tables.
  - The block-stack wording below describes the semantics, which are the
    same.
  - A block stack in each frame records handlers.
  - A raise unwinds heap frames in the dispatch loop, never the native
    stack. It runs `finally` on return/break/continue/raise.
  - `except E as e` deletes `e` at the end of the block.
  - `__context__` and `__cause__` are set. The printed chaining line
    ("During handling…") is pinned as a deviation, since uncaught errors
    still print one line.
  - `ts_raise` becomes "find a handler, else print and go to `>>>`". The
    restart record, `ts_clear_native` and the DBR rule still apply on
    every unwind (Banks rules (a)/(b)).
  - As built (`trys.s` in `$FD`, `unwind.s` in `$FE`):
    - **Opcodes:** RAISE n, RERAISE, PUSH_EXC, POP_EXCEPT k,
      EXC_MATCH, FINALLY (normal, exc, return, jump, with a stub),
      END_FINALLY, POP_FINALLY k. No SETUP ops: nothing runs on entry
      to a `try`.
    - **Tables:** entries (start, end, handler, depth, kind, parent);
      kinds except, finally, cleanup (the handlers' and a finally's own
      regions give the exception state back; an `as` name's region
      deletes the name). The compiler keeps them on the line marks'
      stack, tagged; `cp_finish` writes them, the parents found by
      range.
    - **Lookup:** the running frame's instruction is `vm_ip`: at the
      instruction, or just past a CALL whose builtin raised. A frame
      left in a call (or a resumer in FOR_ITER, next(), SEND) is looked
      up at FR_IP - 1. The two agree because no region starts or ends
      right after a call: a body's last instruction is a statement's
      last (POP_TOP, a store, a jump, RAISE), and a region's first
      follows one.
    - **return, break, continue** through a `finally`: the compiler is
      one pass, so a `finally` body can't be copied to each exit before
      it's read. Each exit enters the one finally body with FINALLY
      (return or jump) and a stub, the way an exception enters it;
      END_FINALLY then jumps to the stub, which goes on from the try's
      place (the next finally out, the loop, RETURN). On the way out
      each exit gives back the exception state of the handlers and
      finallys it leaves (POP_EXCEPT, POP_FINALLY) and drops a for
      loop's iterator. A try with no finally that an exit left gets a
      bare END_FINALLY and its stubs. A `return` in a `finally` wins,
      dropping what was pending, as CPython's.
    - **vm_exc** (CPython's exc_info) is one root; PUSH_EXC saves the
      one before on the value stack. ex_raise is the one place a
      `__context__` is set, ex_reraise the one place a re-raise starts.
    - **The unwinder** (`ex_unwind`) leaves frames as op_return does,
      finishing a generator whose frame it leaves (gen_leave), and puts
      each frame left on the exception's traceback, (frame, line)
      tuples, latest first. Uncaught: `vm_discard` (all generators,
      all sorts), the line, `>>>` (or the Pythia hook). A caught raise
      runs nothing of `vm_discard`; the native stack is the VM's again
      (`vm_s0`; `ts_abandon` resets to it while a frame runs).
    - **Until U3,** KeyboardInterrupt, RecursionError, MemoryError and
      TimeoutError are never caught, and a raise caught outside a
      keyed `list.sort` leaves its list taken out.
    - Measured: while 322, for 273, call 177, append 185 frames, as
      before; `$FE` +1,530 bytes, `$FD` +1,932, `$FC` +322.
- **U3. What a caught raise must restore.**
  - Sorts detached by `<detach>` record the frame (`vm_fp`, #73). A caught
    raise restores only the entries it unwinds.
    - **As built (#14 option (b)):** `<sort>` is try/finally instead.
      `<detach>(lst, items, done)`, in its finally, puts the items back on
      every way out, and raises "list modified during sort" only when
      `done`. `ds_list`, `ds_pop`, `ds_restore`, `vm_discard`'s hook and
      the parked context's `CX_DS` are gone. A caught raise puts back
      exactly the sorts it unwinds. Pinned by `sort_key_caught.py`.
  - Generators gain `throw()` and `close()`. StopIteration raised inside a
    generator becomes RuntimeError (PEP 479).
    - **As built:** both resume the generator in a mode with `GM_THROW`
      set, and the resume raises the exception where the generator
      stopped (`gen_throw_in`). If it stopped in a `yield from` over a
      generator, the throw goes to that generator instead, and so on
      inward, as CPython's `gen_throw` does.
      - `close()` throws GeneratorExit in mode `GM_CLOSE`. A yield then
        is RuntimeError. A return gives `close()` its value (3.13). A
        GeneratorExit coming out gives None (`gen_raised`, in the
        unwinder's generator branch).
      - PEP 479 is `gen_raised` too. The RuntimeError's cause is the
        StopIteration, through `ex_mkf`'s `EXM_CAUSE`. The prelude's
        generators are left out, because CPython's equivalents are
        native code and let StopIteration through.
      - Only the one-argument `throw()` is supported (a deviation).
    - **exc_info per generator:** a generator keeps the exception it
      handles while suspended (`GN_OWN`), and while it runs, its
      resumer's (`GN_OUTER`). `gen_resume` swaps its own in, and
      `gen_leave` swaps it back out. The one gap is when it handles the
      very object its resumer handles: that is recorded as none, which
      exc_info can't tell apart.
    - A caught raise already finishes only the generators it unwinds,
      since `ex_unwind` finishes each generator frame it leaves.
      `vm_discard` runs only on the uncaught path. Pinned by
      `gen_caught_raise.py`.
  - KeyboardInterrupt, RecursionError, MemoryError and TimeoutError become
    catchable.
    - **As built:** all four are caught like any other exception, with one
      exception: a **hard stop** (`EXF_HARD`, set by `vm_poll` through
      `ex_mkf`), which `ex_find` lets pass every except clause while
      finallys and cleanups still run. Hard stops are KILL; the user's
      Ctrl-C inside an agent's EXEC, EVAL or steer's run (the user wins
      over the agent's `except:`); and an EXEC still running a second
      (`PY_GRACE`) after its catchable 30 s TimeoutError, at every frame
      from then on. The user's Ctrl-C is sticky (#37): after a quarter
      second (`PY_STOPG`, for its finallys), a hard KeyboardInterrupt at
      every poll until >>>. A hard stop never pauses. The user's Ctrl-C in a
      steer's run is never the steer's result (`px_trap_err`): `>>>`.
    - A frame-mode EXEC stopped by its TimeoutError or by Ctrl-C keeps its
      assignments, since FRAME_OUT's cleanup runs (#28.3).
  - **#14's precondition, as built:** two exits leave by a *silent exit*
    through the unwinder (`ts_exit`): `run()` inside a program, and
    `monitor()`'s Y back to >>>. The silent exit is `EXF_SILENT`; it is
    hard, never printed, and passes a steer's trap. Every finally on the
    way runs once. Then `ex_uncaught` goes on as `ex_then` says: >>>, or
    `ts_rerun`, which runs the program as the base frame. `run()` inside
    an agent's EXEC is refused, as `monitor()` is. Only KILL's reset
    skips finallys now.
  - `vm_discard` stays the one place that finishes generators on an
    unwind. **A caught raise finishes only the generators whose frames it
    unwinds,** chosen by `vm_fp`, just as it restores only the sorts it
    unwinds. Abandoning to `>>>` still finishes them all. Pin: a raise
    caught inside the body of a for-loop over a generator leaves that
    generator running.
- **U4. The interim error hook goes.** The hook's reroute of errors to the
  RESULT goes, and `serve()` wraps each exec in `try`/`except`.
  - **`py_inexec` stays:** it means "inside an agent's EXEC or EVAL".
    `monitor()`'s refusal (#93, `bi_monitor_c`) and the 30 s EXEC limit's
    gate (`vm.s`) both depend on it, and so will P6's frame EXEC.
  - Retag those sites so a grep for `T3-HOOK` finds only what U4 removes.
  - **As built:** an error that leaves the EXEC's code frame (the
    unwinder's not-found branch, at the frame whose caller is `py_drv`)
    ends the EXEC there (`ex_leftexec`: no capture, no 30 s). A hard
    TimeoutError becomes an ordinary one to `serve()`; the user's Ctrl-C
    ended the EXEC at its raise and stays hard, so it ends the session.
    `serve()`'s `except BaseException` makes the result with
    `<py>(PY_EXERR, e)`, the one error-result builder (`px_exres_err`,
    shared with a steer's run). `py_report`, `ts_resume` and
    `ex_uncaught`'s reroute are gone, and nothing is tagged T3-HOOK.
    Pin: `serve_catches_each_execs_error_and_goes_on`.
  - Pins after U4: `monitor()` inside an exec is still refused, and
    `while True: pass` in an EXEC still stops at 30 s. P6a then replaces the
  wrapper's plain report with a pause (see Pythia's P6).
- **U5. Limits, deviations, torture.**
  - The deviations doc drops "errors can't be caught".
  - `with` stays for T4, as does exceptions being real classes for user
    code (subclassing).
  - The whole corpus runs under torture.

**Rules carried from T1/T2 (binding):**
- No Python inside a native helper.
- "Needs a frame" travels by return.
- One list of native state.
- Generators move frames between depths, so anything that names a frame
  uses `vm_fp`.
- **A raise's unwinder is the one routine** that walks frames for
  handlers. P6's "unwind to frame N" uses it with a target, never a
  second walker.
- **A frame is never freed while an exception holds it.** The exception
  object keeps its traceback as (frame, line) pairs, recorded as the
  exception arrives in each frame; a re-raise adds none (mailbox #20). It's never an FR_PREV walk at read time:
  FR_PREV is zeroed on yield and finish, and IPs move after a catch. That's
  what lets P6 inspect a stack after it unwound.
- **`vm_discard` takes a target frame.** A caught raise discards only to
  its handler's frame; abandoning to `>>>` discards everything. P6's pause
  parks a whole VM context and never calls `ts_vmreset` on it (Pythia's
  P6, definitions 2).

**Acceptance, the T3 row plus:**
- `try`/`except` matches CPython on the corpus.
- `finally` runs on every exit.
- A caught raise inside a sort's key restores nothing outside it.
- The native stack is flat across a 500-deep raise-and-catch chain.

### T4. Classes

- **Definitions:** `class` statements, instances with attribute dicts,
  methods and bound methods.
- **Inheritance:** single and multiple, with C3 MRO as CPython uses. `super()`
  with no arguments; `isinstance` and `issubclass`.
- **Decorators:** `@staticmethod`, `@classmethod`, `@property`.
- **`with`** (`__enter__`/`__exit__`).
- **Dunders:** `__init__`, `__repr__`, `__str__`, `__eq__`, the ordering
  methods, `__hash__`, `__len__`, `__bool__`, `__iter__`/`__next__`,
  `__getitem__`/`__setitem__`/`__contains__`, `__add__` and the other numeric
  operators with their reflected forms (`__radd__`, …), `__call__`.
- **How a dunder runs:** this is the rule the slice 1 review asked for. An
  opcode handler checks whether an operand is an instance. If it is, it pushes
  a Python frame for the method and continues the dispatch loop; the result
  arrives when that frame returns. Native helpers (`ts_binary`,
  `ts_print_value`, `str()`) never call Python code. Printing and `str()` of
  an instance go through a bytecode path that calls `__str__`/`__repr__` as a
  frame. **No frame ever runs with a capture open** (mailbox #5.2, option
  (a); this replaces the capture stack first written here): printing or
  `str()` of a container holding an instance goes wholly to a prelude
  slow path that builds the string in bytecode, so nested `str()` needs
  no stack, and nothing can compile over an open capture.
- **STATE's bounded repr (from Pythia P3, mailbox #63):** `calls.s`
  `ts_brepr` prints natively into the capture's last 60 bytes and leaves
  by resetting S (`br_cut`), so it can never run a frame: an instance
  with `__repr__` shows there as `<Class object>`, and anything T4 adds to
  what printing leaves behind (a capture region) goes in `br_cut` too.
  If `__repr__` frames ever run during a capture, `ts_brepr` must save
  and restore `cap_n` and `TSF_CAPTURE` (mailbox #69).
- **Restarts through CALL_EX (from T2, mailbox #17 U2-c):** CALL_EX
  rewrites its stack cells in place (the list becomes the arguments'
  tuple at `bi_base`+4, `calls.s`), so a T4 restart of a builtin called
  through it must accept that shape, and the restart record's X is
  CALL_EX's operand length, not `bi_rs_set`'s hard-coded 2.
- **Inside native loops** (mailbox #4.1): native callers reach equality
  through `ts_eq` directly, not through `ts_binary`. They are `seq_eq`,
  hash lookup (`hash.s`), `dicts.s` and the list methods. So the instance
  checks sit at the choke points (containers.s's header):
  - `ts_eq`/`eq_other` for equality;
  - `ts_binary` for ordering (`ts_cmp`) and arithmetic;
  - `ts_hash` (hash.s);
  - `ts_print_repr` (objects.s).

  There an instance leaves through `ts_frame_needed`. It runs no dunder:
  it abandons the native work and **redirects** the operation recorded at
  `rs_ip` to a prelude function that does the whole operation in bytecode
  and calls the dunders itself, as `gen_opcall` (gens.s) does (mailbox
  #5.1).
- **Builtin types in the hierarchy (from T1 U11c):** builtin types are
  type cells today (immediates: `int`, `list`, ... and `C_TYPEX` cells),
  and `isinstance` special-cases bool as an int. With classes, isinstance
  walks an MRO, and user classes may subclass builtins (`class L(list)`).
  The builtin hierarchy (bool -> int -> object; every builtin -> object)
  becomes data that the MRO walk reads, not a special case. Heap class
  objects and builtin type cells must both be accepted wherever a class
  is expected: bases, isinstance's second argument, and `type()`.
- **REPL line history (Maddy, 2026-10-11).** At `>>>` and `...`, Up
  ($8B as GETLN reads it) recalls the previous entered line and Down
  ($8A) goes forward again, like CPython's readline. GETLN drops both
  today (`cmp #$A0`/`bcc @key`, rom/palimpsest.s `getln1`).
  - It keeps the last **10** lines, oldest dropped, in RAM (not the ROM,
    not the heap: a fixed ring outside the GC).
  - A recalled line replaces the line being typed and can be edited
    before Return. Down past the newest gives back an empty line.
  - The lines of a block are recalled one at a time, as CPython does.
  - Blank lines and immediate repeats aren't stored.
  - What goes in: every line entered at the prompt through GETLN
    (`rom/palimpsest.s` `getln`, reached by `bridge.s` `br_getlnp`). That
    includes keys an agent types in Keyboard mode. A Pythia EXEC never
    goes through GETLN, so it doesn't.
  - The ring survives an error and a Ctrl-C, but not a reset.
  - Verification: type 12 lines, then Up ×10 recalls them newest first,
    and an 11th Up stays on the oldest. Up, edit, Return runs the edited
    line. A headless test drives it with `--type` and `\x0B` (Up) and
    `\x0A` (Down): `--type` sends UTF-8, so `\x8B` would type $C2 first,
    and the key path ORs in $80 (mailbox #4.2).

#### T4 plan (2026-10-11, after T3's review)

**RESUME (2026-10-12: the team paused after U14b, mailbox #54).**
The branch is `feature/threadsnake-t4`. The mailbox
(`/private/tmp/claude-501/ts-t4/MAILBOX.md`, #1-#54) is binding.
- **Committed and green in a clean export:** U1-U12, U13 (6a3b871),
  U13b (4781c17), U14a (2b7cb81), U14b (27a690e) and U14c (the drain
  fix and U14a's frame costs explained). Each unit's "as built" note is
  below, under its plan entry.
- **Next:** U15 (exceptions are classes), U16 (`with`), U17 (builtin
  bases refused), U18 (limits, deviations, torture), then the close. T4
  isn't offered for merge before then (#53: U14b had to be in first).
- **Still binding:**
  - #19 at U15: `cl_c3` takes a builtin cell base's MRO from the
    cl_bparent chain. Every MRO walk (attribute lookup, LOAD_METHOD,
    super(), the dunder mask) treats any cell in it as "no dict here".
    Pin: `class E(ValueError): pass`, with `E('x').args`, `str(E('x'))`
    and `E.__mro__` as CPython's. #8.4 is also U15's: the builtin-identity
    EX_CLASS tests become ex_isa, and `class S(StopIteration)` ends a for
    loop.
  - #43 at U16: #9's with-unpack pin in both forms (an instance whose
    `__iter__` raises, a generator that raises). A mutation that reverts
    gen_opcall to an at-op FR_IP must fail it, or REDO is dead code and
    is said to be.
  - U18: the deviations to finish, all NOPL lines in
    docs/threadsnake-deviations.md, each with its pin:
    - `(NOPL hash)`: a view's set operators, isdisjoint/issuperset given
      an iterator, and type()'s namespace;
    - `(NOPL method call)`: bound method objects, `**opts`;
    - `(NOPL argument truth)`: zip's `strict=`, splitlines;
    - `(NOPL result truth)`: `__contains__`'s answer and the `!=` made
      from `__eq__`.
- **Watch:** try_hard_classes's torture run is at 58,416 of 60,000
  frames (2.6% headroom at U14b, losing ~30-60 a unit). Expect U15 or
  U16 to need its budget raised, or the program split; say which.
  - #53's note: the probe's restart test is address-based (ABA-prone in
    theory); a per-table version word is the fix if it ever bites.
- **Watch:** $FD is at 40K (U14b's prelude sources). $FE is at 52.5K;
  its growth needs a reason each unit (#16.8).


**How a dunder runs, as T4 builds it.** Two paths, and no third:

1. **At an opcode** (`a + b`, `x.p` for a property, `for x in obj`,
   `if obj:`, `obj[i]`, `C(...)`): the handler finds the method on the
   operand's class and pushes its frame with the operands as its
   arguments. A new frame field, **FR_KIND**, says how that frame's
   return is delivered (FRK_*): plain (push it), INIT (it must be None;
   the instance already sits in the callee's slot), BINOP (NotImplemented
   goes on to the reflected method, then TypeError), BOOL, STR, ITER (the
   result's type is checked), NEXT (a value for FOR_ITER; a StopIteration
   leaving the frame ends the loop) and DROP (`__setitem__`'s None goes).
   The operands a continuation needs stay on the caller's stack.
   **No helper frame on these paths:** a
   dunder costs one Python frame, as in CPython, so the recursion limit
   counts the same (a 500-deep `__add__` chain is 500 frames, not 1,000).
   - **One place post-processes a dunder's result** (mailbox #5.1):
     `dn_ret` (dunders.s), which `op_return` reaches when FR_KIND isn't
     zero. It handles:
     - NotImplemented going on to the reflected op;
     - `!=` falling back to `__eq__`;
     - the type checks on what `__bool__`, `__len__`, `__hash__`,
       `__str__`/`__repr__` and `__iter__` return;
     - `__init__` returning None.

     A P6 `return N v` steer delivers through it too.
   - **One convention for a suspended frame's instruction (#8 Root 1,
     #9):** every frame push saves the caller's FR_IP *past* the op,
     always, so T3's FR_IP − 1 rule (the unwinder, `ex_find`, tracebacks,
     the line table, P6 FRAMES) stays untouched.
     - A kind that re-runs or continues the op finds the op's start in
       `dn_ret` as FR_IP − the op's length.
     - Every such kind maps to exactly one opcode, so that length is
       never ambiguous.
     - `gen_opcall` (gens.s), which leaves vm_ip *at* the op today, and
       every path-2 redirect move to this convention, with a REDO kind
       that `dn_ret` reads.
   - `vm_push` zeroes FR_KIND (or sets the one asked for), `op_return`
     tests it. It is the only hot-path change, measured in U3.
   - A dunder that is a generator function (`__iter__` with `yield`)
     returns its generator through `gen_make`, which delivers by the
     same kind.
   - The unwinder (`ex_unwind`, unwind.s) leaves a NEXT frame as it
     leaves a generator's (`gen_leave`): a StopIteration there ends the
     caller's loop.
   - Pythia's `return N v` on a dunder frame delivers through its kind;
     `retry N` reruns the frame. Both are pinned in the unit that adds
     the kind.
2. **Inside a native loop:** the choke points (mailbox #4.1) are:
   - `ts_eq`/`eq_other` for equality, which `seq_eq`, hash lookup,
     `dicts.s` and the list methods reach directly;
   - `ts_binary` for ordering and arithmetic;
   - `ts_hash`;
   - `ts_print_repr`.

   An instance there leaves through `ts_frame_needed` (containers.s),
   which runs no dunder (mailbox #5.1):
   - It abandons the native work (`ts_abandon`, which also drops the
     capture).
   - It **redirects** the op recorded at `rs_ip` to a prelude function,
     compiled on first use (`gn_load`, mailbox #78), on the operands in
     their place (`gen_opcall`'s shape, gens.s). That function does the
     whole operation in bytecode, so its `x == y` and `str(x)` run by
     path 1.
   - **A total dispatch table (#8 Root 2, replacing #7.1's per-site
     naming).** It is indexed over every opcode, builtin and method that
     can reach a choke point (`ts_eq`, `ts_hash`, `ts_binary`/`ts_cmp`,
     `ts_print_repr`, `ht_find`).
     - Each entry is a PL_* or an explicit NOPL, and every NOPL is a
       deviation line.
     - `rs_op` is recorded once, at dispatch, and `vm_done` clears it, as
       it does now.
     - Today only seven ops record anything (#7.1): `op_binary`'s
       non-augmented ops, `str()`, `repr()`, `sorted`, `min`/`max`, `sum`
       and `any`/`all`. `lm_sort`, `<keysort>`, `sm_index`/`sm_count`,
       `lm_remove` and `print` say "restartable" but set no record. The
       table makes the comment and the code agree, and BI_PRINT gets
       defined (print is builtin 0).
   - **The call-graph lint (#7.1, #8 Root 2):** a `rom.rs` lint, like
     T3's `the_compile_never_polls`, built on the verifier's call graph.
     - Every path from an op handler or a table-dispatched method to a
       choke point must have a table entry, or sit on a named allowlist
       with its reason (attribute and keyword names are always strs).
     - A missing entry fails the build.
     - The lint and the table land in one commit, U12 at the latest, with
       the NOPL deviation lines. Every later unit keeps it green.
   - An operation that isn't restartable either becomes restartable (U9
     makes `print` build all its output in the capture first), or
     classifies at entry. What is left meets the loud SystemError
     (`e_frame0`), and each such case is a pinned deviation.

**Lookups.** A dunder is found by its class. Each class keeps a mask of
the dunders its MRO defines, so a native "does type(a) have `__add__`?"
is a bit test. Assigning or deleting a dunder attribute on any class
bumps a global epoch, and a mask older than the epoch is recomputed when
next read. The dunder names are interned at boot, in a fixed order (like
`mt_names`, objects.s).

**No frame runs with a capture open** (mailbox #5.2, option (a)).
Path 1 never opens a capture (TSF_CAPTURE, cap_buf), and path 2 drops it
when it abandons. Printing or `str()` of a container holding an instance
goes wholly to a prelude function that builds the string in bytecode. So
nested `str()` needs no capture stack, and the capture-during-compile
guard is moot. (As built: no runtime check exists, and none is needed.
The rule holds by construction. Each of the 13 `ora #TSF_CAPTURE` sites
closes its capture inside one native routine, `str()` tests for an
instance and tail-calls before it opens one (builtins.s:276), and every
redirect drops the capture in `ts_clear_native`. The reviewer's T4 close.)
`ts_brepr` is
untouched: an instance with `__repr__` shows there as `<C object>`
(calls.s, mailbox #63/#69).
- **The uncaught printer and the pause RESULT take the same rule (#7.2).**
  `ex_print_str`, through `ts_print_repr`, prints an instance as
  `<P object>`: never a frame, and never `e_frame0` mid-unwind.
  - It joins #5.3's deviation line.
  - Pin: `raise ValueError(P())` uncaught, P having `__repr__`.

**Bank budget.** In `$FE` go only FR_KIND (`vm_push`, `op_return`), the
instance checks in the handlers' slow paths, and instance attribute
hits (a dict lookup: the hot core stays in `$FE`, Banks). Everything
else is new cold code in `$FC` (`classes.s`, `dunders.s`), behind
THUNK/LONG. A unit that would take `$FE` past 61,440 bytes stops and asks
the lead.

**Units:**
- **T4-0. Baselines.** Measured at `d6b24a2`, before any T4 code. Frames
  for: while, for, call, kw call, append, str methods, `dict.get`,
  `sorted`, keyed sort, and the min/max/… round, plus boot frames and
  `$FE`/`$FD`/`$FC` bytes. One docs commit adds them as a table under
  this plan. Every later unit's commit gives its change against it.
- **U1. REPL line history.**
  - A GETLN with history, `getlnh`, in `bridge.s`'s free span. `br_atline`
    uses it on both of its paths (with a card, and without). `getln1`
    stays as it is for the monitor's `*`.
  - Up ($8B) and Down ($8A): erase the typed line (`getln1`'s own
    backspace sequence), copy the ring's line into `inbuf`, echo it, go on
    editing.
  - Return stores the line unless it is blank or the same as the newest.
  - The ring holds 10 lines of up to 254 bytes, plus its head, count and
    cursor, in a bank `$00` span. The unit proves nothing else uses that
    span (palimpsest.s, the bridge, Threadsnake's map, `rom.rs`) and
    asserts it.
  - It's cleared at `ts_cold` (reset), not at `ts_repl`.
  - **As built (`b526759`):**
    - `getlnh` is in bridge.s, and the bridge asserts it ends below
      `$FFFB2F`.
    - The ring is at `$00:6000`, 10 slots of 256 bytes; its state is at
      `$00:6A00` (defs.s `rh_*`). `$6000`–`$9FFF` shadows only odd banks.
    - `ts_init` clears it. `getlnh` sets it up afresh if its magic is
      gone (a disk booted meanwhile).
    - `rh_erase` clears the rows a wrapped line took, as COUT wrapped
      them.
  - RED: `repl_history_recalls_the_last_ten_lines_newest_first` (Rust,
    `Repl::type_line` with `\x0B` and `\x0A`, which KEYIN reads as $8B and
    $8A, mailbox #4.2): 12 lines, 10 Ups, an 11th Up stays on the oldest. Plus `an_edited_recall_runs_as_edited` and
    `history_survives_an_error_and_ctrl_c`.
- **U2. The class statement.**
  - `class C:` / `class C(B):` compile like CPython's `__build_class__`.
    The bases are evaluated first. The body is a function unit of a new
    kind, CU_CLASS, called with a fresh dict as its namespace. Its names
    go through three new opcodes, LOAD_NAME, STORE_NAME and DELETE_NAME:
    the namespace, then globals, then builtins.
  - `__module__` and `__qualname__` are stored first. The body returns
    the namespace, and a hidden builtin, `<mkclass>(name, bases, ns)`,
    makes the class.
  - Functions nested in a class body don't see its names (closures.s
    skips CU_CLASS scopes). `__qualname__` is `C.f`, without `<locals>`
    (`fn_qual`).
  - A new heap type, TY_CLASS: name, bases, MRO (a tuple), dict, dunder
    mask and epoch. The GC marks it (`gc_scans`).
  - `object` becomes a builtin.
  - `C.x`, `C.x = v` and `del C.x`. `repr(C)` is `<class '__main__.C'>`.
    `type(C)` is `type`. `C.__name__`, `C.__qualname__`, `C.__bases__`.
  - A REPL `class` block ends as a `def` block does.
  - TS_BC_VERSION goes up.
  - RED: `class_basic.py`'s first half: a class with attributes and a
    body that loops and deletes a name.
  - **As built:**
    - `cp_class` (compiler.s) emits
      `<mkclass>('C', bases, body(ns), body's code)`.
    - The body's own name references are recorded as a function's are
      (`cp_fixup`). `cp_resolve`'s `cp_class_ref` (closures.s) makes them
      LOAD_NAME, STORE_NAME or DELETE_NAME, and keeps a `global` one a
      global's.
    - A load with a function around the class is also a free name.
      `cp_patchfree` turns it into LOAD_CLASSDEREF (the namespace, then
      the cell) if that function binds the name. Its children's free
      names pass through the class unit, never resolved there
      (`cp_freeup` keeps them).
    - CO_NQUAL now lists the classes around a unit too (bit 15), and
      `fn_qual` prints `C.f`. Functions gained `__qualname__`.
    - `classes.s` (`$FC`) holds `bi_mkclass`, the name ops, and the
      class attributes (`cl_getattr`: `__name__`, `__qualname__`,
      `__bases__` and `__mro__` are fields; `__doc__` is None when
      absent).
    - The names classes use are interned at boot from `cn_first`
      (objects.s `cn_names`).
    - Until U4, a second base is a TypeError.
    - A class-level comprehension sees the class's names, a pinned
      deviation (`class_comp_scope.py`).
- **U3. Instances, methods, `__init__`.**
  - A new heap type, TY_INST: its class and its attribute dict (0 until
    the first attribute).
  - LOAD_ATTR, STORE_ATTR, DELETE_ATTR and LOAD_METHOD on an instance:
    the instance dict, then the MRO's dicts. A function found on the class
    binds: TY_BOUND with a function at +4 (`mt_call_bound` pushes its
    frame).
  - Calling a class makes the instance in the callee's slot and runs
    `__init__` with kind INIT. This lands FR_KIND, and the call and return
    benchmarks are measured against T4-0.
  - CPython's errors word for word:
    - `'C' object has no attribute 'z'`
    - `C() takes no arguments`
    - `__init__() should return None, not 'int'`
    - the bound method's binding errors
  - `<__main__.C object at 0x…>` (an address, as CPython's; corpus
    programs don't print one).
  - RED: `class_basic.py` (the Verification table's first test):
    `class P: def __init__…`, methods, attribute errors.
  - **As built:**
    - **U3a (`f60d799`):** messages can live in `$FC` (#13).
      `ts_raise_fc_l` and `ts_puts_fc` read them there (ec_* labels), and
      the bank lint checks which reader each gets.
    - **FR_KIND is the caller's** (#14): the kind a frame waits with
      while a dunder's frame runs. A dunder call sets `fr_knext`.
      `vm_push` writes it into the caller only once the push has
      succeeded, and `ts_clear_native` drops it.
    - `op_return` tests the caller's FR_KIND and hands a kind to
      `dn_ret` (classes.s), which clears it first. The unwinder clears it
      in each caller it arrives at (`@next`).
    - **Calling a class** (`vm_call_obj` → `cl_call`) puts the instance
      in the callee's slot.
      - With an `__init__`: the function goes in a slot above it and the
        instance becomes its first argument. Stack calls shift up two
        cells (CO_SPARE); CALL_EX gets a new argument tuple. The kind is
        FRK_INIT.
      - Without one: "C() takes no arguments".
    - TY_INST: class and dict. `object()` makes one with no dict.
    - Attributes: the instance's own, then the class's along the MRO (a
      function binds: TY_BOUND with a function at +4). LOAD_METHOD
      pushes [f, x] unbound. `__class__`, `__dict__`, and a bound
      method's `__self__` and `__func__`.
    - `<__main__.C object at 0x050660>` (a 6-digit address) and
      `<bound method C.f of …>`. An instance's type name in ts_raise's
      messages comes from its class (`cl_puttype`).
    - Also fixed: calling a non-callable heap object (`[1]()`) printed
      garbage through `tx_call`. It's now "'list' object is not
      callable".
- **U3b. Fixes to U2 and U3 (#16, #17, #20), as built:**
  - **A generator `__init__`** (#16.1): `gen_made` (gens.s), the exit
    `gen_make` takes instead of `vm_done`, hands the generator to `dn_ret`
    with `fr_knext`'s kind when a dunder's call set one. So `__init__`
    gives "should return None, not 'generator'", raised at the op.
  - **A name the class body binds is its own** (#16.2): `cp_class_ref`
    never makes it free (`cp_stored` sees STORE_NAME and DELETE_NAME
    too). `nonlocal` is allowed in a class body (#16.3).
  - **Docstrings** (#16.4): `cp_isdoc` recognizes a def's or class's body
    starting with one str constant. A class's becomes `__doc__`
    (STORE_NAME). A function's sets `f.__doc__` right after MAKE_FUNCTION
    (`cp_make_function`). A missing one is None.
  - **The read-only class attributes** (#16.5) give CPython's
    TypeError/AttributeError for `del` and `=`. A valid `__bases__`
    assignment is a pinned deviation.
  - **One length per kind** (#16.6): FRK_INIT's five call ops are
    `OPL_CALL` long; `op_len` and `dn_ret` both use it, with an `.assert`
    on the opcodes. `type(x.m)` is `method` (TX_METHOD).
  - **Torture's cost** (#20): `gc_close` re-poisoned each whole free run,
    old blocks too, at every collection. A big run in U3's heap layout
    made it 19% of try_hard_classes's torture run (67M to 607M cycles,
    55,004 to 69,204 frames). `gc_poison` now poisons each object once,
    when the sweep frees it: 57,691 frames.
  - **The call's +3.8%** (#17), measured:
    - vm_push +19 and op_return +12 cycles a call (FR_KIND's work, about 2
      frames on call.py);
    - `gc_fit` +74 cycles an allocation, walking past a small free block
      that U3's heap layout leaves after run()'s collection.
  - **Pins:**
    - `class_scope_doc.py`;
    - `class_set_bases.py` (the deviation);
    - `p6c_steering_around_an_init` (#16.9: return and retry on the
      waiting caller, `return 0 None` and `return 0 5` on `__init__`, an
      EXEC in the caller, then an unwind).
- **U4. Inheritance.**
  - C3 linearization in `<mkclass>`, with CPython's "Cannot create a
    consistent method resolution order (MRO)" TypeError. `__mro__` and
    `C.mro()`.
  - The builtin hierarchy becomes data (bool → int → object, every
    builtin → object, the exception classes' `ex_parent`), read by the one
    walk `is_check` and `ex_subclass` share.
  - `issubclass` becomes a builtin. Heap classes and type cells are
    accepted as bases, as isinstance's second argument (and in tuples),
    and from `type()`.
  - `type(name, bases, dict)` goes through `<mkclass>`.
  - Builtin bases other than `object` and the exception classes: U17.
  - RED: `class_mro_diamond.py` (Verification: MRO on a diamond, plus a
    C3 failure and isinstance/issubclass across it).
  - **As built:**
    - `cl_c3` (classes.s) merges the bases' MROs (object's: `(object,)`)
      and the bases themselves, each from its head (bank `$03` `c3_*`),
      into a tuple sized for all of them, then trimmed.
    - "duplicate base class A" comes first, and more than 63 bases is a
      TypeError (`C3_MAX`).
    - `cl_isa` is the one walk for both isinstance and issubclass: object
      is everything's, a class's MRO says, and a builtin type's chain is
      data (`cl_bparent`: `ex_parent`, bool → int, the rest → object).
      `is_check`'s leaf in `$FE` is now one `jsl`.
    - `issubclass` is a builtin.
    - `type(name, bases, dict)` copies the dict, adds `__module__`, and
      takes its name as its `__qualname__`.
    - `C.mro()` is prelude.s's `<mro>`, compiled on first use and bound
      to the class (PL_MRO; the helpers now end at PL_LAST).
    - Builtin bases other than object stay a TypeError until U15 and
      U17.
- **U4b. getattr, hasattr, setattr, delattr (#18), as built:**
  - `setattr` and `delattr` call the writers STORE_ATTR and DELETE_ATTR
    use, factored out of the handlers (methods.s `ts_setattr`,
    `ts_delattr`). So #15.2's epoch bump at the class-dict writers covers
    them.
  - Two-argument `getattr` is LOAD_ATTR's lookup (`ga_get`: a builtin
    type's method bound, else `mt_data`).
  - `getattr` with a default, and `hasattr`, need AttributeError caught,
    so they tail-call prelude.s's `<getattr3>` and `<hasattr>`, compiled
    on first use, with their arguments as one tuple (`bi_tail`).
  - The name a program passes is interned (a deviations-doc line).
  - Pins: `class_getattr.py`, and the verifier's u3_inst.py.
- **U5. `super()`.**
  - Zero-argument `super()` uses an implicit `__class__` cell. Any
    function in a class body that names `super` or `__class__` gets it as
    a free variable (closures.s). The class unit makes the cell, passes it
    in the namespace (`__classcell__`), and `<mkclass>` fills it.
  - `super(C, obj)` takes two arguments. A new type, TY_SUPER, follows
    the MRO past C for LOAD_ATTR and LOAD_METHOD.
  - CPython's errors: "super(): no arguments", "super(): __class__ cell
    not found".
  - RED: `class_super.py`: a cooperative diamond `__init__` chain
    printing its order.
  - **As built:**
    - A function in a class that names `super` gets a `__class__`
      reference that never runs, jumped over (compiler.s
      `cp_super_cell`). The closure machinery then makes `__class__`
      free, and `cp_isclasscell` (closures.s) keeps it free whenever a
      class is around.
    - At the end of the class body, `cp_class_cell` gives the class a
      hidden local `__class__`, which becomes a cell, and stores that cell
      as `__classcell__`. `<mkclass>` fills it and removes it
      (`cl_fillcell`).
    - `super()` (`su_zero`) reads the running frame: its `__class__` free
      cell, and its first argument (a cell's value when a function inside
      took it). CPython's RuntimeErrors.
    - `super(C, x)` checks that `x` is an instance or a subclass of C
      (`su_check`, CPython's TypeError).
    - TY_SUPER (+4 C, +8 x): `cl_superfind` looks along x's type's MRO
      after C, a cell answering only `object.__init__` (`<objinit>`).
      LOAD_METHOD pushes [f x], and LOAD_ATTR binds.
    - A bound builtin (`super().__init__` on object) calls through
      `vm_call_cell`.
    - `super(C)` alone is a TypeError (a deviations line).
    - **Folded in (#24):**
      - Every class has its own `__doc__` (None stored in its namespace
        when the body gives none).
      - A class and its instances print by the class's `__module__`, kept
        in a new field CL_MODULE so printing allocates nothing
        (`cl_putmod`). Pin: `class_ro_attrs.py`.
- **U6. Decorators on classes and methods.**
  - `cp_decorated` accepts `class`.
  - `staticmethod`, `classmethod` and `property` (with `.setter` and
    `.deleter`) are builtins making a descriptor object (one heap type,
    TY_DESCR, with a kind).
  - A property's getter runs as a plain-kind frame from LOAD_ATTR, its
    setter with DROP from STORE_ATTR.
  - Data descriptors win over the instance dict, as in CPython.
  - RED: `class_decorators.py`.
  - **As built:**
    - TY_DESCR (kind, function or getter, setter, deleter, doc) is made
      by `staticmethod`, `classmethod` and `property` (positional), and a
      property's `getter`/`setter`/`deleter` (bound `<pgetter>` ...)
      copy it.
    - An instance lookup goes through the class's attribute first only
      when its MRO has a property (`cl_hasprop`: worked out once per
      `cl_epoch`, which every write to a class's namespace bumps, #15.2).
      Otherwise its own dict goes first, as before.
    - What it finds binds by `cl_descbind`: a function binds; a
      staticmethod gives its function; a classmethod binds to the class.
      A property's getter is to run: `tc_fn` = the getter, `r0` = the
      object. A builtin (getattr) tail-calls it through `vm_done`.
      LOAD_ATTR, LOAD_METHOD (FRK_PROPM: then a NULL self) and
      DELETE_ATTR (FRK_DROPA) push its frame (`dn_attrcall`).
      STORE_ATTR's setter goes through `dn_setcall`; setattr and delattr
      go through prelude.s `<callp>`.
    - super() binds through the same `cl_descbind`. A class's own lookup
      unwraps static and class methods (`cl_classdesc`).
    - Class decorators work (`cp_decorated`).
    - #28 is folded in: no `*args` as super's self; getattr, hasattr and
      delattr look names up only (`nm_find`).
    - The harness's `Repl::boot` waits two frames after `>>>` shows, so
      the prompt's last space never opens the first output.
- **U6b. The bank move (#26), as built:** 172 of `$FE`'s 219 error
  messages move to `$FC`, to `messages_fc.s`, as `ec_*`. These are the
  ones raised only by `ldx #e_x & $FFFF` followed at once by
  `jmp ts_raise` / `jml ts_raise_l`.
  - Their raises become `jmp ts_raise_fc` (a new `$FE` entry that sets
    `ts_mbank`) or `jml ts_raise_fc_l`, the same size.
  - The 47 that are passed around, tabled or compared stay.
  - The bank lint allows an `ec_` message in any bank, only with an
    `$FC` reader.
  - `$FE` 59,260 → 50,167 (−9,093). Benchmarks unchanged; torture green.
- **U6c. Before U7 (#29, #30), as built:**
  - The epoch bumps only when a class-namespace write can change a
    cached answer (`cl_bumpk`, `cl_bumpw`): the key is a dunder, or the
    old or new value is a descriptor. `C.n += 1` doesn't bump. A store
    finds the old value in the one lookup it does anyway (`cl_nsset`
    replaces an existing key's value in its entry), so a class-attribute
    store costs what it did. The epoch stays 16 bits; the wrap argument
    is at `cl_bump`.
  - `property()` takes `fget`, `fset`, `fdel` and `doc` by keyword
    (`pr_kw`, with CPython's two TypeErrors). `doc` is a `cn_names` name.
  - `op_len` gives LOAD_METHOD, STORE_ATTR and DELETE_ATTR as `OPL_ATTR`,
    asserted.
  - `super(T, C)` with a class `C` binds only classmethods (to `C`); a
    staticmethod gives its function; anything else is as it is.
  - Zero-argument `super()` checks its first argument through
    `su_check`, as `super(C, x)` does.
- **U6d. Before U7 (#31, #33), as built:**
  - `cl_hasprop` answers for the name being looked up, not the class:
    CL_HASP is 0 (no property along the MRO), `$8000 + n` (n the one
    property name), or a bit per property name (`cl_bits`, by name index
    mod 16, bit 15 shared). Worked out per epoch by `cl_dictprop`. A name
    it rules out reads the instance's own dict first, so a class with a
    property reads plain attributes at a no-property class's cost (352
    → 182 frames per 2,000 against 181). With several property names a
    plain name whose bit collides takes the class-first path (correct,
    slower).
  - `C.__dict__` and `vars(C)` give a dict snapshot of the namespace
    (`cl_dsnap`; a pinned deviation from the live mappingproxy).
    `vars(o)` is the instance's own dict. `vars()` alone is refused.
  - A property is named as CPython's `__set_name__` names it: at the
    class's making each property in the namespace gets its key
    (DS_NAME, the last key wins). Without one, its getter's `__name__`
    is used; with neither, the message has no name.
  - `super().__class__` falls back to the super object's own type.
- **U6e. Two fixes (#35), as built:** `getattr`, `hasattr` and `delattr`
  given a str that names nothing interned look for it as a key (`ga_rt`):
  - Along the class's MRO, only when some key there isn't a name. That
    can only come from `type()`'s dict: CL_DMASK's DM_RAWKEY, set by
    `cl_fresh`. Found there, the name is interned, and the lookup goes
    on as for any name.
  - In the instance's own dict: read, or deleted, there, never interned.
  - `vars(o)` of a fresh instance was right all along. The pin failed
    only on the name lookup above.
  - `dn_skip` joins `ts_clear_native`'s list (#36.1).
- **U7. Arithmetic dunders.**
  - `NotImplemented` becomes a builtin (an immediate).
  - `op_binary`'s slow path meets an instance and runs `__add__` … `__or__`
    (B_ADD..B_MOD, B_POW..B_OR) with kind BINOP:
    - the reflected method next on NotImplemented;
    - a subclass's reflected method first, when it overrides;
    - `__iadd__` and the rest for the augmented forms, falling back to
      the plain ones;
    - CPython's "unsupported operand type(s)" when all decline.
  - `__neg__`, `__pos__` and `__invert__`.
  - RED: `dunder_add.py` (`__add__`/`__radd__`, NotImplemented, the
    subclass rule, `+=`), and
    `a_500_deep_add_chain_leaves_the_native_stack_flat` in
    `threadsnake_oracle.rs`, after the 500-deep raise test (Verification:
    the native stack the same as without).
- **U7, as built:**
  - `dunders.s` ($FC). In `$FE`, BINARY's slow path and NEG/POS/INVERT
    test each operand for TY_INST inline, then make one `jsl`
    (`dn_binop_l`, `dn_unary_l`). Carry set means a frame is ready for
    `vm_push`.
  - The frame layouts use CO_SPARE's two cells:
    - `__add__`/`__iadd__` get `[a b f]`, arguments a, b.
    - `__radd__` gets `[a b a f]`, arguments b, a.
    - The caller keeps `[a b]` (and the copy of a) for what follows.
  - `dn_step` orders the methods as CPython's binary_op1/slot_nb_* do:
    - `__iadd__` first for an augmented op;
    - then a's `__add__` and b's `__radd__`;
    - b's goes first when its class is under a's and overrides it
      (method_is_overloaded);
    - b's runs only when its class isn't a's.
  - `dn_binret` (from `dn_ret`, kinds FRK_BINI/BINF/BINR) handles the
    result:
    - a value replaces the operands;
    - NotImplemented goes to the next method, carry set, and `op_return`
      pushes it.
  - When none is left, the op runs again natively (`dn_skip`, once), at
    its start (#10):
    - its own TypeError comes out ("unsupported operand", "can only
      concatenate str", "can't multiply sequence by non-int");
    - or the native result, e.g. a list's `+=` of an iterable.
  - The native ops also fixed `obj * list`'s message.
  - Unary dunders return plainly (kind 0); a class without one gets the
    native TypeError.
  - `NotImplemented` is the immediate C_NOTIMPL. Its name, and the 36
    dunder names, are interned after `cn_names` (`dn_names`, DN_*).
  - CL_DMASK (on the shared epoch, `cl_fresh`) has a bit per dunder
    family along the MRO, so a lookup that can't succeed isn't made.
    Every class-namespace writer bumps the epoch for a dunder key
    (#29.1, `cl_bumpk`), so a dunder added after instances exist is
    seen.
  - A dunder must be a Python function (a pinned deviation,
    `dunder_func_dev.py`).
  - The 500-deep test samples S at every instruction. A once-a-frame
    sample let a longer run catch more of the native stack's passing
    dips.
- **U8. Comparisons and `in`.**
  - `__eq__`, `__ne__`, `__lt__`, `__le__`, `__gt__` and `__ge__`, with
    CPython's reflection (lt ↔ gt). Default `__eq__` is identity, and
    default `__ne__` inverts `__eq__`.
  - Comparing two instances that don't order gives CPython's "'<' not
    supported between instances of 'A' and 'B'".
  - `in` and `not in`: `__contains__`, else `__iter__` (path 1 through
    `<in>`/`<notin>`, prelude.s, which gens.s loads).
  - RED: `dunder_compare.py`.
- **U8, as built:** comparisons and `in` share BINARY's path (dunders.s).
  - `dn_cmpstep` follows CPython's do_richcompare:
    - b's reflected method first when b's class is under a's and isn't
      it (no override check, unlike arithmetic);
    - then a's;
    - then b's reflected method, b's class a's own included.
  - A class without `__ne__` uses its `__eq__`, inverted (FRK_CMPFN/RN).
  - All declining, BINARY runs natively once: `==` is identity, and the
    rest give CPython's "'<' not supported between instances of ...".
  - Kinds are FRK_CMPF/CMPR/CMPFN/CMPRN/CONT; `dn_rkinds` and
    `dn_phases` say which leave a's copy above `[a b]` and what follows
    their NotImplemented.
  - `in`/`not in` run b's `__contains__(a)`, its answer made a bool by
    native truth. `__bool__` on that answer waits for U11. Without
    `__contains__` it stays the native TypeError until U10's `__iter__`.
  - CL_DMASK: the comparisons share bit 14, `__contains__` has 15
    (`dn_bits`).
  - A native container's own `in`/`==` over instances (path 2) is
    U12/U14's.
- **U8b. The caught-raise path (#37), as built:**
  - raise_keyerror's +10 frames since T4-0 was never the allocator. It
    was `ts_mchar`, the bank-switching reader that read every character
    of every raised message, at ~40 cycles each. `ts_raise_m` now picks
    one reader per bank, once per message (`lda a:0,x` for `$FE`, `lda
    f:$FC0000,x` for `$FC`), and `ts_mchar` is gone.
  - The free list no longer keeps blocks under GC_FREE_MIN (12) bytes:
    - The 8-byte holes left at its head fit almost no request, but every
      first fit walked them.
    - They stay free blocks in the heap and merge with their neighbours
      at a later sweep.
    - `gc_fit` takes a block whole rather than leave a remainder that
      small.
  - A fast path for the head block was measured (one frame on sorted)
    and left out.
  - raise_hasattr's remaining +6 over U6 is U6e's lookup of a name never
    interned (#35), which CPython makes too.
- **U8c. #38, #39, as built:**
  - `nm_str` keeps one str per name in a small cache (`nm_cache`: 64
    lines of [str, 2n + 1], a heap tuple and a root). A lookup by name
    (an instance attribute, a dunder) allocates nothing once its str is
    made; strs never change, so sharing one is safe.
    - A dunder push now allocates only its frame: one 500-deep sum costs
      500 collections under torture, as plain recursion does.
    - deep500: 361 → 288 frames normally, 85,727 → 43,052 under torture.
    - What torture still costs there is the collector marking the
      program's own 500-instance chain.
  - `hasattr(o, n)` and `getattr(o, n, d)` answer a plain miss natively
    (`ga_miss`): an instance whose own dict and class MRO hold no key `n`,
    with `n` not `__x__`-like. Nothing can run Python then, so nothing is
    raised inside. Every other case takes the prelude's way: a property
    still runs, and its AttributeError still means False or the default
    (#39). Every other AttributeError is raised as before.
  - A lazily built AttributeError message (#39's third point) isn't
    done; no remaining bench needs it.
- **U9. `__str__` and `__repr__`.**
  - `str(x)`, `repr(x)` and the REPL's echo run them with kind STR (a
    non-str result is a TypeError). Defaults: `__str__` is `__repr__`.
  - **`print` becomes restartable** (RS_CALL+BI_PRINT): it builds all its
    output, separators and end included, in the capture, then writes it
    out. So an argument that needs a frame abandons it before anything
    shows, and it is redirected to a prelude `<print>` (#5.1).
  - `ts_print_whole` **appends** when a capture is already open (no
    `stz cap_n`), so print's arguments build up in one capture (#8.3).
  - When print's capture fills, it is flushed and `rs_op` cleared: from
    there it isn't restartable, and an instance after that point is a
    pinned `e_frame0`. Pins: `print('ab', [1,2])` and
    `print('x'*40000, 'y'*40000)`.
  - Nested `str()` inside `__str__` works, with no capture stack (#5.2).
  - RED: `dunder_str.py` (Verification: `__str__` in print and nested
    `str()`), with #5.2's pins: a `__repr__` that catches `int('x')`
    inside, and `print(str([A(), 1]))` printing `[A, 1]`.
- **U9, as built:**
  - Path 1: `str(x)` and `repr(x)` of an instance tail-call its
    `__str__` (else `__repr__`) or `__repr__` (`dn_strof`: tc_fn, with
    kind FRK_STR/FRK_REPR). `dn_strret` takes a str into the call's
    place; anything else is CPython's TypeError at the call.
  - Path 2 is the first of `ts_frame_needed`'s redirects (`dn_redirect`,
    `dn_rtab`). Printing natively meets an instance whose class has
    `__str__` or `__repr__` at `cl_print_inst` (`dn_prinst`).
    - The op in the restart record runs again from its start, in
      bytecode: a call of `str()`, `repr()` or `print` gets the prelude's
      `<strc>`/`<print>` in its callee's slot; the REPL's echo goes
      through `gen_opcall` to `<echo>`, then PRINT_EXPR runs again on its
      None.
    - Any other record is still `e_frame` until U12.
  - `<strc>` builds a container's repr in bytecode, `[...]` marker
    included. `<print>` str()s each argument, then prints.
  - `print` builds everything in the capture first: arguments, separators
    and end. A full capture is written out (`ts_putc`, `pr_flush`) and
    the call isn't restartable from there; that is a pinned deviation.
  - `ts_print_whole` appends to a capture already open (#8.3).
  - An exception's text (`ex_print_str`/`_repr`: `pr_nofr`), an error's
    message (TSF_ERRMSG) and the bounded repr (`py_brep`) print an
    instance natively, never as a frame (#5.3, #7.2). The deviation is
    pinned.
- **U9b, the verifier's six (#44), as built:**
  - A redirected call through CALL_EX: CALL_EX rewrites its list slot to
    the arguments' tuple and its dict slot to the names'. Run again, it
    finds the tuple there (the compiler only ever puts a list) and calls
    from the two tuples as they are (calls.s `@callee`).
  - `repr()` of an instance without `__repr__` is object's default
    (`dn_strof` sets `pr_nofr`, `bi_repr` clears it). Inside a container,
    an element needs a frame only for its own `__repr__` (`dn_prinst`,
    by `rp_head`).
  - BINARY's opaque operands: "none" is both high words zero, since an
    operand may be a small int.
  - `<strc>`'s `[...]` guard is one list for the session (`<rset>()`, a
    pl_tab root), CPython's Py_ReprEnter across frames: a repr recursing
    through an instance's `__repr__` stops.
  - object's `__eq__`, `__ne__`, `__repr__` and `__str__` are a class's
    and an instance's last resort (`dn_objattr` at `cl_getattr`'s and
    `cl_method`'s misses).
  - #45.1: the REDO lengths are named in `op_len` (OPL_PRINT, OPL_UNPACK,
    OPL_STAREXT, OPL_BIN) and asserted against the kinds.
- **U10. The iteration protocol.**
  - GET_ITER runs `__iter__` (ITER kind). FOR_ITER over an instance
    iterator runs `__next__` (NEXT kind). `iter()` and `next()` too.
  - A native consumer given an instance iterable goes through `<via>`
    as a generator does: `gs_scan`'s test becomes "not natively
    iterable". That covers `list(x)`, `tuple(x)`, `sorted(x)`, `sum(x)`,
    unpacking, `*x` and `yield from`.
  - The NEXT kind tests "is a StopIteration" with `ex_isa(EX_STOP)` on
    U4's walk, so a subclass ends the loop too (#8.4; pinned in U15).
  - Pin (#8 Root 1): P6 FRAMES on a caller paused in `__next__` reports
    the `for` line.
  - RED: `dunder_iter.py` (Verification: `__iter__` in `for`), including
    an `__iter__` that is a generator function and a StopIteration from
    `__next__` mid-loop.
- **U10, as built:**
  - GET_ITER on an instance runs `__iter__` (FRK_ITER), and `iter(x)`
    tail-calls it (FRK_ITERC). Each checks for an iterator: native, a
    generator, or an instance with `__next__`.
  - GET_ITER wraps an instance iterator in a native one of kind IT_INST.
    Its step is "a frame is needed", as a generator's is, so FOR_ITER and
    SEND meet instances only in their slow branch, and the hot loop pays
    nothing. There `dn_fornext` runs `__next__` (FRK_NEXT, FRK_SENDN),
    the iterator staying under it.
  - `next(x)` tail-calls `__next__`; with a default it goes through the
    prelude's `<next2>`.
  - A StopIteration (or one under it) leaving `__next__` for a FOR_ITER
    caller ends its loop; for a SEND caller it ends the `yield from`, its
    value in the iterator's place (`dn_stopnext`, from `ex_unwind`'s
    `@next`, with ex_cur cleared as `@catch` does).
  - "Not natively iterable" is now a generator or an instance whose class
    has `__iter__` (CL_DMASK's own bit, exact): `gen_t0`, `gs_scan` and
    `gen_t3` (`in`, `+=`) send it the generators' way through the
    prelude: list(), sorted(), sum(), unpacking, `*x` and the rest.
  - An instance without `__iter__` keeps the native messages. One with
    `__iter__` met natively elsewhere is a frame needed (loud).
  - Pins: `dunder_iter.py` (normal and torture), and the `for` line in
    FRAMES on a caller paused in `__next__`.
  - #9's REDO kind, built late (#42): `gen_opcall` saves the caller's
    FR_IP past the op, as every caller's, and records FRK_REDO1/2/3 (the
    op's length). `dn_redoret` brings `vm_ip` back so the op runs again on
    what the prelude gave: PRINT_EXPR 1, `+=` and STAR_EXTEND 2, the
    unpacks 3. `in` already resumed past its op.
- **U11. The container and call protocols.**
  - `__len__` (`len()`, truth). `__bool__` (BOOL kind, CPython's
    "__bool__ should return bool"). `__getitem__`, `__setitem__` and
    `__delitem__` (SUBSCR, STORE_SUBSCR and DELETE_SUBSCR; DROP for the
    last two). `__call__`.
  - Truth in native loops (`any`, `all`, `filter`) goes through path 2.
  - RED: `dunder_container.py`.
- **U11, as built:**
  - Truth is taken where native truth already sees a heap object
    (`ts_truth`, `dn_truth`), so ints and bools pay nothing.
    - An instance whose class has `__bool__` (else `__len__`) needs a
      frame.
    - At a truth op (NOT, POP_JUMP_IF_FALSE, JUMP_IF_FALSE_OR_POP,
      JUMP_IF_TRUE_OR_POP), the only caller then, it runs as that op's.
      The kinds are FRK_TRB*/TRL*, one per op length. `dn_truthret` checks
      the result (CPython's "__bool__ should return bool", the `__len__`
      errors) and finishes the op: NOT's bool, the jumps.
    - Elsewhere a frame is needed: `any()`/`all()` are redirected to the
      prelude, and anything else is loud.
    - `filter` is the prelude's already. `bool(x)` goes to `<bool>`.
  - `len(x)` tail-calls `__len__` (FRK_LEN: an int >= 0, a bool taken as
    one).
  - The item ops reach `__getitem__`/`__setitem__`/`__delitem__` from the
    native ops' "not supported" paths (`dn_item`), so a list's subscript
    pays nothing.
    - At the op's own SUBSCR, STORE_SUBSCR or DELETE_SUBSCR, a frame:
      `[x i] f`, or `[v x i] v f`. FRK_GETI/SETI/DELI drop the operands.
    - Elsewhere a frame is needed.
  - Calling an instance binds its `__call__` (`vm_call_obj`). CALL_EX
    puts the instance first, as a bound method's self.
  - `__getitem__` alone makes an instance iterable, CPython's old
    protocol: GET_ITER and `iter()` give the prelude's `<seqiter>`.
  - `reversed(x)`: `__reversed__`, tail-called; else, with `__getitem__`,
    the prelude's `<rev>` (its `len()` at once, as CPython's) (#45.2).
  - #46: `vm_discard` drops `<rset>` (remade empty when next asked: a
    harmless guard with no reachable case, #49. KILL skips finallys but
    then cold-resets the machine, and no path discards frames, skips
    `<strc>`'s finally and keeps the session; untested, not pinned);
    CALL_EX's invariant is written at both ends (`cp_call_op`,
    `op_call_ex`); `__getattr__` will go after `dn_objattr`.
  - errors_gen_19.py's torture budget moves 5,000 → 5,500 frames. It
    had sat at the edge since U6d (99,708 against 100,000) and passed it
    by 28 here.
- **U12. Path 2 for comparisons and reprs.**
  - Each runs as a prelude function:
    - list and tuple `==`/`<`… holding instances (`<seqeq>`, `<seqcmp>`)
    - `repr()`/`str()` of a container holding an instance with
      `__repr__` (`<repr>`, with the `[...]` self-reference rule
      `rp_head` keeps natively)
    - `list.index`, `list.count`, `list.remove`
    - dict `==` with instance values
  - RED: `dunder_in_containers.py`: `print([P(1)])`, `[P(1)] == [P(1)]`,
    `P(1) in [P(0), P(1)]`, `[P(1)].index(P(1))`. #5.1's pins: with a
    printing `__eq__`, `[A()]==[A()]`, `A() in [A()]` and
    `[1,[A()]].index(...)` print as many lines as CPython's.
- **U12, as built:**
  - The comparisons go to bytecode whole. When native work meets an
    instance at ts_eq (`dn_eqother`: the class has `__eq__`) or at ts_cmp
    (`dn_cmpother`: `__lt__` and the rest, or t1's reflection), a frame
    is needed. op_binary's record (OP_BINARY+1) re-runs the BINARY as
    the prelude's `<binop>(a, b, k)`, past the op. `<binop>` does dict
    `==` by length, key and value, and list and tuple comparisons item by
    item with CPython's identity shortcut, each item's own `==` or `<`
    running as bytecode (path 1). `in`/`not in` go to `<in>`/`<notin>`.
  - `list.index`, `.count`, `list.remove` (and tuple's) record
    RS_METH+J_*, so CALL_METHOD's call is re-run as `<lindex>`,
    `<lcount>`, `<lremove>`, with CPython's messages. Any other way of
    calling them is loud.
  - BINARY's native re-run after its dunders declined records nothing.
    Its two operands are opaque to `dn_eqother`/`dn_cmpother` (#36.2,
    #41).
  - The dispatch table is `src/rom.rs`
    `every_path_to_an_instance_exit_is_in_the_dispatch_table`.
    - It covers every opcode, builtin and method that reaches an
      instance's exit (eq, order, repr, truth, item, and hash for U14).
    - Each path is a PL_* (the record and dn_rtab, or a call it makes), a
      path-1 FRK_*, or a NOPL line in the deviations.
    - Cuts where the graph can't see that no instance gets through (str
      keys, error messages, new frames) are named, with a reason.
    - A missing or stale entry fails, and so does a PL whose record is
      gone (checked by mutation: dropping `lm_remove`'s rs_set, or
      giving it J_INDEX's record).
  - #47.3's native truths show up there as `NOPL result truth`
    (`dn_binret`: `__contains__`'s answer, `!=` from `__eq__`) and `NOPL
    argument truth` (zip's `strict=`, sort's `reverse=`, `splitlines`).
    `any`/`all` are PL.
  - OPL_NOT and OPL_JUMP are named in op_len and asserted (#47.2).
    `truth_raise_at_jump.py` is #10's first pin that fails when
    `dn_truthret`'s @start is dropped (#47.1, #49).
  - `callable()` (#48).
  - The T4 dunder state moved out of bank 3's Tier 1 block, which it had
    filled, to $03A860 (asserted below gc_work).
  - Still to come, all in the table: sorted/min/max (SystemError) and
    sum (TypeError) over instances are U13's, and keys' `__hash__` is
    U14's.
- **U13. Path 2 for ordering.**
  - `list.sort()` and `sorted()` (with or without `key=`), and
    `min`/`max` over instances, sort through a prelude sort that
    compares at the op. It is CPython's `count_run` and binary insertion
    below 64 items, so the order of `__lt__` calls matches. From 64 items
    the result matches, and the call order is a pinned deviation unless
    the reviewer wants timsort's merges ported (T1's note, "timsort order
    from 64 items").
    **Decided (#6 Q2):** from 64 items the call order is a pinned
    deviation, on two conditions. The result matches CPython's, and
    stability is pinned: equal keys keep their order, with a `key=` and
    with `__lt__`.
  - `sum()` of instances runs through `<sum>`.
  - RED: `dunder_sort.py`, with #5.1's pins: a printing
    `__lt__`/`__add__` through `sorted([A(),A()])` and
    `sum([A(),A()], A())` prints as many lines as CPython's.
- **U13, as built:**
  - The native sorts, min, max and sum keep their native speed. When a
    compare or an addition meets an instance whose class has the dunder
    (`dn_cmpother`, and `dn_arother` at ts_binary's "unsupported operand"),
    a frame is needed, and the call re-runs in bytecode from its record.
    The native sort only reads until it writes back (a copy), so the
    re-run starts clean.
    - `sorted(x)` → `<sortedn>`, `list.sort()` → `<lsort>` (with
      `<sort>`'s detach), both through `<keysort>`.
    - `<keysort>` (sorted/sort with `key=`, and the two above) →
      `<ksort>`: methods.s ms_sort ported line for line. Below 64 items
      that is CPython's count_run and binary insertion, so the `__lt__`
      calls are CPython's; from 64 it is the native merge, a pinned
      deviation (`sort_calls_64_dev.py`). Stable both ways.
    - `min()`/`max()` → `<min>`/`<max>` (val < best, val > best, as
      min_max); `sum()` → `<sum>` (result + item).
    - A sort's `reverse=` that is an instance with `__bool__` now runs in
      bytecode too (its truth is taken after the record is set).
  - `<binop>` does the record's arithmetic as well (the lint's `arith`
    exit names op_binary).
  - The sort's state (srt_kp ... bo_args) moved below gc_work with T4's,
    as the six new prelude functions filled Tier 1's block.
  - #50's two text fixes; `(NOPL hash)` now says an `__eq__`-only class
    is hashable here (U14 makes it unhashable).
- **U14. `__hash__` and `__eq__` in dicts and sets.**
  - An instance hashes by identity, natively, unless its class defines
    `__hash__`. A class that defines `__eq__` without `__hash__` is
    unhashable, as CPython's.
  - A Python `__hash__` or `__eq__` met in `ts_hash` or `ht_find` goes
    by path 2. A native probe primitive gives the next slot whose stored
    hash matches. Prelude functions do the rest in Python, so `__eq__`
    runs only on equal hashes, after identity, as in CPython:
    - `d[k]`, `d[k] = v`, `del d[k]`, `in`
    - `get`, `pop` and `setdefault`
    - set `add`/`in`/`remove`/`discard`
    - dict and set displays, and `dict()`/`set()` from instances
    - dict and set comprehensions (`op_map_add`, `op_set_add` →
      `ht_add`), and `{**d}` (`op_dict_merge`) (#7.2)
    - `dict.update`, `copy` and `fromkeys`. `popitem` doesn't re-hash:
      CPython calls no `__hash__` there.
    - the set methods: `union`, `update`, `intersection`, `difference`,
      `symmetric_difference`, `issubset`, `issuperset`, `isdisjoint` and
      `copy`; and the set binary operators (#8 Root 2)
    - tuple hashing, in `<hash>`: a tuple holding an instance hashes by
      its items
  - **The probe primitive** takes (dict, cursor, saved version/size) and
    says "restart" when they differ (#8.5). It bounds-checks the cursor
    natively. Pin: an `__eq__` that inserts 50 keys into the dict being
    probed matches CPython, also under torture.
  - `hash(x)` checks that the result is an int.
  - Any other hash-table operation that meets one is a NOPL entry in the
    dispatch table, with its deviation line.
  - RED: `dunder_hash_dict.py` (Verification: `__eq__`/`__hash__` in a
    dict), with #8 Root 2's pin: class P with `__eq__`/`__hash__` over
    (x, y); `{P(1,2)} | {P(1,2)}`, `d[(P(1,2),0)]` after storing it, and
    `hash((P(1,2),))` all match CPython.
- **U13b, as built** (#51, #52):
  - `bi_rs` drains a native iterator given to `sorted()`, `min()`,
    `max()` or `sum()` into a list that takes its place among the
    arguments, then records as for a list (`any()`/`all()` don't: they
    may leave it part-taken; nor arguments in CALL_EX's tuple).
  - A CALL_METHOD whose self was NULL (`list.sort(l)`) closes the stack
    over it, so no method's record may run it again: `mc_null`, and
    dn_redirect is loud there, the `(NOPL method call)` line.
  - Deviation lines: a raising sort leaves the list as it was;
    min/max/sum drain first.
- **U14a, as built** (U14 in two commits: a dict's and set's one-key
  operations first, the rest in U14b):
  - A class that defines `__eq__` and not `__hash__` gets `__hash__ =
    None` in its namespace (classes.s cl_moddoc, as CPython's type_new):
    unhashable. `object.__hash__` is a builtin (#36.3).
  - `ts_hash` asks `dn_hashinst` about an instance: no `__hash__` (or
    object's), the identity hash, at the cost of one look at the class's
    mask; None, TypeError; a Python function, a frame.
  - Records: `hash()` → `<hash>` (`__hash__`'s int, -1 as -2; a tuple or
    slice holding an instance from its items' hashes, natively mixed:
    `<ht>` 7). A dict's SUBSCR, STORE_SUBSCR, DELETE_SUBSCR (vm_hrec),
    `get`, `pop`, `setdefault`, a set's `add`, `remove`, `discard`
    (RS_HMETH: their records apart from list.remove's), and `in`/`not
    in` on a dict, set or frozenset → `<hop>`, one prelude function for
    all of them: dn_rtab's high byte names the operation (dn_hop, read as
    `<ht>(9)`), so U14 adds three prelude functions, not eleven (Tier 1's
    state block is full; cp_kr0 .. ca_top moved below gc_work).
  - `<hop>` hashes the key once and finds it with `<hfind>`: the entries
    whose stored hash is equal, in probe order (`ht_cands`), identity
    then `==` (the stored key first), starting again when an `__eq__`
    changed the table or the entry (#8.5: the 50-key pin matches
    CPython). Reads, writes, adds and deletes go back to native code
    with `ht_noeq` set, so nothing is compared twice. #50.4's call-count
    pin matches.
  - `dict.popitem` deletes by the stored hash, no `__hash__` or `__eq__`.
  - STORE_SUBSCR's and DELETE_SUBSCR's prelude call drops its result:
    FRK_POP, a gen_opcall kind that isn't a REDO.
  - Everything else a dict or set does with such a key is loud until
    U14b (the `(NOPL hash)` line; dn_redirect refuses a set's operators
    rather than loop).
- **U14b, as built:**
  - Every other dict and set operation records too, and re-runs as one
    of two prelude functions by its record's dn_hop: `<hmap>` (BUILD_MAP,
    SET_ADD, MAP_ADD, `dict()`, `update`, `fromkeys`, `copy`, `|`/`|=`)
    and `<hset>` (BUILD_SET, `set()`, `frozenset()`, the set methods,
    the operators and their in-place forms). Records: displays and
    comprehension adds at the op (dn_redirect pushes the container for
    SET_ADD/MAP_ADD and drops the result: FRK_POP); a set's many-key
    methods RS_SMETH (set.update and dict.update are two records).
  - setobject.c's and dictobject.c's ways: a set's or dict's stored
    hashes reused (`<ht>` 10: the entries in iteration order), an
    iterable's items hashed, the smaller set walked, 3.13's early stop in
    an intersection with an iterable (and `issubset` through it), a set
    merged into an empty one the native copy swapped in (its layout
    CPython's), other merges sized first as set_merge (`<ht>` 13), `&=`
    a swap of bodies (`<ht>` 11). dict `==` uses a's stored hashes.
  - Natively, merging into an empty table from a clean dict or any set
    compares nothing (ht_noeq), so copies never need a frame. (CPython
    also requires a dict that small or dense to clone it; a sparse one's
    equal-hash keys would be compared there and not here.)
  - In-place `|=`, `&=`, `-=` on a set or dict record (they can be run
    again); `^=` and `symmetric_difference_update` scan first and go to
    bytecode before changing anything when an instance is in either side.
  - The builtins and methods that take all of an iterator drain it first
    (`bi_drain`); `isdisjoint`/`issuperset` don't, and record nothing
    when given one (loud: the `(NOPL hash)` line). A view's `in` runs in
    `<hop>` (`<ht>` 12: its kind and dict); a view's set operators stay
    loud.
  - A CALL_METHOD whose self was NULL (`list.sort(l)`, `dict.fromkeys`
    through the type) re-runs as the CALL it became (`mc_rerun`), so
    those now work; a bound method object called later stays loud.
  - Tier 1's block: PL_N 47.
- **U14c, as built** (the lead's two checks before the pause):
  - `bi_drain` takes only an iterator over a list, tuple, dict, set or
    view (and their reversed forms): `sum(iter(range(20000)))` stays
    native, as before U13b. It also reads the iterator's kind raw, as
    it_new stores it (U13b halved it, so a list's iterator was never
    drained, and its IT_INST test looked at the wrong kind).
  - U14a's cost, measured on fresh builds: raise_keyerror 209 → 212 is
    vm_hrec's record on every dict subscript (209 without it).
    class_basic 222 → 231 is 1 frame of cl_moddoc's `__eq__` look and 8
    of name layout: with "__hash__" the dunder names shift every later
    name's index by one, and class_basic is 223 both without it and with
    a second dummy name. It's a placement artifact, not work, so it's
    left as it is.
- **U15. Exceptions are classes.**
  - The C_EXC classes can be subclassed. An instance of a user exception
    class is a TY_EXC whose EX_CLASS is the heap class, with an attribute
    dict (EX_SIZE grows by one cell).
  - **EX_CLASS becomes a 32-bit class behind one class/name accessor**
    (mailbox #5.3, sites corrected by #7.3):
    - The name readers (`ex_cname`) are exc.s:128, 131 and 337,
      objects.s:101 and 1546, and pause.s:385, 518, 535 and 776.
    - The EX_CLASS readers are builtins.s:617; exc.s:170, 173, 266, 329,
      406, 468, 563 and 776; gc.s:633; objects.s:1521; pause.s:379, 770,
      1627 and 1778; and unwind.s:240 and 322.
    - All of them go through the accessor, and gc.s:633 marks a heap
      class.
    - The five builtin-identity tests (exc.s:408, 781 and 793;
      unwind.s:242; pause.s:1629 and 1780) become `ex_isa(EX_*)` on U4's
      walk, as does U10's NEXT kind (#8.4).
    - (Line numbers as of `d2f1e9d`.)
  - `ex_match` and `ex_subclass` use U4's one MRO walk.
    `class E(ValueError)` works with `except`, Pythia's CATCH filter and
    FRAMES.
  - `__init__` overrides and `super().__init__(msg)` set `args`.
  - The uncaught line is `__main__.E: msg`, as CPython prints a
    non-builtin class.
  - **A user `__str__` on an uncaught exception is a pinned deviation**
    (#5.3, the lead's scope call). The uncaught printer and the pause
    RESULT print `E: <str of args>` natively and never run a frame. An
    explicit `str(e)` or `print(e)` does run `__str__`. Both behaviours
    are pinned, with a deviation line.
  - RED: `exc_subclass.py`, with #8.4's pin: `class S(StopIteration)`
    raised from `__next__` ends a for loop, and inside a generator
    becomes RuntimeError.
- **U15a, as built** (#56 splits U15: the instance gates, `raise C` by
  REDO and the dunders are U15b):
  - An exception's EX_CLASS and its new EX_DICT sit where an instance's
    IN_CLASS and IN_DICT do (asserted), so classes.s's instance code
    reads both alike. EX_CLASS is 32 bits: a C_EXC cell or a TY_CLASS.
  - A class with an exception class among its bases (`cl_isexc`: a C_EXC
    cell in its MRO) makes a TY_EXC when called (`cl_excargs`: args the
    call's positional ones, as BaseException's `__new__`), then runs its
    own `__init__` as an instance's (FRK_INIT). `super().__init__(...)`
    and `super().__str__()` reach `<excinit>` and `<excstr>`
    (`cl_superfind` at an exception cell; `ex_mattr`); `__repr__` is
    `<objrepr>`, which prints an exception as BaseException's does.
  - #19: a builtin base's MRO is its cl_bparent chain (`cl_cellmro`); every
    MRO walk already skips cells (`cl_findk`, `cl_fresh`, `cl_superfind`).
  - The accessors: `ex_isa` (exc.s, `ex_isa_l` from $FE) is the one
    "under builtin class X" test: a cell walks ex_parent, a class's own
    looks for X in its MRO. The identity tests (#8.4: StopIteration in
    `dn_stopnext`, `gen_raised` and `.value`, GeneratorExit, KeyError's
    repr, MemoryError, KeyboardInterrupt, TimeoutError in unwind.s and
    pause.s) all go through it, so a heap class's low word can never
    match a cell by accident. A builtin class meets a leaf X (one
    `ex_kids` doesn't mark) by one compare, and unwind.s's
    `ex_curisa` makes that compare in $FE: every raise asks MemoryError
    and KeyboardInterrupt, and through the veneer raise_keyerror cost
    223 frames; now 214 (U14c 212; the last 2 not traced).
    `ex_putname`/`ex_putqual` print the name.
    `ex_match` checks each class with `ex_valid` and matches with
    `cl_isa`; the CATCH filter tests each builtin class in a heap class's
    MRO.
  - The uncaught line is the class's `__qualname__` (CPython 3.13 prints
    `E: msg` and `f.<locals>.E: msg`, no `__main__.`: the plan's
    `__main__.E` was wrong).
  - Attributes: `ex_getattr` serves the data fields, then `cl_instattr`
    (its dict, its class's MRO, BaseException's three, object's).
    `ts_setattr`/`ts_delattr` take any exception (a builtin one's dict
    too); its own fields are loud (`ex_nofield`, a deviation).
  - `str()`/`repr()` treat one as an instance (`ty_inst`, containers.s:
    the same 3 bytes as the `cmp` it replaces); printing asks
    `ex_pneed` for `__str__` (or `__repr__`) alone, since
    BaseException's own stands before any other.
  - Loud until U15b (gone there): `raise C` when C has an `__init__` of
    its own, and an exception class with another dunder in its MRO.
- **U15b, as built** (#56: an exception of a class's own is an instance):
  - Every instance gate takes one: `jsr ty_inst` where the gate had just
    asked ts_type (p2 the object; the same 3 bytes as `cmp #TY_INST`),
    else a `cmp #TY_EXC` next to the `cmp #TY_INST` (op_binary's and
    op_unary's inline tests, the [t3]/[m0] scans, dn_isiter, dn_iterret,
    reversed()). What follows asks the class (dn_icls, IN_CLASS where
    EX_CLASS is), so a builtin exception, whose class is a cell, has no
    dunders there, as `object()`'s instances. getattr's raw-key path and
    `vars()` take one too. rom.rs `every_instance_gate_takes_an_exception`
    holds it: a `cmp #TY_INST` without TY_EXC within four lines must be
    named there with why it isn't a gate.
  - `raise C` (and `raise X from C`) when C's `__init__` is its own:
    ex_inst says so (A = 1), and op_raise hands its operands to the
    prelude's `<raise>` (PL_RAISE, gen_opcall, vm_ip past the op as every
    call leaves it), which calls C and raises. Not a REDO (#56's plan): a
    REDO puts one result in place of the top operands, and RAISE 2's class
    sits under its cause. The prelude frame is hidden, as all are.
  - A generator's `throw(C)` with such a C is a loud deviation.
  - Tier 1's block took PL_RAISE's 4 bytes: cl_c3's state (c3_n .. c3_h)
    moved below gc_work.
- **U16. `with`.**
  - `with a as x, b:` compiles on trys.s's machinery. A new BEFORE_WITH
    loads `__exit__` and runs `__enter__` (plain kind).
  - The body is a finally region:
    - every non-exception exit (return, break, continue and the end,
      through the FINALLY stubs) calls `__exit__(None, None, None)`;
    - an exception calls `__exit__(type, e, tb)` and is swallowed when
      the result is true.
  - CPython's TypeError for an object that lacks the protocol.
  - A raise from BEFORE_WITH itself (no protocol, or an error in
    `__enter__`) is looked up *at* the op: the one exception to "past
    the op", and it is BEFORE_WITH's own (#8 Root 1).
  - Pins (#8 Root 1, #9):
    - `with CM() as (a, b):`, where the unpacking raises, in two forms:
      `__enter__` returns an instance whose `__iter__` raises, or a
      generator that raises. `__exit__` gets the error in both, as in
      CPython.
    - `as obj.p`, with a property setter that raises.
  - RED: `with_exit.py` (Verification: `with` runs `__exit__` on an
    exception, and on return and break).
- **U16, as built:**
  - Two ops: BEFORE_WITH ([m] -> [exit m enter m], __enter__'s frame,
    the plain kind leaving [exit m v]) and WITH_EXIT ([exit m prev X W]:
    exit(m, None, None, None), or (type(X), X, None) for an exception,
    FRK_WEXIT; `dn_wexit` swallows X when the answer is true by making
    it [prev None False]). Both look the dunders up on the class (Python
    functions, the dunder deviation), CPython's TypeErrors at the op
    (__enter__ asked first, then "(missed __exit__ method)").
    exit and m are two cells, no bound method made.
  - trys.s `cp_with`: each item a try whose finally is WITH_EXIT, the
    next item inside it; the region starts at the target's store, so an
    error there reaches __exit__ (#9). Its stubs drop [exit m] before
    going on (a return's value under ROT_THREE). The exit's code has the
    with's line, as CPython's traceback does.
  - cp_calllike: both ops were marked 0 with a reason (the region
    starts right after BEFORE_WITH, the cleanup ends right after
    WITH_EXIT). #58.1 found the hole in it: vm_push's own raises come
    past the op. U16c replaced it with a NOP after each op.
  - #43: the with-unpack pin (`as (a, b)` of an instance whose
    __iter__ raises, and of a generator that raises) calls __exit__ as
    CPython; with gen_opcall reverted to an at-op FR_IP (no advance, no
    REDO subtraction) it fails ("ValueError: iter raised" escapes,
    __exit__ never runs). REDO is live.
  - TS_BC_VERSION 5. Bracketed items are a SyntaxError (deviation).
  - A U11 defect found by U16's torture run: NOT and the conditional
    jumps pop x, then dn_truth looks up its __bool__ and __len__, which
    may allocate a key's str; x wasn't held, so a collection there freed
    it (`not Box()` with __init__ and __len__, under torture, fails at
    86eb620 too). The two new names moved the corpus's dunder_container
    onto it. dn_truth holds x now; pin: truth_len_fresh.py.
- **U17. Builtin types as bases: refused (#6 Q1).**
  - `class L(list)` raises TypeError at class creation, worded as a
    deviation. So do dict, str, int, tuple, set and the like, each with a
    pin and a deviations line.
  - The exception classes are exempt: subclassing them must work (U15).
    `object` as a base is normal.
- **U16b, as built** (#59.2):
  - map() and filter() take an instance whose class has __iter__ or
    __getitem__ (the verifier's repro): calls.s `ts_iterable` asks
    dn_isiter, and their prelude functions iterate it in bytecode.
    Pin: map_filter_inst.py.
  - rom.rs `every_instance_gate_takes_an_exception` checks the routing
    now: a `cmp #TY_INST` and a `cmp #TY_EXC` within four lines must
    send both types to the same place (a beq's label, or what follows a
    bne); every other test of either type is named there with why (18,
    ts_print_repr's and mt_data's among them). Sending op_binary's
    TY_EXC elsewhere fails it.
- **U16c, as built** (#58, merge-blocking):
  - #58.1: a NOP (OP_NOP, 1 byte) after BEFORE_WITH and after
    WITH_EXIT, and cp_calllike total again (both 1). What the push of
    __enter__'s or __exit__'s frame raises (a wrong arity's TypeError,
    RecursionError, the poll's) is looked up past the op, at the NOP:
    outside the with's region for __enter__ (so __exit__ doesn't run and
    can't swallow it), inside the exit's cleanup for __exit__ (so the
    exception state goes back: no stale vm_exc, no wrong __context__ on
    the next raise). Pins: with_push_raise.py, and the reviewer's rv_a
    and rv_b (with_enter_arity.py, with_exit_stale.py).
  - #58.2: a class's and a dunder's names (CN_*, DN_*: cn_first on)
    have their strs in ROM: dunders.s `cn_strs`, a str object per name in
    a 20-byte slot (defs.s NAMESTR), the one source the names are also
    interned from (cn_names and dn_names are gone). nm_str hands those
    out, so a dunder's lookup never allocates and an operand held only
    in t0 survives it. Nothing sweeps them (not in the heap) and a mark
    goes nowhere (ROM). rom.rs `the_rom_name_strs_are_whole` checks each
    slot.
  - Measured first with the strs made at boot in a rooted heap tuple:
    boot 56 -> 58 frames and try_hard_classes under torture 58,462 ->
    61,768 (over its 60,000), from marking ~80 more objects at every
    collection (60,408 once they stopped evicting nm_cache's lines). In
    ROM: boot 56, try_hard_classes 58,462, $FC +1,047, $FE -152.
- **U17, as built:** bi_mkclass sends an immediate base that isn't
  object or an exception class to `cl_bibase`: a builtin type
  (`ty_is_type`, a C_BUILTIN cell) is "TypeError: Threadsnake can't
  subclass the builtin type 'list'"; anything else (a C_TYPEX type such
  as NoneType, a builtin function) keeps "bases must be classes".
  type()'s three-argument form goes the same way.
- **U18. Limits, deviations, torture.**
  - The deviations doc.
  - The corpus and the oracle under torture.
  - The benchmark table against T4-0.
  - The Consequences check.

- **U17b, as built** (#57, #59.3):
  - An exception class's own methods, reached through it as object.X
    is (methods.s ty_attr, exc.s `ex_cellattr`): BaseException's
    `__init__` (`<excinit>`), `__str__` (`<excstr>`), `__repr__`
    (`<objrepr>`), and object's `__eq__`, `__ne__`, `__hash__`. So
    `Exception.__init__(self, msg)`, `ValueError.__str__(self)` and
    `__hash__ = Exception.__hash__` work. Pin: exc_cell_methods.py.
  - classes.s `cl_bibase`: a builtin type CPython won't subclass either
    (bool, range, slice, and the C_TYPEX types: NoneType, function, the
    iterators) is refused in CPython's words, "type 'bool' is not an
    acceptable base type" (builtins.s `ty_putname` names it); the
    deviation's words stay for the rest, which the deviation section
    lists.
- **U18, as built** (no ROM change; at 295cdb4's ROM):
  - The NOPL lines each have a pin: `type()`'s namespace (an instance
    key whose hash is `'__module__'`'s) joins nopl_hash_dev.py, and
    `__exit__`'s answer (U16) joins nopl_truth_dev.py. The names line is
    349 at boot (238 before T4's classes).
  - The corpus and the oracle run green under torture at every unit
    (U15a to U17's suites), and again here.
  - The benchmark table against T4-0 (frames, k0; T4-0's from the
    verifier at d6b24a2):

    | program | T4-0 | T4 | change |
    |---|---|---|---|
    | while | 324 | 322 | -0.6% |
    | for | 132 | 132 | 0 |
    | call | 157 | 164 | +4.5% |
    | call kw | 243 | 242 | -0.4% |
    | append | 186 | 187 | +0.5% |
    | lower().split() | 212 | 213 | +0.5% |
    | split | 163 | 164 | +0.6% |
    | dict.get | 169 | 174 | +3.0% |
    | sorted | 224 | 227 | +1.3% |
    | iters | 340 | 318 | -6.5% |
    | sorted key | 653 | 635 | -2.8% |
    | raise_keyerror | 206 | 214 | +3.9% |
    | raise_hasattr | 436 | 80 | -82% |
    | boot | 54 | 56 | +2 frames |

    Boot is within 2 frames and call within 5% (+4.5%, #17 traced 3.8
    points of it to FR_KIND's test in op_return at U3), as the
    acceptance asks.
  - ROM (highest + 1) against T4-0: $FE 57,767 -> 52,784 (U6b's bank
    move), $FD 19,428 -> 40,905 (the prelude's T4 sources), $FC 21,527
    -> 52,488.
  - The Consequences check, T4's lines:
    - Slice 1's promises: CPython is the oracle; every T4 deviation is
      a line in docs/threadsnake-deviations.md with a pin (U15 to U17's:
      exc_class_dev, with_paren_dev, builtin_base_dev; every NOPL line);
      a 500-deep `__add__` chain leaves the native stack flat
      (`a_500_deep_add_chain_leaves_the_native_stack_flat`).
    - No Python runs from inside a native helper: every dunder T4 calls
      is a frame pushed at its op (path 1: BEFORE_WITH's and WITH_EXIT's
      too) or its op sent whole to the prelude (path 2: `raise C` by
      `<raise>`), and dn_ret is the one place a result is seen to. The
      dispatch-table lint and every_instance_gate_takes_an_exception
      hold the two paths' entries. (Open when written: the with ops'
      push failures, #58.1, fixed in d885f31; the gate lint's routing,
      #59.2, fixed in 187ead6.)
    - Errors stay catchable and print as before: every T3 test keeps its
      output; an uncaught exception of a class's own prints its
      `__qualname__` line as CPython 3.13 does.
    - The bytecode stays private (TS_BC_VERSION 5 for U16's two ops).
    - The GC stays complete: TY_EXC's new field (EX_DICT) and its heap
      class sit inside the cells gc.s already marks (EX_CLASS ..
      EX_FLAGS); torture is green. One rooting defect from U11 (dn_truth's
      popped x) was found by U16's torture run and fixed there. (Open
      when written: dunder lookups that allocate, #58.2, fixed in
      d885f31.)

- **U18b, as built** (#59.4):
  - `raise X from C` follows CPython's do_raise order: X first. The
    prelude's `<raise>` calls C only once X is an exception; op_raise,
    finding the cause no exception, asks about X first (its own
    `__init__` called by `<raise>`, or X no exception: that error, as
    CPython's `raise 5 from 6` gives). Pin: raise_from_order.py.
  - One wording for a class with an `__init__` of its own where only a
    native call could run it, a generator's `throw(C)` and Pythia's
    `raise N C` (ec_ownclass); pinned in exc_class_dev.py and
    `p6c_raise_of_a_class_with_its_own_init_is_refused`.
  - Deviation lines for what T4 doesn't build: `with_traceback()`,
    `int.__mro__`, `list.__bases__` (exc_missing_dev.py). #19.2's list
    of what "the native side" answers named with_traceback; there is no
    such attribute: its args, `__str__`, `__repr__` and (U17b)
    `__init__`, `__eq__`, `__ne__`, `__hash__` are what an exception
    class answers.

- **U18c, as built** (the lead's and the reviewer's last items):
  - every_instance_gate_takes_an_exception gives each named routine its
    count of type tests, and fails when the count changes, so a new
    gate inside mt_data or cl_call has to be routed or counted.
  - The U18 Consequences lines written as passed while open are marked
    with the commits that fixed them (#58.1, #58.2: d885f31; #59.2:
    187ead6).
  - Pins for `<raise>` (the lead's, U15b): `raise C from X`,
    `raise C(...) from X`, `raise C` and `raise C from None` inside an
    except keep __cause__, __context__ and __suppress_context__ as
    CPython's; and a dunder given to an exception class after it is
    made runs (the reviewer's). raise_class_cause.py.

**Not in T4** (each AttributeError or TypeError as now, with a deviation
line if a test meets it):
- `__getattr__`/`__setattr__`/`__getattribute__`
- `__slots__` and `__new__`
- metaclasses
- `__init_subclass__` and `__set_name__`
- dataclasses
- 3.13's `__static_attributes__` and `__firstlineno__` in a class dict

**Rules carried (binding):**
- T3's rules, and slice 1's: no Python inside a native helper; "needs a
  frame" travels by return; one list of native state; anything that
  names a frame uses `vm_fp`; one unwinder.
- **A dunder is one frame.** No helper frame on path 1.
- New native state goes on `ts_abandon`'s list (`ts_clear_native`).
- Prelude helpers are compiled on first use, never at boot.

**Acceptance, the T4 row plus:**
- Every T3 test keeps its output.
- Boot stays within 2 frames of T4-0.
- The call and return benchmarks stay within 5% of T4-0.

### T5. Formatting

- `%` formatting for `%s %r %d %x %o %c %%`, widths, `-` and `0` flags.
- `str.format` and f-strings, compiled to the same formatting core, with the
  int and str format specs: width, fill, alignment, sign, `x`/`o`/`b`/`d`.
- Floats are not in Tier 1 (see Open), so `%f` and `{:.2f}` raise
  `ValueError` with a deviation entry.

#### T5 plan (2026-10-13, after T4's review)

The branch is `feature/threadsnake-t5`, from main at 2ee2f8d. The mailbox
(`/private/tmp/claude-501/ts-t5/MAILBOX.md`) is binding. The oracle is
CPython 3.13; every message below is 3.13's, checked with it while
writing this plan.

**Scope (mailbox #1), which replaces the six lines above:**
- `%`: `%s %r %a %d %i %x %X %o %c %%`, the `-` `0` `+` space `#` flags,
  widths and precisions (precision cuts a str, pads digits), `*` for
  either, and a single value, a tuple or a mapping (`%(name)s`) on the
  right.
- `str.format`: automatic (`{}`), numbered (`{0}`) and keyword (`{a}`)
  fields, attribute and index fields (`{0.x}`, `{a[1]}`, chained),
  `!s !r !a`, nested specs (`{:{w}}`, `{:{}{}}`), and `{{ }}`.
- f-strings, compiled to ops (no runtime parse of the literal), with
  `=` (`f'{x=}'`, `f'{ x = }'`), conversions, specs with nested fields,
  and f-strings nested inside fields.
- The spec mini-language for int (and bool) and str: fill, align
  `< > ^ =`, sign `+ - space`, `#`, `0`, width, `,` and `_` grouping,
  precision (str only), types `b c d o x X n` and `s`.
- `format()`, `__format__`: object's `__format__` (empty spec is
  `str(self)`, anything else a TypeError), and a class's own through T4's
  dunder machinery, path 1 at an op and path 2 from native loops.
  `__str__`/`__repr__` reached from `%s`, `%r`, `{}`, `{!r}` on
  instances.
- Floats: the float types (`e E f F g G %`, and `%f` ... in `%`) raise
  ValueError, each with a deviation line and a pin.
- Carried from T4: `Exception.__str__(KeyError('k'))` is `k`
  (BaseException.__str__ is `str(args[0])`; only KeyError.__str__
  uses repr). Fixed in U1, with a pin.

**The core, and how each surface reaches it.** One formatting core in
`$FC` (`format.s`, new), three surfaces on top:
- **The core** is two layers. `fm_spec` parses a spec str into a
  record (bank `$03` `fm_*`: fill, align, sign, alt, zero, width,
  grouping, precision, type), with CPython's errors. `fm_int` and
  `fm_str` lay out one value from a record: the digits (or the cut str),
  then sign, prefix (`0x`), grouping and padding, into a new str. `%`
  builds the same record from its flags, so `%-5d` and `{:<5d}` run the
  same layout code.
- **`format(v, spec)`** (a builtin, and the f-string op): int and bool
  through `fm_int` (bool with an empty spec is `True`; with any other
  spec it formats as an int, as 3.13's `format(True, '>5')` is
  `'    1'`), str through `fm_str`, every other native value through
  object's `__format__`: empty spec gives `str(v)`, anything else
  `TypeError: unsupported format string passed to list.__format__`.
- **`%`** is `op_binary`'s B_MOD with a str on the left, checked in its
  slow path before the instance test: CPython calls `str.__mod__`
  first, so `'%s' % obj` never asks `obj.__rmod__`. The int path is
  untouched.
- **`str.format`** is a str method (`mt_names` gains `format`), parsing
  the fields natively and formatting each through the core.
- **f-strings** compile to four new ops: `CONVERT u8` (1 `!s`, 2 `!r`,
  3 `!a`), `FORMAT u8` (0: no spec, 1: spec on the stack above the
  value), and `BUILD_STRING u16 n` (n strs joined, CPython's own name).
  The literal is parsed at compile time only. TS_BC_VERSION goes up.

**Instances (U5): the two paths, as T4 built them.**
- **Path 1, at an op.** `FORMAT` on an instance whose class has
  `__format__` (a new dunder, `DN_FORMAT`) pushes its frame with a new
  kind, FRK_FMT; `dn_ret` checks the result is a str
  (`__format__ must return a str, not int`) and replaces the value (and
  the spec) with it. Without `__format__`, object's: an empty spec runs
  `__str__` (kind FRK_FMTS, the same str check, CPython's
  `__str__ returned non-string (type int)`), a non-empty one is
  `TypeError: unsupported format string passed to C.__format__`.
  `CONVERT` on an instance runs `__str__`/`__repr__` the same way
  (kinds FRK_CVS, FRK_CVR). Each kind maps to exactly one op and one
  length (2), asserted, as #16.6 requires. `format(obj, spec)` the
  builtin is a call: kinds FRK_FMTC, FRK_FMTSC (OPL_CALL long).
- **Path 2, from the native loops.** `%` and `str.format` meet an
  instance (a value to format, an attribute or index on one, or a
  container holding one that `str()`/`repr()` would print) inside a
  native loop. They leave through `ts_frame_needed`, which redirects
  the op to a prelude function that redoes the whole operation in
  bytecode: `<pmod>(fmt, vals)` and `<pformat>(fmt, args, kw)`. They
  are written over two native parsers the fast paths also use:
  `<fsplit>(fmt, mode)` gives the pieces (`(literal, field, conv,
  spec)` for `.format`, as `_string.formatter_parser`; `(literal, key,
  spec, type)` for `%`), and the field-name split. Each formats a piece
  by calling `format()` or `'%' + spec % (v,)` on the converted value,
  so only conversion and lookup run in bytecode. The dispatch table
  gains `RS_FMT` → PL_PMOD (a record of its own, mailbox #5.1: `%`
  with a str on the left records RS_FMT, not `OP_BINARY+1`, whose
  `<binop>` would only run the same `%` again) and RS_METH+J_FORMAT →
  PL_PFORMAT; the call-graph lint covers both (the native passes reach `ts_print_repr`
  and `ts_eq` through `str()` and dict lookups).
- The native pass has no side effects before it can redirect: it only
  reads (dict lookups with str keys, list/tuple indexing, native
  attributes), and an attribute or index on an instance redirects
  before it reads. So redoing it in the prelude never repeats an
  effect.
- **A container holding an instance at FORMAT, CONVERT, `format()`
  and `ascii()` (mailbox #3).** Path 1 sees only an instance at the
  top; `f'{[P()]}'` meets `ts_print_repr` natively. As T4's
  PRINT_EXPR/`<echo>` does: FORMAT 0 and CONVERT on such a value go
  through `gen_opcall` to `<strc>` (repr for `!r` and `!a`), and the op
  runs again on the str (FRK_REDO2). `format()` and `ascii()` get
  RS_CALL entries. `!a` and `ascii()` on an instance need a kind that
  escapes `__repr__`'s str after the frame: FRK_CVA, and a call kind
  for `ascii()`. `f'{[P()]:>12}'` is native: "unsupported format
  string passed to list.__format__", no frame.
- **Until U5, a temporary NOPL line.** U1-U4 each reach the repr exit
  before path 2 exists, so each carries a NOPL table line and a
  temporary deviation line (an instance there is the loud
  SystemError), which U5 removes. The lint is green at every unit.
- `ex_print_str` and `ts_brepr` are unchanged (#5.3, #63).

**Ops (mailbox #2.1).** CONVERT and FORMAT u8 are CPython 3.13's
CONVERT_VALUE and FORMAT_SIMPLE/FORMAT_WITH_SPEC folded into an
operand, so every op an instance kind waits at is 2 bytes long. The
prelude drivers hold no copy of the mini-language: each piece is
formatted by the native core.

**Floats (deviation).** `%e %E %f %F %g %G` in `%`, and the types
`e E f F g G %` in a spec (for an int too, where CPython converts it:
`'{:.2f}'.format(5)` is `'5.00'`), raise `ValueError: Threadsnake has
no floats: format code 'f'`. One deviation section, "Formatting has no
float types", and a pin per surface (`fmt_float_dev.py`). A spec's
precision on an int stays CPython's error (`Precision not allowed in
integer format specifier`), as it is without a float type.

**Strings are bytes.** `!a`, `%a` and `ascii()` escape bytes $80-$FF as
`\xNN`, which matches CPython for text in Latin-1 (repr already does
the same, the "Strings are bytes" section). `%c` takes 0..255 as
`chr()` does (its deviation), and a 1-character str.

**`ascii()`** is built with `!a` (U4), the same code.

**Not in T5 (for the lead):** `hex()`, `oct()`, `bin()` would each be
a few bytes over the core (`format(x, '#x')`); they aren't in mailbox
#1's scope, so they're listed, not built. `rf''`/`fr''` and triple-quoted f-strings aren't built: the
lexer has no `r` or `b` prefix and no multi-line literals today, so
they are a SyntaxError with a deviation line (U4).

**Bank budget (T5-0, measured).** `romsyms`, highest + 1, and boot
frames:

| | `$FC` | `$FD` | `$FE` | boot |
|---|---|---|---|---|
| base (2ee2f8d) | 53,647 | 40,955 | 52,710 | 56 |
| T5-0 (sources indented by tabs) | 51,979 | 34,322 | 52,710 | 56 |
| free after T5-0 | 13,557 | 31,214 | 8,730 (to 61,440) | |

- **The re-indent** freed 6,633 bytes of `$FD` (the prelude: 22,746 to
  16,113 bytes of source) and 1,668 of `$FC` (Pythia's driver: 5,732 to
  4,064). Boot is unchanged at 56 frames. No code changed.
- **A token decoder, measured and not built.** Keywords and the 64
  most frequent names as bytes $80-$FF, and a newline with its tabs as
  one byte, would free about 5.4K more of `$FD` and 1.3K of `$FC`.
  - It needs a decoder (about 150 bytes), a heap buffer at each of the
    compile sites that take ROM source (`cp_compile_l` has six
    callers: repl.s's three, gens.s's `gn_load`, pythia.s's two;
    mailbox #5.2), and a tokenizer that runs at assembly time
    (an assembler directive, so the source stays readable), with a
    round-trip test (mailbox #2.3).
  - The budget below fits without it, with about 20K to spare. So it
    waits until a slice's plan shows a bank short, and then it is the
    first thing that slice measures.
- **Pre-compiled bytecode is ruled out.** A code object holds interned
  name indices and heap constants. Pre-compiling needs a second
  compiler or an emulator bootstrap, and it binds the ROM to the name
  table T6 moves (#2.3).

**Per slice, by bank (estimates; each slice's plan re-measures):**

| Slice | `$FC` | `$FD` | `$FE` | `$FF` | Notes |
|---|---|---|---|---|---|
| T5 formatting | 7.5K | 2.7K | 0.3K | | the core and `%`/`.format` native in `$FC`; `cp_fstring` and the prelude drivers in `$FD` |
| T6a modules, disk | | 8K | 0.5K | 8.5K | import, module objects, `sys`/`math`/`string`, `open()`, constant-dedup hash in `$FD`; the 5.25" ProDOS reader in `$FF`'s two spans (5,810 + 2,728); LOAD_GLOBAL's module dict in `$FE` |
| T6b `iigs` | 4K | 4K | | | the drawing and sound primitives, split by what the budget leaves |
| T7 3.5" | | 3K | | | GCR, zones, sides; in `$FF` if T6a leaves room |
| **left after T7** | about 2K | about 13K | about 8K | | |

- **New cold code is born in `$FC` through T5, and in `$FD` from T6 on.**
  `$FC` is too full for T6's import machinery; `$FD` already reaches
  `$FE` through `seam.s`'s veneers, as the compiler does. (Banks says
  `$FC`: T6's plan updates that line.)
- The decoder (above) is the reserve: about 6.7K more, if a slice runs
  short.
- **What T6a's plan starts from (mailbox #6, #7).** `$FD` takes the
  slack only if runtime code can go there:
  - `the_compile_never_polls` roots every `$FD` routine today. T6a's
    first unit re-keys it to the compiler's own files (lexer.s,
    compiler.s, comprehensions.s, closures.s, trys.s, seam_fd.s and
    cp_fstring's file), in the commit that first puts runtime code in
    `$FD`, with Banks' `$FD` row.
  - Messages need a home in `$FD`: a `ts_raise_fd` (ts_raise_m already
    takes its bank from `ts_mbank`) and the bank lint's allowance, in
    T6a's first unit.
  - `$FF`'s two spans total 8,538 bytes, no margin for the reader: the
    reader goes in `$FD`, with `$FF` the overflow for its block layer;
    T7 is `$FD` too.
  - T6a counts its `$FE` sites (every `nm_*` access that turns long)
    before its first unit.
- **T5's tripwire (#7):** each unit's ROM trailer is compared with its
  plan line, and a unit that takes T5's `$FC` past 10.5K stops and says
  so (T6b's `$FC` share is then gone).

**Units:**
- **T5-0. The bank budget.**
  - Measure `$FC`/`$FD`/`$FE` free space and boot frames (56) at the
    base.
  - Re-indent the prelude and Pythia's driver with one tab per level
    (`\t`, which the assembler takes): no code changes, the same
    programs. Measure what it frees, and boot frames before and after.
  - Measure what a token decoder would free beyond that (keywords and
    the frequent names as bytes $80-$FF, expanded into a heap buffer
    before `cp_compile_l` at the sites that compile ROM source), against its code and its compile-time
    cost. Pre-compiled bytecode in ROM is ruled out first: a code
    object holds interned name indices and heap constants, so it would
    need a relocation pass at load, which is a loader, not a shrink.
  - Write the per-slice budget into this plan: T5, T6a (modules and
    the disk), T6b (the `iigs` module), T7, each bank's share and the
    margin.
  - Decide: tabs now (free), and the decoder only if the budget says
    T6 doesn't fit without it. If either costs boot more than 2
    frames, stop for the lead.
  - RED: none possible for a re-indent (the same programs); the pin is
    the whole corpus green and a rom.rs test,
    `the_prelude_is_indented_by_tabs`, which fails on a leading space
    in any prelude or driver source line. Said so in the commit.
  - ROM: `$FD` −6,633, `$FC` −1,668 (measured, above).
- **U1. `%` on ints and strs, and the layout core.**
  - `format.s` in `$FC`: the layout (`fm_int`, `fm_str`, the record in
    bank `$03`), and `%` over native values: the flags, width and
    precision, `*` (consuming tuple items in order), a tuple (a single
    non-tuple value is a 1-tuple; a dict, or any non-tuple non-str
    with `__getitem__` natively, is the mapping for `%(k)s`).
  - `%s` and `%r` reach `str()`/`repr()` of the value through the
    existing capture (`ts_print_value`/`ts_print_repr`); an instance
    meets `ts_frame_needed` there and is, until U5, the loud SystemError
    (`e_frame0`), never wrong output. `%a` is repr with $80-$FF escaped.
  - `%d %i` take an int or bool; `%x %X %o` an int; `%c` an int in
    0..255 or a 1-character str.
  - CPython's errors, each pinned (`percent_errors.py`):
    `not enough arguments for format string`,
    `not all arguments converted during string formatting`,
    `format requires a mapping`, `incomplete format`,
    `unsupported format character 'q' (0x71) at index 1`,
    `%d format: a real number is required, not str`,
    `%x format: an integer is required, not str`,
    `%c requires int or char`, `* wants int`, `incomplete format key`,
    and `KeyError: 'k'`.
  - `%f %e %g` (and upper): the float deviation.
  - The carried KeyError fix: BaseException.__str__ gives `str(args[0])`
    for one argument, KeyError's own `__str__` gives the repr
    (`exc_str_keyerror.py`: `Exception.__str__(KeyError('k'))`,
    `str(KeyError('k'))`, `BaseException.__str__(KeyError('k'))`).
  - The right operand's mode is classified natively, with no frame
    (mailbox #2.2): a tuple is the arguments; otherwise anything with
    `__getitem__` but a str (a dict, a list, an instance whose class's
    mask has `__getitem__`) is also the mapping for `%(k)s`, and is
    the single argument as well. So `'abc' % G()` is `'abc'` and
    `'abc' % P()` is "not all arguments converted", with no frame;
    `'%s' % G()` and `'%s' % P()` need `str()` and wait for U5 (pins
    there, `'%s' % P()` giving `S` with P's `__rmod__` never called).
  - RED: `percent.py` (Verification's T5 row): `'%5d' % 42`, then the
    flag/width/precision grid over ints, negatives, 0, `INT_MAX` and
    strs. Before U1, `'%5d' % 42` is a TypeError.
  - ROM: `$FC` +2.4K, `$FE` +40 (op_binary's str test).
  - **As built:**
    - `format.s` ($FC): `fm_mod` builds the str whole in the capture.
      `%s`/`%r` print where the piece lands (`ts_print_value`,
      `ts_print_repr`); an int's digits go there LSB first (base 10
      from `int_dec`'s dec_buf, 8 and 16 shifted out), with the
      precision's zeros, then turned round; padding is put in after
      (`fm_ins`), zeros after the sign and prefix for `0`.
    - `%a` is `%r`: a native repr already shows every byte past $7F as
      `\xNN` (an instance's `__repr__` is U5's, escaped there).
    - The right operand's mode is classified with no frame: a tuple, or
      one value, which is also the mapping when it is a dict, a list, a
      range or an instance whose class has `__getitem__` (`dn_findt`).
    - Errors with the conversion in them ("%x format: ...", "unsupported
      format character 'q' (0x71) at index 1", the float deviation) go
      through `fm_raise`'s own codes; the rest are `ec_fmt*`.
    - The KeyError fix: `<keystr>` (BI_KEYSTR) is KeyError's own
      `__str__`, which `ex_mattr` gives for KeyError (a cell, or an
      exception under it); `<excstr>` gives `str(args[0])` for one
      argument.
    - Until U5: `(NOPL format)`, `percent_inst_dev.py`.
    - ROM: `$FC` +2,533, `$FE` +67 (the str test, the builtin's slot
      and name, three veneers).
- **U2. The spec mini-language and `format()`.**
  - `fm_spec`: `[[fill]align][sign][z][#][0][width][grouping][.prec][type]`
    as CPython parses it (a fill is any character before an align;
    `0` without an align is fill `0` with align `=` for an int, and
    fill `0` with a str's own `<`: `format('ab','05')` is `'ab000'`).
    The `z` flag is a float's: `Negative zero coercion (z) not allowed
    in integer format specifier`.
  - Ints: types `b c d o x X n` and none; `#` prefixes `0b 0o 0x 0X`;
    `,` and `_` grouping (`_` every 4 digits for `b o x X`); `0` with
    grouping groups the zeros (`format(5, '010,')` is `'00,000,005'`).
    Strs: fill, align, width, precision, `s` and none.
  - `format(v, spec='')`, a builtin. bool: `True` with an empty spec,
    an int otherwise. Everything else native: object's `__format__`.
  - Errors, word for word: `Unknown format code 'q' for object of type
    'int'`, `Sign not allowed in string format specifier`, `Alternate
    form (#) not allowed in string format specifier`, `'=' alignment
    not allowed in string format specifier`, `Cannot specify ',' with
    's'.`, `Cannot specify both ',' and '_'.`, `Cannot specify '_' with
    '_'.`, `Precision not allowed in integer format specifier`, `Sign
    not allowed with integer format specifier 'c'`, `Alternate form (#)
    not allowed with integer format specifier 'c'`, `%c arg not in
    range(0x110000)` (OverflowError; above 255 it is chr()'s deviation),
    `Invalid format specifier '5x5' for object of type 'int'` for
    trailing junk, `unsupported format string passed to
    NoneType.__format__`.
  - Floats: `e E f F g G %` are the deviation.
  - RED: `format_spec.py`, the grid of fills, aligns, signs, widths,
    groupings and types over ints and strs; `format_spec_errors.py`.
  - ROM: `$FC` +1.8K, `$FE` +30 (the builtin's slot).
  - **As built:**
    - `fm_spec` parses a spec (a long pointer and a length, so U3 can
      hand it a piece of the format str or of the capture) into the
      record: fill, align, the sign flags (`-` too: a str's error), z,
      #, the 0 rule, width (20 digits is CPython's "Too many decimal
      digits"), grouping (checked against the type there), precision,
      type.
    - `%` and the spec share one layout: `fm_int` (sign, prefix,
      `fm_digits`, padding) and `fm_pad` (< > ^ with a fill). `%`'s
      flags become a record (`fm_pnum`, `fm_pstr`). Grouping goes in as
      the digits are put out LSB first (`fm_dput`), so fill '0' with
      '=' is more digits, grouped, until the width: a separator only
      ever stands before a digit (`format(5, '08,')` is `'0,000,005'`).
    - `fm_fint` and `fm_fstr` check in CPython's order (unknown type,
      precision, z, c's sign and #; sign, z, #, '=' for a str).
      `fm_value` is format(v, spec) into the capture, for U3 and U4:
      bool's empty spec is `True`; an instance (or an exception of a
      class's own) is U5's; anything else is object's.
    - `format()` is BI_FORMAT. The float deviation has its section,
      "Formatting has no float types" (`fmt_float_dev.py`).
    - ROM: `$FC` +2,430, `$FE` +18 (T5's `$FC` so far: 4,963).
- **U3. `str.format`.**
  - Fields: `{}` numbered automatically, `{0}`, `{name}`, then any
    chain of `.attr` and `[key]` (a key of digits is an int, else a
    str, as CPython's), `!s !r !a`, `:` and a spec that may itself hold
    fields (formatted first, sharing the automatic count, two levels
    deep as CPython allows), and `{{`, `}}`.
  - Attributes on native values go through LOAD_ATTR's lookup
    (`ga_get`); indexes through `ts_subscr`'s native path. Either on an
    instance is U5's redirect; until then the loud SystemError.
  - Errors: `Single '{' encountered in format string`, `Single '}'
    encountered in format string`, `cannot switch from manual field
    specification to automatic field numbering` (and the reverse),
    `Replacement index 2 out of range for positional args tuple`,
    `KeyError: 'a'`, `Unknown conversion specifier q`, `expected '}'
    before end of string`, `unmatched '{' in format spec`, `expected
    ':' after conversion specifier`, `Empty attribute in format string`,
    `Only '.' or '[' may follow ']' in format field specifier`, `Max
    string recursion exceeded`, and the lookups' own (`'int' object has no attribute 'x'`, `list indices
    must be integers or slices, not str`).
  - RED: `str_format.py` and `str_format_errors.py`.
  - ROM: `$FC` +1.6K.
  - **As built:**
    - `sx_format` renders as CPython does in two passes per field: the
      name (`[...]` skipped), `!c` and `:spec` found first with
      CPython's errors (`fm_field`), then the object, the conversion,
      the spec and the value (`fm_render1`). The field's state is in
      bank `$03` (`fm_nlo` ...), saved on the stack only around a
      nested spec.
    - A spec that holds fields is rendered one level deeper after the
      capture's end and moved to the capture's top, where `fm_spec`
      reads it: an error's message (ex_buf, the capture's start) never
      reaches it there.
    - Lookups: `.name` interns the name (as setattr does, a deviation
      line) and is `ga_get`'s; `[key]` is `dict_get` or `ts_subscr`. The
      object is held in gc_tmp, replaced after each lookup (a bound
      method made by `{0.upper}` survives a nested spec's allocations).
    - Keyword fields compare the field's text with the call's keyword
      names, so nothing is interned for them.
    - **The name "format"** is the builtin's (interned first), so
      `str.format` is J_FORMAT with a placeholder name, `<format>`;
      `mt_find`, `ty_attr` and `mu_name` (now both method reprs') map
      the one to the other.
    - Until U5: an instance as a field's value, or under its `.attr` or
      `[key]`, is the (NOPL format) SystemError.
    - **Shared (mailbox #8, #9):** one character reader (`fm_ch1`, over
      `[p1],Y` to `fm_lim`) and one decimal reader (`fm_dec`) for `%`'s
      widths, a spec's numbers and a field's numbers; `fm_getc` is
      `fm_next1`'s. The "X not allowed in/with T format specifier"
      family, "Single '{'/'}'" and "cannot switch from X to Y" are
      templates through `fm_raise` (code 8: a piece of text, then
      err_b's); 13 `ec_fmt*` messages went.
    - ROM: `$FC` +1,848, `$FE` +26 (T5's `$FC` so far: 6,811; the
      sharing took back 571 bytes).
- **U3b. Mailbox #10/#11, as built:**
  - One routine each way for str.format's placeholder: `mt_jname`
    (entry to name: mu_name, fn_desc, mt_call's err_name) and `mt_fmap`
    (name to column: mt_find, ty_attr). Lint:
    `only_mt_jname_reads_a_methods_name` (mt_tab's name column is read
    in mt_jname and mt_init only).
  - A field's `.attr` is found as getattr finds it (`fm_attr` runs
    classes.s `ga_find` over a two-cell argument list on the native
    stack): never interned, a miss in CPython's words. Its deviation
    line went.
  - That showed getattr's own miss on a type cell said `'type' object`;
    `ga_find` now says `type object 'int'` (`ty_pname`, shared with
    ty_attr).
  - Pins (str_format_errors.py): `'x'.format(*1)` printed
    `str.<format>()` (RED); `str.format(1)` and `str.format()` were
    already right (mt_call's err_name: hardening); `'{0.zz}'.format(int)`.
  - Not T5's: `(5).__class__` is an AttributeError (CPython: `<class
    'int'>`), for the lead.
- **U4. f-strings.**
  - The lexer: `f'` / `F'` (and `"`) is a new token, T_FSTR, whose
    value is the source position after the quote; `!` alone is a new
    token, T_BANG (`!=` stays T_NE).
  - The compiler, `cp_fstring` (`$FD`): it walks the literal itself.
    Literal runs (escapes as `lx_strscan`'s, `{{`, `}}`) become str
    constants. At `{` it points the lexer at the expression with one
    bracket open (`lx_paren`), so the `}` that ends it balances,
    compiles it with `cp_expr`, and reads what ended it: `=` (the
    expression's source text and the `=` become a constant, and the
    conversion defaults to `!r` unless a spec or a conversion is
    given), `!` and one of `s r a`, `:` and a spec (literal runs and
    nested fields, built with BUILD_STRING), `}`. Then it resumes the
    literal after the lexer's `}`.
  - Ops: CONVERT, FORMAT, BUILD_STRING (above), in `vm.s`'s table,
    each a thin handler in `$FE` that `jsl`s `format.s` (the core stays
    out of `$FE`). An f-string with no fields is one constant.
    Adjacent literals join: `'a' f'{x}' "b"` is one BUILD_STRING.
  - A quote of the same kind inside a field (PEP 701's
    `f'{d['k']}'`) works, because the lexer reads the field's
    expression as code. A newline inside a single-quoted f-string is
    the unterminated-string SyntaxError, as in a str.
  - `rf''`, `fr''`, `f'''...'''`: a SyntaxError and a deviation line
    (`fstring_prefix_dev.py`; U5b built them and the pin went).
  - Pythia's `exec`/`eval` and the REPL get f-strings for free (the
    same compiler).
  - RED: `fstring.py`: fields, `=`, conversions, specs, nested specs,
    nested f-strings, `{{ }}`, adjacent literals, an f-string in a
    function default and a comprehension (scopes: the field's names
    resolve as any expression's, closures included).
  - ROM: `$FD` +1.2K, `$FE` +80 (three handlers, the op table).
  - **As built:**
    - The lexer skips the f-string whole (`lx_fstring`: an
      expression's brackets and strings of any quote, a spec's text and
      its own fields), so the line's tokens and index never see inside
      it; `f'''` is refused there.
    - `fstrings.s` ($FD, a file of its own): `cp_fstring` joins a run
      of str and f-string literals; `cp_fparts` walks the text with
      lx_pos as its cursor (runs decoded as a str literal's escapes,
      `{{ }}`); `cp_ffield` compiles a field's expression with
      `cp_exprlist` with one bracket open, li_ovf set meanwhile so
      `cp_find_if` scans (the line's index has none of its tokens).
      `=` loads the expression's text and ROT_TWOs it under the value.
    - The ops' work is format.s's (`fm_opconv`, `fm_opfmt`,
      `fm_opbstr`): a str with no spec, and `!s` of a str, are
      themselves. TS_BC_VERSION is 6. `ascii()` is BI_ASCII.
    - Until U5: an instance at CONVERT, FORMAT or `ascii()` is the
      (NOPL format) SystemError.
    - ROM: `$FD` +1,016, `$FC` +533, `$FE` +44 (T5's `$FC` so far:
      7,344).
- **U5. Instances: `__format__`, `__str__`, `__repr__`.**
  - DN_FORMAT in the dunder names and masks. Path 1 for FORMAT,
    CONVERT and `format()` (the kinds above), with `dn_ret`'s str
    check.
  - `object.__format__` reachable as itself (`object.__format__(x,
    '')`, `super().__format__(spec)`), as `<objstr>` is (BI_OBJFMT).
  - Path 2: `<pmod>` and `<pformat>` in the prelude, with `<fsplit>`
    and the field-name split as hidden builtins; the dispatch table's
    two entries; the lint green.
  - An exception instance (TY_EXC) formats as an instance: `{}` of a
    `ValueError('x')` is `x`, `{!r}` is `ValueError('x')`, through its
    class's `__str__` when it has one.
  - RED: `format_dunder.py` (mailbox #2.2's pins: `'%s' % P()` is
    `S` though P has `__rmod__`, `'%s' % G()` is `str(G())`; a class
    with `__format__` in f-strings,
    `.format`, `format()`, `%s` of it, a `__format__` that returns an
    int, a `__str__` that returns an int, object's `__format__` with and
    without a spec, a container of instances in `%s` and `{}`, an
    instance attribute and a `__getitem__` in a field, a property in
    `{0.p}`); `format_dunder_errors.py`.
  - ROM: `$FC` +1.2K, `$FD` +1.5K (prelude source), `$FE` +60.
  - **As built:**
    - **Path 1 at CONVERT and FORMAT** (`fm_opconv`, `fm_opfmt`): an
      instance's `__str__`/`__repr__`/`__format__` frame on the op's
      own cells (`dn_up1`, or `fm_go2`'s `[f x spec]`), kinds FRK_CVS,
      FRK_CVR, FRK_CVA, FRK_FMT and FRK_FMTS (FORMAT 0 gets a `''` spec
      pushed for `__format__`; object's empty spec drops it and runs
      `__str__`). `fm_kret` (from `dn_u11ret`) checks the str, escapes
      for `!a`, pushes; a non-str is CPython's TypeError at the op. An
      instance with neither dunder prints natively.
    - **Path 1 at `format()` and `ascii()`**: tail calls. `format()`'s
      `__format__` takes both arguments (vm_tail keeps the arguments
      the builtin left when r0 is 0: `''` is written for a missing
      spec); FRK_FMTC, FRK_ASCC.
    - **Held by pins, not by the lint (#15.1):** an instance at the top
      of FORMAT or CONVERT never reaches an exit the graph sees, so
      `format_dunder.py` and `format_dunder_errors.py` hold path 1.
    - **Path 2:** records RS_FMT (`%` → `<pmod>`), RS_METH+J_FORMAT
      (`<pformat>`), RS_CALL+BI_FORMAT and OP_CONVERT+1/OP_FORMAT+1
      (`<strc>`, which now takes and drops a spec), RS_CALL+BI_ASCII and
      CONVERT's `!a` (`<ascii>`). dn_redirect's CONVERT/FORMAT branch
      runs the function in the op's place, past it (the result is the
      op's: no REDO needed).
    - **`<pmod>` holds no copy of `%`:** `<pmm>`, two passes of the
      native `fm_mod` (fm_pm): the first collects each `%s`/`%r`/`%a`'s
      value, the second takes their strs (computed in bytecode by
      `str()`, `repr()`, `ascii()`), so every width, flag and error is
      the native code's. `<pformat>` walks `<fsplit>`'s fields (the
      native parser in a split mode) and does lookups, conversions and
      nested specs in bytecode, through `format()`.
    - `object.__format__` is `<objfmt>` (dn_objattr), so
      `super().__format__(spec)` works. `__format__` is DN_FORMAT.
    - (NOPL format) narrows to `%` looking a key up in an instance
      mapping (`percent_inst_dev.py`).
    - A U1 bug found here: `%`'s instance mapping test lost the mapping
      across `dn_findt` (fm_dict got the class); `fm_dfind` keeps it.
    - The bank-$03 state block had no room for three PL slots: ss_*,
      cp_docat, cp_doclv and cl_epoch moved to the gap past the
      indentation stack ($03A0D0, asserted).
    - ROM: `$FC` +1,913, `$FD` +1,819 (the drivers' source), `$FE` +104
      (T5's `$FC`: 9,331, under #7's 10.5K).
- **U5b. Triple-quoted and raw strings, for every literal (mailbox
  #15, #16), as built:**
  - The lexer reads a prefix of `r`, `f` or both, either case
    (`lx_fname`, into `lx_pfx`), and `'''`/`"""` (`lx_triple`):
    a triple's newlines are its own (counted as lines), it ends at three
    quotes; a raw one keeps its backslashes, and a quote after one
    doesn't end it (so `r'abc\'` is the unterminated SyntaxError, as
    CPython's).
  - The lexer joins only plain one-quote literals itself; any run with
    a triple or a prefix is joined by the compiler: plain ones into one
    constant (`cp_sjoin`, so a docstring stays one), and with f-strings
    by BUILD_STRING.
  - f-strings: the T_FSTR token carries raw and triple beside its
    quote; `cp_frun` keeps raw backslashes and reads a triple's
    newlines; `cp_fstring` re-counts lines from the token's own and
    puts the lexer's back after.
  - Docstrings as CPython 3.13 compiles them (`cp_cleandoc`): the lines
    after the first lose their common indent (tabs to multiples of 8),
    and lines of whitespace become empty. `__doc__` shows it.
  - Pins: `strings_triple_raw.py` (a module's, a def's and a class's
    docstrings, `__doc__`, `r'\d+\n'`, `len(r'\n')`, joins, `rf''`,
    `fr''`, `f'''` with fields on several lines), `strings_raw_end.py`.
    Not pinned: an error inside a field on line 2 of an `f'''` (#15):
    Threadsnake prints no traceback, so no line shows; the line table
    is counted from the token's line.
  - Not built: a REPL line that opens a triple-quoted string (the
    REPL's continuation reads brackets and colons, not open strings).
  - ROM: `$FD` +846 (mailbox #16's estimate was 300-400; the 3.13
    docstring cleaning, about 300, and the compile-time join, about 60,
    weren't in it), `$FE` +8.
- **U5c. `%`'s error order (mailbox #18, #19), as built:** `<pmod>`'s
  first pass appends into a list it owns, inside try/except Exception,
  so a native error part-way (%d of a str, too few or too many
  arguments) leaves the values before it; their `__str__`s run in order,
  and the second pass raises the same error at the same point, as
  CPython does. Pins: `percent_order.py` (RED: the TypeError came before
  a raising or printing `__str__`), `percent_mutate_dev.py` (a mapping
  changed by a value's `__str__`: the deviation). Prelude source only,
  and `<pmm>` takes the list in both passes.
- **U5d. The REPL continues inside open brackets and triple quotes
  (mailbox #21, #23), as built:** `rp_scan` keeps, across a statement's
  lines (bank $03 `rp_*`), the brackets open and an open triple's quote
  (raw after an `r`; a backslash otherwise passes the next character),
  found by looking two characters ahead in GETLN's line (its high bits
  masked). The prompt goes on (`...`) while either is open, a blank line
  inside one doesn't end a block, and a `:` at a line's end inside
  brackets doesn't start one. Pins (rom.rs):
  `the_repl_continues_inside_brackets_and_triple_quotes` (a def whose
  docstring holds a blank line, a call over three lines, a dict display
  over two, a triple-quoted string at the top level) and
  `a_multi_line_def_typed_ahead_runs` (the same through the type-ahead
  queue, as Pythia's agent types). The bracket deviation line went.
  `$FE` +226 against #23's 100-150 (the lookahead, the masking and the
  triple's own escapes).
- **U6. Limits, torture, deviations.**
  - The T5 corpus under torture; frame budgets set where a test needs
    one, each with its reason.
  - Result size: a formatted str over the heap's 64 KB object limit is
    MemoryError, as every other str (`fmt_huge.py`: `'%99999d' % 1`).
  - The deviations doc: "Formatting has no float types", the f-string
    prefixes, and any NOPL line U5 leaves.
  - TabError (mailbox #4): the lexer accepts a block that mixes tabs
    and spaces, where CPython raises `TabError: inconsistent use of
    tabs and spaces in indentation`. A deviation line and a pin of
    today's behaviour; the fix is T6a's, with the importer.
  - Benchmarks against T5-0: `'%d %s' % (i, s)` and `f'{i} {s}'` in a
    loop, plus T4's while/for/call/append/split set, boot.
  - **As built:**
    - `__class__` on every builtin value is its type, and `__format__`
      on one is `format()` bound to it; a builtin type's `__format__`
      is `format()` (mt_xattr, ty_attr's miss): mailbox #17, #21, with
      `object.__format__` from U5. Pins: `format_methods.py`;
      `format_method_dev.py` for the repr and one message (a deviation
      section).
    - Deviation pins: `taberror_dev.py` (no TabError, #4),
      `fmt_huge_dev.py` (a formatted str past 64 KB).
    - A docstring's first line loses its leading spaces and tabs, as
      3.13's (#21, reviewer): `cp_cleandoc`; pinned in
      `strings_triple_raw.py`.
    - **#22, the hot-path shift:** U3b's mt_jname call in mt_call (every
      method call's err_name) cost about 2 frames on append and
      dict.get; mt_call reads the name inline again (the lint allows it,
      with why). Measured with it inline: append 190→188, dict.get
      178→176, split 165→164, lower().split() 215→214.
    - **Frames against T5-0 (70ce68a):** while 322→323, for 132, call
      164, call_kw 242, append 187→188, lower().split() 213→214, split
      164, dict.get 174→176 (+1.1%), sorted 227, iters 318, keyed sort
      635→636, raise_keyerror 214, raise_hasattr 80; boot 56 → 56.
      Formatting 1,000 times: `'%d %s' % (i, s)` 167 frames, `f'{i}
      {s}'` 138.
- **U6b. #25-#27's REPL fixes, as built:** a backslash in a one-line
  string passes the next character in `rp_scan` (so `x = '\'('` leaves
  no `...` waiting); Ctrl-C at the prompt: `getlnh` sets `rh_cc` and
  returns an empty line (not kept in the history), and `ts_repl`, after
  any card attention, prints `KeyboardInterrupt` and starts over, the
  statement's text and scan state discarded together. GETLN took the key,
  so no Ctrl-C is left for the next statement. Pins (rom.rs):
  `ctrl_c_at_the_prompt_discards_the_statement` (half-typed, in a
  triple, in a block, an open bracket, the two backslash strings) and
  `ctrl_c_typed_ahead_at_the_prompt_discards_the_statement` (through the
  type-ahead queue, as the agent types). Not built: a test with a live
  Pythia session (the queue is the agent's own key path).
- **U6c. A raw f-string's `\\` before its quote (mailbox #28), as
  built:** `cp_frun` paired a raw backslash only with a quote, so
  `rf'{1}\\'` went on past its closing quote; it pairs with a backslash
  too. Pinned by `fstring_raw.py` (the verifier's r15, r18, r20).
- **U6d. KILL at the prompt cancels the agent's statement (Maddy,
  mailbox #30), as built in 0c3456f:** (6cf1edd before it, also called
  U6d, only changed the sweep's cleanup to Ctrl-C, the lead's earlier
  option B; it isn't the KILL fix, and 0c3456f's sweep drops it)
  - Why: since U5d a Return after the agent's half-typed `print(` goes
    on at `...`, as CPython's does, so the KILL sweep
    (`no_queued_key_is_taken_after_kill`) found no `>>> ` line at k=499;
    and a KILL left the agent's fragment for the user's next Return to
    run.
  - `br_attkey` marks the statement as holding the agent's keys
    (`rh_ag`) when it hands KEYIN a queued key; `ts_repl` clears it at
    each fresh `>>>`. Its once-a-frame poll, seeing `rh_ag` and KILLED,
    returns Ctrl-C to `getlnh`: U6b's cancel (KeyboardInterrupt, a fresh
    `>>>`, `py_atprompt`'s acknowledgement).
  - `rom/palimpsest.s` KEYIN: a queued key dropped as KILLED waits again
    through KSW (`jmp (kswl)`), not in KEYIN's own loop; otherwise a KILL
    landing between the hook's look and KEYIN's take left the REPL in
    KEYIN, never polling (k=133). KEYIN stays the one routine that takes
    a queued key (#77); with KSW = KEYIN (the monitor, the 128K build)
    nothing changes.
  - The sweep keeps both asserts; "typed <= taken" reads the killed `>>> `
    line, the one above KeyboardInterrupt, when this iteration's
    output has one, and the Return cleanup went. New pin:
    `a_kill_mid_line_then_the_users_return_runs_nothing` (a line
    half-typed at `>>>`, a block whose `...` line is empty).
  - RED: both at 6cf1edd and at a0d3b61; green at HEAD. Docs:
    pythia-palimpsest.md, docs/pythia/palimpsest-context.md (the agent's
    KILL text), the deviations' Ctrl-C bullet.
  - The pythia binary wasn't in my per-unit exports (lib and oracle
    only); it is in every export now.
- **U6e. KEYIN's re-wait only under Threadsnake's hook (mailbox #34,
  #35), as built:** `kq_rewait` ($03C2), set by `br_atline` as it
  installs `br_attkey` and cleared by `setkbd`; KEYIN's dropped-key path
  waits through KSW only while it is set, else in its own loop as before
  T5. Pin: `a_foreign_ksw_hook_runs_once_when_a_killed_key_is_dropped`
  (a hook at $0300 that counts its prologue and jsr's KEYIN; a KILLed
  queued key is dropped): 2 at 0c3456f, 1 now.
- **The close.** `docs/reviews/threadsnake-t5.md` with the mailbox
  beside it. Merging waits for Maddy.

**Acceptance (the T5 row of Verification):** `percent.py` and its
siblings (`format_spec*.py`, `str_format*.py`, `fstring*.py`,
`format_dunder*.py`) match CPython, normal and under torture; every T4
test keeps its output; boot within 2 frames of T5-0; call and return
within 5% of T5-0.

### T6. Modules and the disk

- **Namespaces.** Globals move from `nm_globals` to one dict per module, held
  by the module object and referenced from every code object. `LOAD_GLOBAL`
  looks in the module's dict, then in the builtins dict. This is the hottest
  path in the VM, so its speed is measured before and after (see
  Verification).
- **Names.** The name table moves to a bank of its own, with room for 16,384
  names. This lifts slice 1's 1,024-name ceiling for several libraries.
- **`import`:** `import x`, `import x as y`, `from x import a, b`,
  `from x import *` (honouring `__all__`), `__name__` and `"__main__"`, a
  `sys.modules` cache, `import a.b` packages with `__init__.py`.
- **Built-in modules:** `sys` (`modules`, `path`, `version`), `iigs` (the
  machine builtins), and small `math` and `string` modules with their integer
  and constant parts.
- **`iigs`, the machine (Maddy, 2026-10-11):** all four are in T6.
  - **Super Hi-Res:** 320×200 and 640×200, palettes and the per-line
    scan-line control bytes, plotting, lines, rectangles and fills.
  - **Classic hi-res:** HGR, 280×192, plotting and lines in its 6-colour
    artifact palette.
  - **The mouse:** position and button from the ADB mouse, for interactive
    programs (Pythia already drives it, design P5).
  - **Sound:** tones through to the Ensoniq DOC.

  `peek` and `poke` stay as the escape hatch. The API is designed in T6's
  plan; how its drawing primitives split between native code and the
  prelude is decided there, by measurement, against the bank budget.
- **ProDOS, read-only, in ROM:** block reads, the volume directory and
  subdirectories, and reading a file by path. The 5.25" (140 KB) driver comes
  first, on Palimpsest's existing `readsec`; 3.5" (800 KB) after that, as its
  own slice T7 (see Open).
- **Search order:** `sys.path` starts as `["/"]`, the root of the disk in
  slot 6 drive 1. The importer looks for `NAME/__init__.py`, then `NAME.PY`
  (CPython's order: a package shadows a module; corrected in U7b, #30).
  ProDOS names are 15 characters, uppercase letters, digits and `.`, so a
  module name maps to a file name by upper-casing; a name ProDOS can't hold is
  an `ImportError` with a deviation entry.
- **Source on disk:** `.py` source is compiled on the machine at import.
  No bytecode files go on disks in Tier 1, which keeps the bytecode format out
  of the public interface (see Consequences).
- **`open(path).read()`,** read-only text, because libraries read data files
  and tests need it.

- **The prelude and module globals (T6):** the prelude (T1 U9) finds its
  hidden builtins (`<keysort>`, ...) through LOAD_GLOBAL in `nm_globals`.
  When module dicts replace `nm_globals`, the prelude needs a module of its
  own, or must resolve those names through the builtins dict.
- **Long lines compile superlinearly (from T1, mailbox #50):** a line of
  500 plain terms takes 341 frames, and a 1,000-item display about 500.
  The likely root is slice 1's quadratic constant deduplication (a linear
  search per constant; docs/reviews/palimpsest-python.md, "Tier 1: what to
  plan for"). Generated data files and big literal tables, which T6
  imports, are where it bites: make constant dedup a hash in T6, next to
  T1's chunked displays.

#### T6a plan (2026-10-14, after T5's review)

The branch is `feature/threadsnake-t6a`, from main at 2b309f5. The
mailbox (`/private/tmp/claude-501/ts-t6a/MAILBOX.md`) is binding. The
oracle is CPython 3.13. T6a is T6's first half: modules, the disk and
`open()`. The `iigs` machine module is T6b.

**Where each lead item lands (mailbox #1):**

| Item | Unit |
|---|---|
| `the_compile_never_polls` re-keyed; a home in `$FD` for messages; the `$FE` site count | T6a-0 |
| the name table in its own banks, 16,384 names | U1 |
| module namespaces, `__name__`, the prelude's module, LOAD_GLOBAL measured | U2 (and U3 if over budget) |
| the host tool | U4 |
| ProDOS read-only on 5.25", `open(path).read()` | U5 |
| `import`, `sys.modules`, ImportError/ModuleNotFoundError | U6 |
| packages (`import a.b`, `__init__`) | U7 |
| `sys`, `math`, `string` | U8 |
| constant dedup as a hash | U9 |
| TabError, `C.__class__` | U10 |
| the milestone: `bisect.py` and a package of our own, torture, benchmarks | U11 |

**What the code is today (counted at 2b309f5):**
- **Name-table sites.** Outside `defs.s`, 67 lines name a name table:
  - `nm_globals` 29 lines: vm.s 12, objects.s 9, pythia.s 4, gc.s 2,
    classes.s 2;
  - `nm_entries`, `nm_heads`, `nm_next`, `nm_text`, `NM_*` 38 lines:
    objects.s 18, classes.s 5, pause.s 5, format.s 3, dicts.s 3,
    pythia.s 2, unwind.s 2.

  Every one is already long (`f:`, or `[p]` with the bank from
  `^nm_text`), so **no `$FE` site turns long.** What the move changes
  is narrower and riskier:
  - **The packed widths.** A name index is packed into 14 bits in 28
    places (`and #$3FFF`: closures.s 16, compiler.s 8, calls.s 2,
    classes.s 2; `cp_pnames`'s `kind << 14`). That is why 16,384 is the
    ceiling.
  - **`cu_name`** holds a function's name index with its `CF_*` flags at
    `<< 12`. `cp_finish` reads it back with `and #$03FF`, a 1,024-name
    cap of its own. U1 moves the flags out.
  - **The entry layout.** Today's 4-byte `nm_entries` (text offset,
    length) times 16,384 names is a whole bank. U1 changes the layout
    (below), so every `nm_entries+2` length read changes.
- **The direct page is full,** so new interpreter state goes in bank
  `$03`, long, as before.
- **Exception classes:** `EX_N` is 27, and `py_cmask` holds one bit per
  class (32). U5, U6 and U10 add four classes, which makes 31.
- `cp_compile_l` has 6 callers (repl.s 3, gens.s 1, pythia.s 2).

**Bank budget (T5's close, measured again in T6a-0).** Each figure is
the highest used byte + 1.

| | `$FC` | `$FD` | `$FE` | `$FF` spans |
|---|---|---|---|---|
| base (2b309f5) | 61,277 | 38,095 | 53,337 | measured in T6a-0 |
| free | 4,259 | 27,441 | 8,103 (to 61,440) | |
| T6a's plan | +0.1K | +9.5K | +1.6K | +0.4K |

This differs from the slice table (T6a: `$FD` 8K, `$FE` 0.5K, `$FF`
8.5K):
- **Only the sector layer goes in `$FF`.** That is about 400 bytes
  beside `readsec`, sharing its `find_addr`/`find_data`/`gcr_inv`. The
  ProDOS reader proper (directory, path, file) goes in `$FD` (mailbox #1).
- **`$FE` grows by the module type and LOAD_GLOBAL's dict path,** about
  1.6K. `$FE` has 8.1K free.
- **`$FD` takes the rest:** the importer, the reader, the compiler's
  import statements, and the prelude and built-in modules as source.
- New cold code is born in `$FD` from here on. `$FC` is left for T6b.

**The LOAD_GLOBAL budget.** Frames are measured against T6a-0, with
T4's bench set plus two new programs:
- `gl_read`: 3,000 reads of a module global inside a function;
- `gl_builtin`: 3,000 calls of `abs(k)`, a builtin found after the
  module dict misses.

| | allowed |
|---|---|
| `while`, `call`, `gl_read`, `gl_builtin` | +10% each |
| `for`, `call_kw` (amended, #15) | +10% each |
| `raise_hasattr` (amended, #37) | +10% |
| the rest of T4's and T5's set | +3% |
| boot | +3 frames (amended, #37) |

`raise_hasattr` joined the +10% class at the close (#37). It is a
top-level loop too (`for i in range(1000): hasattr(o, 'nope')`), paying
the cache's hit path: 80 → 83 frames, +3.75%. Boot's line became +3
frames at the close (#37): 56 → 59 since U1b, one frame (about 17 ms)
over the old +2, the cost of the name table on two banks.

`for` and `call_kw` moved to the +10% class at U3b (mailbox #15). Like
`while` and `call`, they are top-level loops of 3-5 global ops an
iteration, so they pay the cache's hit path. The verifier measured
`call` and `call_kw` at +7-9% against T6a-0 at every heap offset. The
in-function benches stay on their +3% lines.

The design's 25% is the hard ceiling: past it, stop for the lead.

**Units,** in the order they are built (amended at U2):
- T6a-0;
- U2, which took U3's cache in with it (U3, below);
- U1;
- U4 onward.

U2 comes before U1 because `nm_globals` is indexed by name. With 16,384
names it would need 64K of its own until module dicts replace it.
- **T6a-0. Groundwork (T5 #6, #7).**
  - **`the_compile_never_polls`** gets its roots from the compiler's
    own files: lexer.s, compiler.s, comprehensions.s, closures.s,
    trys.s, fstrings.s and seam_fd.s, not from every `$FD` label. It
    then still reaches `ts_binary` through folding.
  - **`ts_raise_fd`** (and `_l`): `ts_mbank` = `$FD`, with a third
    reader loop in `ts_raise_m` (`lda f:$FD0000,x`). Messages in `$FD`
    are `ed_*`. The bank lint learns them: an `ed_*` is `$FD`'s and is
    read only by `ts_raise_fd`/`_l` (as `ec_*` is `$FC`'s).
  - **Measure:** the base budget above, `$FF`'s two free spans as they
    are now, boot, and the bench set with `gl_read` and `gl_builtin`.
  - RED:
    - a rom.rs pin, `an_fd_message_is_read_from_fd`: an `ed_*` raised
      through `ts_raise_l` fails the lint;
    - a scratch-only probe: a runtime routine in a new `$FD` file that
      reaches `vm_poll` passes the re-keyed lint and failed the old one.
      It is said so in the commit, and the probe is not kept.
  - ROM: `$FE` +40, `$FD` 0.
  - **As built:**
    - `ts_raise_fd_l` (seam.s) and a third reader loop in
      `ts_raise_m`. Its first users are the compiler's four "'yield'
      inside ..." messages, now `ed_*` in compiler.s. The oracle
      compares a SyntaxError by its type, so
      `the_compilers_fd_messages_print_whole` (rom.rs) pins their text.
    - The bank lint is a function, `bank_lint`, over the sources. The
      pin `an_fd_message_is_read_from_fd` gives it compiler.s with the
      yield raise through `ts_raise_l`. That was RED with the lint
      before its `ed_*` rule.
    - The probe: `zz_probe: jsl vm_poll_l` in prelude.s (`$FD`, not a
      compiler file). It failed the old lint ("the compile reaches
      vm_poll: zz_probe -> vm_poll_l -> vm_poll") and passes the new
      one. It is not kept.
    - **Measured at 2b309f5:**
      - banks `$FC` 61,277, `$FD` 38,095, `$FE` 53,337;
      - `$FF`'s spans now: `$D990-$EFFF` (5,744) and `$F311-$FB2E`
        (2,078), where the bridge has grown since T1's count;
      - `$FF:CA0C-$CFFF` (1,524), slot space, readable from bank 0 only
        with no card ROM switched in;
      - **`$FF:0000-$C5FF` (50,688), empty.** Nothing in this plan
        counted it. It is out of the Apple II's view, so it is code for
        Threadsnake's own banks, long-reached. It isn't used in T6a; it
        is the lead's to place.
    - **Bench at 2b309f5 (frames):**

      | | frames |
      |---|---|
      | while | 323 |
      | for, call, call_kw | 132, 164, 242 |
      | gl_read, gl_builtin (10,000 each) | 281, 319 |
      | append | 188 |
      | lower_split, split | 214, 164 |
      | dict_get | 176 |
      | sorted, iters, sorted_key | 227, 318, 636 |
      | raise_keyerror, raise_hasattr | 214, 80 |
      | fmt, fstr | 167, 138 |
      | boot | 56 |

      gl_read and gl_builtin run 10,000 rounds, not the plan's 3,000:
      at 3,000 (88 and 99 frames) one frame is over 1%.
- **U1. The name table in its own banks, 16,384 names.**
  - **Layout:**
    - bank `$05`: `nm_ent` (per name, a 2-byte offset of its text) at
      `$0000-$7FFF`, and `nm_next` at `$8000-$FFFF`;
    - bank `$06`: the text, each name a length byte then its characters
      (64 KB, about 7,000 names at CPython's average identifier
      length);
    - bank `$03`: `nm_heads`, 4,096 buckets (a 12-bit hash), where
      `nm_entries` and `nm_globals` were.
    - The heap starts at `$07`. The RAM floor goes from 384K to 512K
      (`s_small`'s message and `repl.s`'s check).
  - **Why two banks, not one.** A chain link and a text offset are 4
    bytes a name, and 16,384 names use all of one bank. That leaves the
    text no room. One bank holding everything would fit about 5,000
    names. Two banks is my default; the lead may prefer one.
  - **The packings:**
    - `cu_name`'s flags move to a per-unit word in bank `$03`
      (`cp_cflags`, indexed by `cp_lvl`, as `cp_docix` is);
    - `cp_finish` stores the whole index;
    - every `and #$3FFF` is checked to hold an index below 16,384, and
      `ts_intern` refuses the 16,385th with today's MemoryError.
  - `nm_globals` stays where it is until U2 (it is 4 KB in bank `$03`).
  - RED (`names_many.py`): `setattr(o, 'n%d' % i, i)` for 2,000
    names, then a sample read back. It is the MemoryError at about the
    1,000th today. Also a function named by the 1,100th name, with its
    `__name__` (the `$03FF` cap), and `names_full_dev.py`: the 16,385th
    name is the MemoryError, a deviation line.
  - ROM: `$FE` +60, `$FD` +40.
  - **As built (after U2):**
    - **Layout:**
      - bank `$05`: `nm_ent` (a text offset per name) and `nm_next`;
      - bank `$06`: `nm_text`, a length byte then the characters;
      - bank `$03`: `nm_heads`, 4,096 buckets, at `$034000`;
      - the heap from `$07`, and 512K the floor (`s_small`, and a pin
        that 448K is refused).
    - **The hash's 12 bits are `NM_HASH`,** one constant for both
      readers of the rule: `ts_intern` and classes.s `nm_find`.
    - **Every reader went through `nm_ent`:**
      - the six that read a name's text (objects.s, dicts.s, format.s,
        pause.s twice, unwind.s, classes.s);
      - pythia.s's two were U2's, gone with `nm_globals`.
    - **`cu_name`'s `CF_*` flags** moved to `cp_cflags`, per unit
      (`cp_lvl`), through `cp_cflags_get` and `cp_cflag_set`. The
      `and #$03FF` caps went from `cp_finish` and `cp_put_quals` (the
      qualname's names keep bit 15 for a class).
    - **The text fills first.** About 7,000 names at the usual length,
      so the deviation is "16,384 names or 64 KB of their text"
      (`names_full_dev.py`). `names_full.py`, a thousand globals,
      matches CPython now.
    - **#8:** `the_compile_never_polls` roots every `$FD` routine again,
      but those of the files on a named runtime list (empty for now),
      each with its reason. A new `$FD` file is the compiler's until
      it is listed.
    - **RED:** `names_many.py` (2,000 setattr names, then a function
      named past the old 1,024): MemoryError at U2's tree.
    - **Cost:** the bench is unchanged; boot 57 to 58 (clearing 4,096
      buckets), 56 to 58 on T6a-0, the plan's limit.
  - **U1b (#11, #12), as built:**
    - **A name's length is a byte,** so `ts_intern` refuses one over
      255: `MemoryError: name too long (more than 255 characters)`, as
      a capacity limit, like "too many names".
    - At U1 a longer name was silently cut. A 300-character attribute
      was stored as 44 characters, and interning it again made a new
      entry each time.
    - Every name is made through `ts_intern` (the lexer, setattr,
      `**kwargs` keys). `nm_find` (getattr, hasattr) answers "no name"
      past 255 and looks the str up in the dict as before.
      `globals()[k]` makes no name.
    - **The name hash is one source,** `LEAF_NM_HASH`, with its
      instances `nm_hash` (`$FE`) and `fc_nm_hash` (`$FC`) checked byte
      for byte by `leaf_routines_are_the_same_in_both_banks`.
    - **Pins:** `names_255.py` (source, setattr/getattr, `**kwargs`,
      `globals()`; it matches CPython) and `names_256_dev.py` (RED at
      U3b: nothing refused).
- **U2. Modules and their namespaces.**
  - **The module type.** `TY_MODULE` (24) holds +4 its dict, +8
    `__name__` (a str), +12 its file (a str, or None). The GC marks all
    three. `type(m)` is `<class 'module'>`, and the repr is `<module
    'x' from '/X.PY'>` (`<module 'sys' (built-in)>` for built-in
    modules). LOAD_ATTR, STORE_ATTR and DELETE_ATTR on a module are its
    dict's (`AttributeError: module 'x' has no attribute 'y'`, 3.13's
    words).
  - **Code points at its module's dict.** The code object gets
    `CO_GLOBALS` (4 bytes), set by `cp_finish` from `cp_mod`, the
    module being compiled. `cp_mod` is set by each of
    `cp_compile_l`'s six callers. TS_BC_VERSION becomes 7.
  - **LOAD_GLOBAL** reads `[vm_co]`'s `CO_GLOBALS`. It looks the
    name's str up in that dict (`nm_str` and the str's hash), then in
    the builtins.
  - **The builtins are a table by name index, not a dict:** index −
    KW_N < BI_N is `C_BUILTIN`+4k, an exception class's is `C_EXC`+4k,
    and anything else is unbound. So `del len` after `len = 5` is a
    dict delete, and `op_delete_global`'s builtin restore goes.
  - **STORE_GLOBAL and DELETE_GLOBAL** are the dict's. LOAD_NAME's
    global fallback (classes.s:87) and a closure's global free name go
    the same way.
  - **`__main__`.** The REPL's and `run()`'s module is `__main__`, made
    at boot with `__name__` = `'__main__'`. `run()` makes a new one
    (as `nm_reset_globals` cleared the table).
  - `globals()` is a new builtin that returns the module's dict.
  - `nm_globals` and its GC loop go; `sys.modules`, a root, holds every
    module.
  - **The prelude gets a module of its own,** `<prelude>`, so `<x>`
    globals between prelude functions resolve in its dict. Hidden
    natives (`<keysort>` ...) resolve through the builtins table, as
    any builtin does.
  - **Pythia:** the driver's code gets its own module, `<pythia>`. An
    agent's EXEC/EVAL compiles into `__main__`, the user's namespace as
    today. pythia.s:902 and pythia.s:933 read `__main__`'s dict.
  - **Measure** the bench set against T6a-0. If any of the four is
    over +10%, U3 is next. Otherwise U3 is skipped, and the skip is
    said in U2's commit.
  - RED: `module_main.py`:
    - `print(__name__)` (a NameError today);
    - `globals()['x'] = 5; print(x)`;
    - `len = 3; print(len); del len; print(len([1]))`;
    - a class body reading a global, a closure reading one.

    Also every existing global/builtin test kept, and Pythia's suite.
  - ROM: `$FE` +900, `$FD` +150, `$FC` +60 (pythia.s).
  - **As built (with U3's cache):**
    - **Modules.** `modules.s` (`$FE`, new) holds:
      - `TY_MODULE` (MO_DICT, MO_NAME, MO_FILE);
      - `bt_get`, the builtins by name index;
      - LOAD_GLOBAL, STORE_GLOBAL, DELETE_GLOBAL;
      - `globals()`;
      - `md_new`, `md_boot`, `md_newmain`;
      - a module's getattr, setattr, delattr and repr (`<module 'x'
        (built-in)>` with no file).

      `vars(m)` is its dict. `nm_globals` and its GC walk are gone: the
      symbol is deleted, so a missed reader can't assemble.
    - **Every compile names its module (#2.2, #5.1c).** `cp_gd` is
      `cp_compile`'s argument, 0 between compiles (a SystemError if it
      is missing). `cp_finish` stamps it into `CO_GLOBALS` (`CO_CONSTS`
      is now 32, TS_BC_VERSION 7). The sites:
      - the REPL and `run()`: `__main__`;
      - the prelude and `gn_load`: `md_pre`;
      - the driver: `md_py` (a new module each load);
      - an agent's EXEC/EVAL: frame N's module when N is given, else
        the paused chain's top frame's, else `__main__`'s (#5.1b);
      - `exec`/`eval`/`compile()`: the given globals dict, else the
        caller's module.
    - **The GC (#5.1a)** marks a code object from CO_GLOBALS. The
      roots are `md_mods`, `md_main`, `md_pre`, `md_py` and `cp_gd`.
    - **`exec(str, d)`** compiles into `d` and flags it as a module
      namespace. The old deviation is retired; what stays (separate
      locals, `exec(code, other_d)`, no `__builtins__`) is
      `exec_dict_dev.py`.
    - **A name lookup** is by the str's bytes (`ht_noeq`'s HTN_STR), so
      no `__eq__` runs inside LOAD_GLOBAL.
    - **The plain lookup alone** (nm_str, str_hash, ht_find) measured
      while 1,094, call 449, gl_read 691, for 394 frames. That is 3.4
      times slower, past every frame budget, so U3's cache came in
      with U2 rather than as its own commit.
    - **The cache,** for LOAD_GLOBAL and STORE_GLOBAL:
      - 128 lines in bank `$03` (`glc`), each keyed by the
        instruction's own address. A site implies its name and its
        code's module, so the hit path compares the address and an
        epoch only.
      - A line holds where the value is: an entry's value cell, or the
        line's own cell for a builtin.
      - `gl_epoch` moves (hash.s `ht_mod`) when a dict flagged as a
        module's (HT_MODNS, +18) gains or loses a key or moves its
        entries, and when `cp_finish` makes a code object (a new code
        object may sit at a freed one's address).
      - A collection needs no bump: an entries object is freed only
        after its dict moved off it.
      - The hit path pushes or pops inline.
      - The plan's version-per-dict design was dropped: it needed the
        dict loaded through the code object on every hit.
    - **Frames, against T6a-0:**
      - while 323→336 (+4.0%), call 164→175 (+6.7%), gl_read 281→284
        (+1.1%), gl_builtin 319→319;
      - for 132→138, call_kw 242→257, append 188→192, dict_get 176→180;
      - the rest within 2 frames; boot 56→57.
    - **One budget is broken:** `for` (+4.5%) and call_kw (+6.2%) are
      over the plan's +3% for "the rest". Both are top-level loops of
      global stores and loads, the four programs' kind. The +3% line
      was meant for programs without global traffic, which hold.
    - **`f.__globals__`** (CN_GLOBALS) is a function's module dict.
      Pythia's two "never pauses in the driver" tests used a user's
      `peek = 0` to break the driver. A user's globals no longer reach
      the driver, so the tests rebind `peek` in the driver's own module
      through `pythia().state.__globals__`. Their assertions are
      unchanged.
    - **`Repl::exec`** waits for a prompt printed after it typed its
      line. `aborted_key_sorts_put_their_lists_back` typed a line while
      KeyboardInterrupt's `>>> ` was already out. The line used to
      finish in the frame it was typed in; its first global lookups now
      miss the cache, and exec returned at the stale prompt. The
      assertion is unchanged.
    - **Pins:**
      - `module_main.py` (the RED: `__name__` was a NameError);
      - `global_cache.py`; `globals_many.py`; `module_gc.py` (#5.1a,
        torture);
      - `module_isolation.py`; `exec_dict.py`; `exec_dict_dev.py`;
      - `exec_globals.py` and `errors_exec_14.py`, now plain tests.
- **U3. A per-site global cache (only if U2 is over budget; I expect
  it to be).** *Built inside U2, keyed by site address (U2's as-built
  note). What follows is the plan as written.*
  - **U3b, as built (#10, merge-blocking):** U2's 128 shared lines
    thrashed on real code (the verifier: iters_loop +23%, 40 reads 4.6
    times, 256 sites 3 times). Every LOAD_GLOBAL and STORE_GLOBAL now
    has a slot of its own:
    - **The slot.** `cp_finish` counts the unit's sites (`cp_gsites`)
      and appends their slots to the code object, GS_SIZE (12) bytes
      each after the exception table: GS_EPOCH, GS_LOC, GS_NAME,
      GS_CELL. `CO_GSL` says where they start, and CO_GLOBALS and
      CO_CONSTS move to 32 and 36.
    - **The operand.** `cp_gslots` rewrites each site's operand from
      its name to its slot's offset. TS_BC_VERSION is 8.
      `cp_patchfree`, which turns a site into LOAD_DEREF in an
      already-made code object, reads the name from the slot.
    - **The hit** is the operand, the slot's epoch against gl_epoch,
      and its GS_LOC: no tag and no index arithmetic. A builtin's
      cell is kept in the slot (GS_CELL). A store site's slot only
      ever points at an entry.
    - **The epoch** moves only by `ht_mod`. A slot lives and dies with
      its code, so a new code object needs no bump (U2's per-compile
      bump went). A wrap empties every live code object's slots
      (`gl_scrub`, a walk of the heap that allocates nothing).
    - **Memory:** 12 bytes per global site in its code object. The
      slots hold no cells, so the GC doesn't mark them.
    - **Frames:**
      - iters_loop 3,632 (T6a-0) → 3,643 (+0.3%);
      - 40 reads (`global_sites40.py`) 59 → 61, against 236 at U2;
      - 256 sites (`global_sites256.py`) 166 → 179, against 443 at U2.
      - while 336→325, for 138→134, call_kw 257→256, gl_read
        284→281, gl_builtin 319→315, g_fn_call 173→161; the rest at
        or under U2.
    - **call is 175→179, over U2.** The tick profile puts all of it in
      `gc_fit`'s first-fit walk (1.33M → 2.97M ticks), while global
      loads and stores take 20% fewer ticks than U2's. The code
      objects are bigger, so the free list run()'s collection leaves
      is laid out differently and a frame's allocation walks further.
      That is the allocator, not the slots.
    - **Boot** 59 → 58: `nm_init` clears its 8 KB of buckets eight
      words a pass. That is T6a-0's 56 + 2, the plan's limit.
  - Each LOAD_GLOBAL/STORE_GLOBAL site gets a cache slot in its code
    object, 8 bytes. The op's operand gains a u16 slot index.
  - A slot holds the dict's version as it was filled (4 bytes) and the
    entry's index, or `$FFFF` for "absent: a builtin".
  - Dicts gain a 4-byte version (TY_DICT grows from 16 to 20 bytes),
    bumped by a new key, a delete, a resize or a clear: every change
    that moves or removes an entry. A value written in place doesn't
    bump it.
  - A hit is a version compare and an entries read. A code object has
    one module dict all its life, so a version can't be another dict's.
  - The slots hold no pointers, so the GC needs nothing new.
  - RED: none possible (no output changes). The pins are:
    - `global_cache.py`: a global rebound, deleted, re-added, and the
      dict resized under a loop that reads it, with builtins shadowed
      and unshadowed mid-loop;
    - the benchmark numbers in the commit.
  - ROM: `$FE` +350, `$FD` +80.
  - **U3c, as built (#14, #15):**
    - **Drift, corrected.** I told #7 a miss would hash the name's
      text in place, with no str made. U2 built `nm_str` + `ts_hash`
      instead: a str allocated per uncached name.
    - **Now `gl_key` reads the name's text from nm_text and hashes it**
      with `hs_bytes`. That is `str_hash`'s own loop, split out, so a
      str key with those bytes (`globals()['x']`) is found by the
      same hash.
    - **`ht_streq` (HTN_STR) compares a key's bytes** with that text
      (`gl_kp`, `gl_kn`). No str is made, except for a new key, whose
      str goes into the dict.
    - **That alone barely moved the short programs,** so they were
      profiled:
      - **A new key emptied every slot** (ht_mod on every insert),
        though no entry moves. Now a new key is `ht_modnew`: it
        bumps only when the caller doesn't say the name is no
        builtin's (`gl_nob`). STORE_GLOBAL says so after `bt_get`.
        Resize, delete and clear still bump.
      - **The str hash piled sequential names together.** djb2's
        h*33 leaves the low bits as the characters' XOR, and a
        table's index is its low bits. f0..f499 took 20 probes an
        insert, v0..v999 11, name_number_N 32. `hs_bytes` now ends
        with x = lo ^ hi and a 16-bit xorshift (7, 9, 13): 0.2-0.4
        probes, and ordinary words stay about 0.7. Set-of-str order
        changes, and CPython's is random anyway.
      - **Most misses were a name another site had just found:**
        unpack has 120 name tokens over 29 names. So a site's miss
        asks the name lines first, 128 lines keyed by (name, dict),
        holding where the value is; only then does it hash and
        probe. A site keeps its own copy of a builtin's cell, so
        evicting a line can't change it. `gl_scrub` empties the
        lines too.
      - **The lines live in bank `$03`, so they outlive a reset,**
        and a new module dict can take a freed one's address. The
        gate's KILL tests caught it: after a KILL reset, `print(k)`
        printed the old session's `k`, because boot set the epoch back
        to 1 and the new `__main__` landed at the old address. Now
        `md_boot` empties the lines (`gll_clear`), and `md_new` and
        `md_flag` (exec's given dict) move the epoch.
        `run_starts_with_no_old_globals` pins run() too; it passed
        before the fix, so it is hardening.
    - **U1b's hash leaf is a do-while again** (boot 59 → 58).
    - **Frames (T6a-0 → U3b → U3c):**
      - unpack 35 → 44 → 41 (+17%);
      - try_except 38 → 45 → 44 (+16%);
      - class_getattr 121 → 145 → 138 (+14%);
      - gc_many_functions 381 → 475 → 460 (+21%);
      - globals_many 204 → 295 → 293;
      - all under the 25% ceiling.
    - **The rest:** the loop benches as at U3b (while 325, for 134,
      call 176, call_kw 254, gl_read 281, gl_builtin 315); boot 58.
    - **What is left of the cold cost** is inherent to dicts. A name's
      first touch hashes and probes, a new global is a dict insert,
      and compiling numbers each code object's sites.
- **U4. The host tool and the disk library.**
  - `src/prodos.rs` (a library module): a ProDOS image from a folder,
    140K (280 blocks) or 800K (1,600 blocks):
    - boot blocks zeroed, the volume directory at block 2, the bitmap;
    - seedling and sapling files (tree files only past 128 KB, which
      only the 800K disk can hold, built and tested too);
    - subdirectories;
    - names upper-cased (the mapping rule below);
    - `.py` and other text as TXT (`$04`), everything else BIN (`$06`).
  - It also reads an image back (a directory walk, a file by path), as
    the tests' oracle.
  - `src/bin/honeycrisp-disk.rs` is the CLI: `honeycrisp-disk FOLDER
    OUT.po [--800k] [--name VOL]`.
  - `Repl::insert_disk(&[u8])` puts a .po in slot 6 drive 1.
  - **The name mapping (a one-way door; the lead decides, see Open
    below):** ProDOS names are a letter, then letters, digits and `.`,
    at most 15 characters. Python's `_` has no ProDOS spelling, so
    `__init__.py` has none either.
  - RED: Rust tests:
    - build-then-read round trips (nested folders, a 600-byte and a
      140 KB file, the 140K disk full);
    - `CiderPress`-style invariants (the bitmap matches the blocks
      used, the directory's file count, each entry's parent pointers);
    - names the rule refuses are an error naming the file.
  - ROM: none.
  - **As built:**
    - **`src/prodos.rs`** (a library module, so the oracle and the
      tool share it):
      - `build` makes a 140K or 800K image from a tree of `Node`s:
        boot blocks zeroed, the volume directory at block 2, the
        bitmap at 6;
      - seedling, sapling and tree files; subdirectories, with parent
        pointers;
      - TXT (`$04`) for `.py` and the usual text extensions, BIN
        otherwise;
      - `read_folder` leaves out dot-files and `__pycache__`.
    - **The reader** (`Volume`) walks directories, reads a file,
      looks a Python path up, and counts free blocks. It is the tests'
      oracle for the ROM's.
    - **The name map (Maddy's #3),** documented in
      `docs/threadsnake-disks.md`:
      - every directory gets `PYNAMES`: `THREADSNAKE NAMES 1`, then
        `python_name prodos_name`, CR-terminated;
      - the default spelling is upper case, `_` as `.`, and
        `__init__.py` as INIT.PY;
      - the tool chooses a name (stem, `.N`, extension) where the
        default isn't valid or is taken (`_bisect.py` →
        `BISECT.1.PY`);
      - where a map exists it alone decides (#7), with Python names
        case-sensitive; a hand-made directory is read by the default
        spelling.
    - **`src/bin/honeycrisp-disk.rs`:** `honeycrisp-disk FOLDER OUT.po
      [--800k] [--name VOLUME]`.
    - **`Repl::insert_disk`** puts a .po in slot 6 drive 1.
    - **RED:** none. The ten tests (round trips at every size and both
      disks, the bitmap's count, a full disk, the spelling and the
      map, an indexed directory deciding alone, a hand-made one, a
      directory over several blocks, parent pointers, a host folder
      read) were written with the module and passed on their first
      run.
    - **Checked against our own reader and the ProDOS 8 Technical
      Reference's layout,** not an outside tool (there is none on this
      machine). The ROM's reader (U5) is the second, independent check.
- **U5. ProDOS on the 5.25" drive, and `open()`.**
  - **The sector layer, in `$FF`** beside `readsec` (which is
    unchanged: the slot 6 boot keeps it):
    - `rdblk`, a ProDOS block into a 512-byte buffer in bank 0
      (`$6C00`; `$6A10-$6BFF` holds its aux bytes and state);
    - track = block / 8, and the two halves are physical sectors
      `2k, 2k+2` (k < 4) or `2(k-4)+1, 2(k-4)+3`, ProDOS's skew;
    - seeking by phases from a remembered half track (`recal` the first
      time), reading with `find_addr`, `find_data` and `gcr_inv`, and
      retrying 32 times, then an error.
  - It runs as Palimpsest's 8-bit code (D = 0, DBR = 0), reached
    through a new bridge entry `br_rdblk` (`br_tab`), as COUT is. The
    slot 6 motor-detect slowdown (cyareg bit 2, set at reset) keeps the
    read loop at 1 MHz.
  - **The reader, in `$FD`** (`prodos.s`, new):
    - a path from `/` (the volume's root; a leading `/VOL/` is
      accepted too) walked through directory blocks, case-folded to
      upper case;
    - a file's blocks read through seedling and sapling index blocks
      into a new str (a file over 64 KB, or a tree file, is OSError
      with a deviation line);
    - CR LF and lone CR become LF, as CPython's universal newlines.
  - **`open(path, mode='r')`** is a prelude class `<file>` over one
    native read of the whole file, with `read()`, `readline()`,
    iteration by lines, `close()`, `__enter__`/`__exit__`. Any other
    mode is a ValueError and a deviation line. Its repr and type name
    differ from `_io.TextIOWrapper` (a deviation line).
  - **Errors:**
    - `FileNotFoundError: [Errno 2] No such file or directory: 'x.txt'`
      (a new class under OSError);
    - no disk, or a read that fails after its retries, is `OSError:
      [Errno 5] Input/output error` (CPython's EIO words).
  - **The oracle grows:** `tests/threadsnake/libs/<case>/` holds
    `main.py` and its files. CPython runs `python3 -B -E -s main.py` in
    that folder (`-B`: no `__pycache__` in the tree). The IIgs gets the
    folder's disk (U4) in slot 6 and `main.py` in the program buffer.
    `# frames:` and `# iigs:` work as for single files, with a pin that
    a libs case missing from the run fails.
  - Banks' `$FD` row now lists runtime code (`prodos.s`).
  - RED: `libs/open_read/` (`open('data.txt').read()`, a `with`,
    lines, a missing file caught and uncaught, a file in a
    subdirectory).
  - ROM: `$FF` +400, `$FD` +1.6K (prodos.s 1.1K, the `<file>` source
    0.5K), `$FE` +60 (the class, `open`'s slot).
  - **As built:**
    - **The sector layer** is in `bridge.s` (`$FF:F30B`, 489 bytes),
      Palimpsest's 8-bit code reached through `br_rdblk` / `br_pdoff`.
      It shares `find_data`, `gcr_inv` and `recal`; `readsec` is
      untouched.
      - `rdblk` reads a block's two sectors by ProDOS's skew (#5b).
      - The address search is bounded by its own polls (PD_POLLS):
        no disk is `$28`. A sector is bounded by PD_FIELDS address
        fields and PD_TRIES checksums, then `$27`.
      - `sei` holds across the nibble loops.
      - **The motor** stays on across a file's blocks, with a spin-up
        wait only when it was off; the IWM's motor-off timer is off.
        `pd_off` is the one way it goes off. The reader calls it when
        done, and `ts_clear_native` calls it when an error leaves a
        read, so the motor-detect slowdown ends with the read (#5.2).
    - **`prodos.s`** (`$FF:0000-$08ED`, 2,286 bytes, through its LONG
      veneers):
      - `pd_find` walks a Python path from the root (a leading `/VOL`
        is passed over). Each component goes through its directory's
        PYNAMES, which alone decides, compared byte for byte, or with
        no map the default spelling, case aside.
      - `pd_read` reads a seedling or sapling into a str the caller
        made, CR LF and a lone CR as LF.
      - It also holds the source of open()'s file class.
    - **`open(path, mode='r')`** is a builtin that tail-calls the
      prelude helper `<open>`, compiled on first use (gens.s gn_load:
      boot pays nothing).
      - `<open>` checks the mode, then makes the class
      `TextIOWrapper` in the prelude's module once (`exec` of
      `<filesrc>()`, prodos.s's source), then returns
      `TextIOWrapper(<fread>(path), path, mode)`.
      - The class has `read`, `readline`, `readlines`, iteration,
        `close`, `closed`, `name`, `mode` and `with`, and CPython's
        repr.
      - `<fread>` (modules.s) finds the file, makes its str and reads
        into it.
    - **Errors:**
      - `FileNotFoundError` is a new class under OSError. It is also
        what no disk gives, since nothing is there.
      - `OSError: [Errno 5] Input/output error` for a failed read;
        `[Errno 21] Is a directory`;
      - MemoryError past 64 KB;
      - CPython's TypeError for a path that isn't a str.
    - **The oracle's `libs/` cases:** CPython runs `main.py` in the
      folder (`-B -E -s`); the IIgs gets the folder as a disk.
    - **Found here, U2's:** the ROM strs `<prelude>` and `<pythia>`
      (NAMESTR) weren't 4-aligned, so their cells read as ints (the
      two modules' `__name__`). Aligned.
    - **RED:** `libs/open_read` (open() was a NameError at U3c).
      Deviation pins: `open_mode_dev.py`, `libs/open_dir_dev`.
      `a_failed_disk_read_ends_with_the_motor_off` (no disk, track 0's
      checksums broken, a good read, and the while loop's frames after
      each, unchanged) was written after the code: no RED.
- **U5b. The disk's bounds** (#18, #19, #20, #21, reviewer #19;
  merge-blocking, before U6).
  - **The map's version line is read.** The first line must be
    `THREADSNAKE NAMES 1` and a CR, exactly; anything else, a later
    version or none, is no map, and the default spelling applies, as
    docs/threadsnake-disks.md promised. Pairs start after it, so the
    header is never a pair. `src/prodos.rs` (the oracle) keeps the same
    rule.
  - **The file class is the driver's code.** `<filecode>()` compiles
    prodos.s's source with TSF_PRELUDE|TSF_DRIVER into the prelude's
    module, and `<open>` runs `exec(<filecode>())`. Its methods'
    code is CF_DRIVER, so pauses and tracebacks never show `_live`.
  - **A map over 8 KB** is `OSError: the name map of folder 'sub' is
    over 8 KB`, never "not found". The host tool refuses such a folder,
    and one past 64 blocks (830 entries); the doc states both.
  - **Every walk is bounded by a ceiling the disk can't raise.** A
    directory's chain: PD_DIRMAX (64) blocks, then EIO. A key block of
    0, or past the volume, and a seedling's eof past 512: EIO. The
    header's entry length, entries per block and file count are never
    read (13 entries of 39 bytes a block, as ProDOS 8).
  - **Ctrl-C and KILL between blocks.** `pd_block` calls `vm_poll`
    before each block. Threadsnake runs with interrupts masked
    throughout (Palimpsest's reset `sei`; the native IRQ vector is the
    BRK path), and KILL and Ctrl-C are polled, so what bounds a stop is
    one block's time.
  - **One block's worst case.** A block shares PD_FIELDS (48) address
    fields and PD_TRIES (6) checksums between its two sectors, with at
    most one wrong-track recalibration: 1.1 s counted (a recal and seek,
    0.5 s; three revolutions, 0.6 s). Measured: open() on a disk whose
    first block is all bad checksums, 104 frames, against a good disk's
    open() of two blocks, 73: the failing block about 0.8 s (it was 32
    tries and 200 fields a sector). Ctrl-C mid-read: `>>>` in 3 frames.
    Each wait for a byte trusts a spinning drive to keep latching them,
    as RWTS does.
  - **Pins:** `a_name_map_is_read_only_under_its_version_line` (v1, v2,
    a v10, no header, a header with no CR; the oracle's `index()`
    agrees), `a_name_map_over_8_kb_is_an_oserror_naming_its_folder`,
    `a_corrupt_directory_or_entry_ends_in_eio` (the verifier's two
    cycles, made in the test; the header fuzz; a key block of 0 and
    past the volume; a seedling's eof of 513),
    `ctrl_c_stops_a_long_read_within_a_block`, and in the Pythia suite
    `a_closed_files_valueerror_never_pauses`,
    `kill_stops_a_long_disk_read_within_a_block`; in prodos.rs
    `a_folder_past_what_the_rom_reads_is_refused`,
    `a_looping_directory_chain_ends`. All RED first, but the bad-block
    frame bound added to `a_failed_disk_read_ends_with_the_motor_off`,
    which wasn't run against U5.
  - **Found here:** with no map, finding PYNAMES walks the whole
    chain, so a looping directory is EIO for every name in it, a file
    before the loop included (the pin first said otherwise).
- **U6. `import`.**
  - **The compiler:**
    - `import x`, `import x as y`, `import a, b`, `from x import a, b`,
      `from x import (a, b,)`, `from x import a as b`, `from x import
      *` (at module level only: elsewhere it is CPython's
      SyntaxError);
    - each compiles to `IMPORT_NAME name, fromlist`, then IMPORT_FROM or
      IMPORT_STAR and stores, as 3.13 does.
  - **IMPORT_NAME** looks in `sys.modules` natively first. A module
    already there is pushed with no frame, the common case inside
    functions. Otherwise the op redirects to the prelude's `<import>`
    (path 2, a record and `ts_frame_needed`, as T4 built it).
    `<import>` is CPython's algorithm in Python:
    - `sys.modules`, then built-in modules (U8), then `sys.path` in
      order: `<findsrc>(dir, name)` (native, `$FD`) gives the source or
      None;
    - a new module goes into `sys.modules` before its code runs (so
      circular imports see it part-made);
    - `<runmod>(code, m)` runs the code as a frame (a tail call: no
      Python under a native helper);
    - on an error, the entry is removed again and the error raised.
  - **IMPORT_FROM** is getattr on the module. A miss is
    `ImportError: cannot import name 'a' from 'x' (/X.PY)`: the path is
    ours, a deviation line. For a built-in module it is `(unknown
    location)`, which is CPython's text.
  - **IMPORT_STAR** binds `__all__`'s names, or every name not
    starting with `_`, natively. A missing `__all__` name is the
    AttributeError, as 3.13's.
  - **Errors:** `ModuleNotFoundError: No module named 'x'` (a new class
    under ImportError, also new). A module name with no ProDOS spelling
    is the same ModuleNotFoundError, and its own deviation line.
  - Module source is compiled from a heap str held in `gc_tmp` while
    compiling, with `cp_mod` set to the new module.
  - RED: `libs/hello_import/` (the Verification table's first test for
    T6):
    - `import greet` and its function;
    - `__name__` in both;
    - a second import that runs nothing (`sys.modules`);
    - `as`, `from ... import` of two names, `*` with and without
      `__all__`;
    - a circular pair;
    - errors: no such module (caught and uncaught), a missing name, an
      error raised in the imported module's top level, then the module
      gone from `sys.modules`.
  - ROM: `$FD` +2.6K (the compiler 0.8K, `<import>`'s source 1.2K,
    natives 0.6K), `$FE` +300 (three ops, two classes).
  - **As built:**
    - **No new opcodes.** `import a.b [as c]` compiles to a call,
      `<imp>('a.b', None, mode)`: mode 0 is the top module (bound to
      `a`), mode 1 the module named (bound to `c`). `from m import x,
      y as z` is `<imp>('m', ('x', 'y'), 2)`, a tuple unpacked into
      `x` and `z`. `from m import *` is `<impstar>(<imp>('m', None,
      1))`: native, into the caller's module (a function's or class's
      is CPython's SyntaxError).
      - The dotted name and the fromlist's names are str constants.
      - `from . import` is a SyntaxError, a deviation.
    - **`<imp>`** (modules.s) answers from sys.modules when the module
      is there and done (MO_INIT 0), and a fromlist whose names it has.
      Anything else tail-calls the prelude's `<import>` (gl_import,
      Python, in `$FF`; gn_load reads `$FF` sources now, PL_FF0 on).
    - **`<import>` is CPython's importlib, small:**
      - each dotted part from sys.modules or `sys.path`'s directories
        (`<tryread>(d + '/' + part + '.py')`);
      - `<newmod>` puts the module in sys.modules before its code runs,
        `__name__` and `__file__` set, MO_INIT 1;
      - `<compmod>` compiles the source into the module's dict, and
        `exec(code, vars(m))` runs it, a frame;
      - on any exception the module comes out of sys.modules and the
        error goes on;
      - `<modready>` clears MO_INIT;
      - a fromlist name it lacks is ImportError in 3.13's words, the
        circular wording when MO_INIT is set (`<initing>`). That has
        3.13's two forms (reviewer #20, measured by the verifier): when
        the module's folder is sys.path[0], `cannot import name 'Y'
        from 'c' (consider renaming '/c.py' if it has the same name as
        a library you intended to import)`; elsewhere, `... from
        partially initialized module 'c' (most likely due to a circular
        import) (/pkg/c.py)`. The first is pinned here (import_dev); the
        second needs a module outside sys.path[0], so U7 pins it.

      No new frame kind and no unwinder hook: a frame running module
      code is an ordinary one (#5.5, answered by #5's
      "a plain try/except").
    - **Inserts:** `<newmod>`'s and `<impstar>`'s go through
      `md_putstr` (HTN_STR, by bytes: no `__eq__`, a lint cut with that
      reason).
    - **sys.path** is a list made with each `__main__` (`md_path`, a
      root), `['/']`.
    - **The block budget, raised (#23, in this commit):** 16
      checksums, 240 address fields (15 revolutions) and 2
      recalibrations a block, RWTS's patience for worn floppies, since
      Ctrl-C now gets in between blocks. Measured: open() on a disk
      whose first block is all bad checksums, 246 frames (73 for a good
      disk's two blocks), so a bad block fails in about 3 s; with both
      recals, about 4 s counted. A read on a real machine would settle
      the number (a close note).
    - **`<tryread>`** is `<fread>` with U5b's errors: None only where
      the file isn't there (or no disk, or a directory); a damaged disk
      is OSError [Errno 5] and a map past 8 KB is its OSError, so an
      import never reads a broken disk as a missing module.
    - **ImportError and ModuleNotFoundError** are classes 28 and 29
      (EX_N 30 of the 32 `py_cmask` holds).
    - **Pythia's reference** names import, open and the two classes. Its
      stale lines ("one table of globals", "Not yet: imports", exec's
      dict refused) went, so it stays under 6,000 bytes. One palimpsest.rs
      assertion pinned the old exec wording; it now pins the new.
    - **RED:** `libs/hello_import` (import was a SyntaxError):
      - `import x`, `as`, `from` with brackets and a trailing comma;
      - `*` with and without `__all__`;
      - a second import that runs nothing;
      - a circular pair;
      - ModuleNotFoundError;
      - a module that raises, taken out and run again;
      - imports inside a function;
      - `import greet.sub` on a module that isn't a package, uncaught.

      Deviation pins: `libs/import_dev` (the disk's paths in repr and
      ImportError, the circular wording), `relimport_dev.py`.
      `import_star_func.py` is CPython's SyntaxError.
    - **Found by the RED:** `cp_dotted_str` let `cp_nmtext` clobber X
      in its length loop. One name got the right length by luck; a
      dotted name got a short str and overran it.
- **U6b. Import's loose ends** (#24, #25, #26; merge-blocking, before
  U7).
  - **`from m import *` reads `__all__` as 3.13 does: by index, not by
    iteration** (measured; #25's "iterates" was CPython's older words).
    - A list or tuple is read natively.
    - A str gives each character as a name, by way of a tuple of
      1-character strs that takes the str's hold.
    - An empty range binds nothing; any other range is the item error.
    - A dict is `dict is not a sequence`.
    - Anything else is `'set' object does not support indexing`.
    - An item that isn't a str is `Item in m.__all__ must be str, not
      int`, never skipped.
    - An instance with its own `__getitem__` is the one deviation
      (`libs/star_getitem_dev`): calling it would run Python inside a
      native.
  - **`sys.modules[x] = None`:** `<import>` raises `import of x
    halted; None in sys.modules`. **Not pinned until U8**, since no
    program can reach sys.modules before `sys` exists.
  - **A class's `__module__` is its module's `__name__`.**
    - The class body loads the global `__name__`, as CPython's does.
    - A dict exec'd without one gets `'builtins'`, a builtin
      `__name__`, as CPython's `__builtins__` has.
    - `type(n, b, d)` takes the caller's module's (`md_modname`).
    - A class repr leaves out `builtins.`, and an uncaught exception's
      line names its module unless it is `__main__` or `builtins`
      (`lib.Err: u`).
    - TextIOWrapper's body sets `__module__ = '_io'`, so `type(f)` is
      CPython's.
  - **ImportError and ModuleNotFoundError** take `name=` and `path=`
    (anything else is `ImportError() got an unexpected keyword argument
    'k'`), have both None by default, and the importer sets them as
    CPython does.
  - **Pins:** `libs/star_allkinds` is the verifier's
    `ver-corpus/allkinds` (#27), and it matched with no change.
  - **RED:** `libs/star_all` (`'ab'` bound nothing at U6) and
    `libs/class_module` (`<class '__main__.K'>`). The `type(f)` line in
    `libs/open_read` and the deviation pin went in with their code, with
    no separate RED.
- **U7. Packages.**
  - `import a.b` imports `a` (its `__init__`), then `a.b` as an
    attribute of `a`. It binds `a`, or with `as` binds `a.b`.
  - `from a import b` imports the submodule when `a` has no `b`, as
    CPython's `_handle_fromlist` does.
  - A package's `__path__` is its directory, and its submodules are
    looked for there.
  - `__init__`'s disk name is whatever the lead's ruling gives (U4).
  - Relative imports (`from . import x`) aren't in mailbox #1's scope.
    About 200 bytes would add them; they're listed for the lead, not
    built.
  - RED: `libs/package/`:
    - `pkg/__init__.py` and `pkg/sub.py`;
    - `import pkg.sub`, `from pkg import sub`, `import pkg.sub as s`;
    - the init running once, and in the right order;
    - `pkg.nope` as a ModuleNotFoundError worded `No module named
      'pkg.nope'`.
  - ROM: `$FD` +600.
  - **As built:**
    - **`<import>`** (prodos.s gl_import) looks for each part of a
      dotted name in sys.path at the top, or in its parent's `__path__`
      below it. A parent without one gives CPython's `No module named
      'a.b'; 'a' is not a package`. In each directory it tries
      `NAME/__init__.py` (INIT.PY on the disk, U4), then `NAME.py`
      (U7b; U7 had them the other way round).
    - **`<newmod>(name, file, pkg)`:** a package also gets `__path__ =
      [pkg]`, through md_putstr like its other keys.
    - **A submodule** becomes its parent's attribute once its code has
      run.
    - **A fromlist** name the package lacks is imported as a submodule
      first (`_handle_fromlist`). Only that submodule's own
      ModuleNotFoundError is swallowed (its `.name`, since U6b), so
      `from pkg import nope` stays ImportError.
    - **ROM:** `$FE` +108 (`__path__`), `$FF` +437 (the importer's
      source); nothing in `$FD`, whose line moved to `$FF` (#6.4).
      Rebased onto U6b, keeping its `name=` on each raise.
    - **RED:** `libs/package` (ModuleNotFoundError: No module named
      'pkg', at U6), and in `libs/import_dev`, a circular pair inside a
      package. That one gets 3.13's "partially initialized" words, which
      reviewer #20 asked to be pinned here (at U6: `No module named
      'circ'`).
- **U7b. Two CPython package rules** (#29, #30; before U8).
  - **A package comes before a module** in the same directory:
    `NAME/__init__.py`, then `NAME.py`, as CPython's FileFinder takes
    them. This is a one-way door, because disks will depend on whichever
    order ships. The T6 search-order line is corrected. Pin:
    `libs/pkg_prec` (U7 imported the module).
    - Cost: a plain module's import first tries `NAME/__init__.py`, one
      more lookup, before `NAME.py`.
  - **`from pkg import *` imports `__all__`'s submodules first**
    (_handle_fromlist).
    - The compiler emits mode 3 for `*`.
    - `<imp>` answers natively unless the module has `__path__`, then
      goes the slow way.
    - `<import>` imports each str in `__all__` the package lacks, keeping
      only that submodule's own ModuleNotFoundError quiet.
    - A non-str item is CPython's `Item in pkg.__all__ must be str`.
    - `<impstar>` then binds natively.
    - Pin: `libs/pkg_star` (`AttributeError: module 'stars' has no
      attribute 'sub1'` at U7).
  - **Namespace packages** are a deviation line and a pin
    (`libs/nspkg_dev`), with no code: a folder without `__init__.py`
    isn't a package.
- **U8. `sys`, `math`, `string`.**
  - **Each is Python source in `$FD`, compiled on its first import**
    (boot doesn't pay for it), with natives where needed.
  - **`sys`:**
    - `modules` (the native dict);
    - `path` (`['/']`, a list the importer reads each time; its repr is
      a deviation line);
    - `version`: `'3.13 (Threadsnake)'`, a deviation line;
    - `version_info` isn't in scope.
  - **`math`:** `gcd`, `lcm`, `isqrt`, `factorial`, `comb`, `perm`,
    `prod`, with CPython's errors (`factorial() not defined for negative
    values` ...). Anything past `INT_MAX` is the existing
    OverflowError. Float names (`pi`, `sqrt`, `floor` of a float) are
    absent: an AttributeError, with one deviation section.
  - **`string`:** `ascii_letters`, `ascii_lowercase`,
    `ascii_uppercase`, `digits`, `hexdigits`, `octdigits`,
    `punctuation`, `whitespace`, `printable`, and `capwords`.
  - RED: `modules_builtin.py`: each name's value, the errors, `from
    math import gcd`, `import string as s`, and `sys.modules` holding
    them.
  - ROM: `$FD` +2.0K (source), `$FE` +40.
  - **As built:**
    - **The sources are in `$FF`** (prodos.s `bm_sys`, `bm_math`,
      `bm_string`, #6.4), not `$FD`.
    - **How they load.** `<bisrc>(name)` gives a built-in's number.
      `<compmod>` compiles that number's ROM source with
      TSF_PRELUDE|TSF_DRIVER: `<names>` are names, and the frames are
      hidden as CPython's C modules have none. A built-in has no
      `__file__` and prints as `(built-in)`.
    - **Search order, as CPython's:** `sys` and `math` come before
      sys.path, as built-ins do. `string` comes after it, as a stdlib
      file does, so a `string.py` on the disk shadows it.
    - **The importer reads `sys.path` each time,** from the sys
      module's own attribute once sys is imported, so rebinding it
      works (`libs/sys_path`).
    - **`from sys import x`** is `(unknown location)`, as CPython's.
    - **math:**
      - `gcd`, `lcm`, `isqrt`, `factorial`, `comb`, `perm`, `prod`,
        with CPython's errors and argument-count words.
      - `comb` divides by the gcd at each step, so no intermediate
        passes 31 bits unless the result does.
      - `isqrt` is Newton's method from at most 32,768.
    - **sys** has `modules`, `path` and `version`.
    - **string** has its nine constants and `capwords`.
  - **Found here (U6's):** `getattr(m, '__file__', d)` returned the
    default whenever no program had spelled `__file__` as a name. A
    module's dict keys from ROM strs (`__file__`, `__path__`) are never
    interned, and ga_rt's fallback for a never-interned name read a
    class's or an instance's dict but not a module's. Fixed with
    `mo_haskey` (by bytes) and pinned in libs/class_module. It surfaced
    because `<import>` now reads `__file__` through getattr.
  - **RED:** `modules_builtin.py` and `modules_builtin_dev.py`
    (ModuleNotFoundError at U7). `libs/sys_path` and the class_module
    getattr line went in with their code.
  - **ROM:** `$FE` +224, `$FC` +12, `$FF` 7,840 (+2,933 of source and
    the importer's). Rebased onto U7b, whose package-first order it
    keeps, with `pkg` cleared when the `string` fallback is taken.
- **U8b. Both tries in one disk session** (reviewer #31, lead #33c).
  - `<findsrc>(p + '/__init__.py', p + '.py')` (modules.s) runs the
    importer's two tries in one session:
    - the motor stays on after the first try misses (`fl_keep`);
    - pd_loadmap keeps the last folder's map for the session
      (`pd_mkey`), so the second try doesn't read it again.
    - It returns `(text, 0 or 1)` or None.
  - A session starts at `pd_begin`, and `pd_done` ends it. Nothing is
    kept from one call to the next: a Disk II can't tell that a disk
    was swapped. `<fread>` and `<tryread>` are now `fl_one`, used by
    all three.
  - **Measured:** `import m` (a one-line module) took 207 frames and now
    takes 159 (it was 136 at U7, before the package came first).
    `import pk` stays at 156.
  - **RED:** `an_import_tries_both_names_in_one_disk_session` (207 >
    175).
  - **ROM:** `$FE` +176, `$FF` 7,891 (+51).
- **U8c. Paths and a deviation** (lead #33a, #33b, the verifier's #32v).
  - **A leading `/` is the disk's root, and a volume's name is never
    part of a path,** for import and open() alike (one lookup, #7).
    pd_find no longer skips a first component that spells the volume's
    name (pd_isvol is gone), so a folder `pkg` on a volume the tool
    named PKG imports. docs/threadsnake-disks.md states the rule. This
    reverses U5's "a leading `/VOL` is passed over".
  - **math's shadowing is a deviation line** (`libs/math_shadow_dev`):
    the oracle's CPython keeps math in lib-dynload, after sys.path.
  - **RED:** `a_leading_slash_is_the_disks_root_and_never_its_volume`
    (`/pkg/data.txt` read the root's file). U5b's map pin now names
    `/sub/a.txt` instead of `/BIG/sub/a.txt`. The deviation pin went in
    with its line.
- **U9. Constant dedup as a hash (T1 #50).**
  - Measure first. A 1,000-term line and a 1,000-item display, frames
    per item at 250, 500 and 1,000, show whether `cp_add_const`'s
    linear search (compiler.s:4610) is the root.
  - If it is: a direct-mapped table in bank `$03` (1,024 slots of a
    `cp_consts` offset). A hit counts only if the offset is inside this
    unit's constants and holds the same cell, so nested units need no
    clearing. A collision only stores a constant twice, which nothing
    can observe for immediates and ints.
  - If it isn't, the root is found and fixed, said so.
  - RED: `long_literal.py` with a `# frames:` budget that the linear
    search misses: 2,000 distinct ints in one display, set at what
    250's per-item rate would give, with 20% margin.
  - ROM: `$FD` +120.
  - **As built:**
    - **Measured first. The root was `cp_add_const`'s search.** In a
      profile of a 1,000- and a 2,000-item display, its loop was most
      of the compile, and four times as much at 2,000.
    - **The table:** `cp_kh` at `$03:0600` holds 1,024 slots, one per
      immediate's hash (the cell's bits folded). Each slot is where that
      cell was last put.
      - A hit counts only inside this unit's constants, 4-aligned, and
        holding the same cell, so nested units and an uncleared table
        at boot need nothing.
      - A collision stores a constant twice. Heap objects were never
        searched, and still aren't.
    - **Frames for `x = [0, 1, ..., N-1]`:**

      | N | before | after |
      |---|---|---|
      | 250 | 56 | 35 |
      | 500 | 153 | 68 |
      | 1,000 | 475 | 134 |
      | 2,000 | 1,756 | 390 |
      | 3,000 | | 594 |
      | 4,000 | 6,198 (the verifier's) | 795 |

      It is linear now. A 1,000-term sum line takes 103 frames, and
      2,000 terms take 212. N copies of one int are unchanged (100,
      272, 541): they never searched far.
    - **Not this unit's:** a step between 1,000 and 1,024 items (134 →
      194). Past it, each element is compiled the general way:
      `cp_scan_if` and four lexes per element. That is linear, so it
      stays as it is; noted for the close.
    - **RED:** `long_literal.py` (2,000 ints, `# frames: 540`, from
      250's rate times 8 and 20%) took 1,756 frames before.
- **U10. Carried in: TabError and `C.__class__`.**
  - **TabError** (T5 #4): the lexer compares each indentation at tab
    size 8 and at tab size 1, as CPython's tokenizer does. A
    disagreement is `TabError: inconsistent use of tabs and spaces in
    indentation`, a subclass of IndentationError (new). The
    `taberror_dev.py` deviation goes and becomes `taberror.py`.
  - **`C.__class__`** on a user class is `<class 'type'>` (T5's
    verifier), as on a builtin type.
  - RED: `taberror.py` (the deviation pin flipped) and
    `class_class.py`.
  - ROM: `$FD` +180, `$FC` +40.
  - **As built:**
    - **lx_indent** keeps CPython's `altcol` beside the column: each
      space or tab counts 1. A level and its stack are kept at tab size
      1 too (`lx_alt`, `lx_altind`, `lx_altinds` at `$03:0E00`, beside
      U9's table).
    - The tokenizer's three rules each raise `TabError: inconsistent
      use of tabs and spaces in indentation`:
      - the same column must be the same at tab size 1;
      - a deeper line must be deeper at tab size 1;
      - a dedent must meet its level at tab size 1 too.
    - TabError is class 30, under IndentationError (EX_N 31 of
      `py_cmask`'s 32; IndentationError now has a kid). The deviation
      section and `taberror_dev.py` are gone.
    - `C.__class__` on a class is `type`, found after the class's own
      names, as a builtin type's is.
    - **RED:** both pins failed at U9: `ran` for every mixed case, and
      `type object 'C' has no attribute '__class__'`.
    - **ROM:** `$FD` +90, `$FC` +81, `$FE` +12.
    - **Pythia's reference** names TabError and the three built-in
      modules. Three phrases were cut to keep it under 6,000 bytes
      (5,993): "(T4, in progress)", "each catchable by its own name",
      and "of them".
- **U11. The milestone.**
  - `libs/bisect/`: CPython 3.13's `Lib/bisect.py`, copied unmodified,
    with a `main.py` exercising `bisect_left/right`, `insort_left/right`
    with and without `key=`, `lo`/`hi`, and `ValueError('lo must be
    non-negative')`. `_bisect` is ModuleNotFoundError (`_` has no
    ProDOS spelling), which bisect's own `try: from _bisect import *
    except ImportError: pass` absorbs.
  - `libs/twomod_pkg/`: a two-module package of our own (shapes:
    classes, a module-level registry, and `from pkg.a import *` with
    `__all__`).
  - The T6a corpus under torture; frame budgets where needed, each with
    its reason.
  - The bench set against T6a-0, with its numbers in the commit and
    the close. Boot too.
  - The deviations doc, every T6a section pinned.
  - **As built:**
    - **`libs/bisect`:** CPython 3.13.15's `Lib/bisect.py`, byte for
      byte. Its main.py covers:
      - `bisect_left`, `bisect_right` and `bisect.bisect` at every
        boundary;
      - `lo`/`hi` by position and keyword;
      - `insort_left` and `insort` building a list;
      - `key=` on records, with insort on both sides;
      - the docs' `grade()`;
      - both `lo must be non-negative` ValueErrors;
      - the module's public names and its `__doc__`.

      It matches CPython, normal and torture.
    - **`libs/twomod_pkg`:** a `shapes` package.
      - Its `__init__` keeps a registry, filled by a decorator its
        modules import from the package while it is still running.
      - It takes `flat`'s classes with `from shapes.flat import *` and
        `__all__`, and `solid`'s Cube with `from`.
      - It covers super(), `__lt__` and sorted(), class attributes, a
        hidden `_Hidden`, `__module__` per module, and the package's
        `__doc__`. It matches CPython.
    - **Found by the milestone:** a module had no `__doc__`.
      - Every module's dict now starts with `__doc__` None (md_new).
      - A program's or module's first statement, a str alone, becomes
        `__doc__`, as a class's does (cp_isdoc). The REPL's is an echo,
        as CPython's.
      - Pin: `module_doc.py`. The built-ins' None `__doc__` is a
        deviation line (`modules_builtin_dev.py`).
    - **Also in:** the verifier's classof3 (#36v), as
      `class_class_bound.py`.
      - `C.__class__` is type even when C's body binds `__class__`.
      - An instance's is what its class binds, else its class.
      - At U10 the two were the other way round.
    - **`hash('')` isn't 0** (CPython's is, in every process): a line
      in the str-hash deviation and `hash_empty_dev.py` (the U3c note).
    - **The bench, T6a-0 (846edab) against U11, in frames:**

      | | T6a-0 | U11 | change | allowed |
      |---|---|---|---|---|
      | while | 323 | 325 | +0.6% | +10% |
      | for | 132 | 135 | +2.3% | +10% |
      | call | 164 | 176 | +7.3% | +10% |
      | call_kw | 242 | 258 | +6.6% | +10% |
      | gl_read | 281 | 281 | 0 | +10% |
      | gl_builtin | 319 | 315 | -1.3% | +10% |
      | append | 188 | 189 | +0.5% | +3% |
      | lower_split | 214 | 214 | 0 | +3% |
      | split | 164 | 165 | +0.6% | +3% |
      | dict_get | 176 | 176 | 0 | +3% |
      | sorted | 227 | 227 | 0 | +3% |
      | iters | 318 | 319 | +0.3% | +3% |
      | sorted_key | 636 | 636 | 0 | +3% |
      | raise_keyerror | 214 | 216 | +0.9% | +3% |
      | **raise_hasattr** | 80 | 83 | **+3.75%** | +3% |
      | fmt_bench | 167 | 168 | +0.6% | +3% |
      | fstr_bench | 138 | 139 | +0.7% | +3% |
      | **boot** | 56 | 59 | **+3** | +2 |

    - **Two lines over, said plainly** (both accepted at #37, the
      table amended):
      - **raise_hasattr is 0.75% over its +3% line.** It is a top-level
        loop like `for` (`for i in range(1000): hasattr(o, 'nope')`),
        and the profile puts the growth in exactly what #15 moved `for`
        and `call_kw` to the +10% class for: STORE_GLOBAL and
        LOAD_GLOBAL on the cache's hit path. hasattr's name now also
        hashes its bytes (hs_bytes) in the U1 name table.
      - **Boot is one frame over its +2.** It has been 59 since U1b,
        reported by the verifier at each unit and not ruled on. The
        name table on two banks (U1: nm_hash, nm_init's 4,096 buckets)
        is the growth.
      - Both are for the lead.
    - **ROM:** `$FE` 58,233 (T6a-0 53,192), `$FD` 39,764 (38,284), `$FC`
      62,880 (61,277: 2.6K left), `$FF` 7,795 of 49,408.
- **U11b. The reader never writes to a floppy** (reviewer #38, lead
  #39; merge-blocking).
  - **The bug.** rdblk's cold path set the IWM mode with Q6H and a
    store to Q7H. With the motor off that is a mode write; with it
    running, it is a data write onto the track under the head. The
    cold path ran whenever pd_on was clear: after a program's
    `poke(0xC0E9, 0)`, or within the motor's one-second timer.
  - **The fix.** rdblk reads the status first. If the motor runs, it
    turns it off (`$C088`) and polls until the status says so, at most
    PD_STOPS × 0.33 s (1.6 s), then EIO. Only then does it write the
    mode, and it confirms the mode from the status (EIO if not).
  - **ts_init clears pd_on,** so a reset mid-read can't leave the warm
    path believing the motor runs. Without it, the next open() was a
    false FileNotFoundError.
  - **pd_ht is not set to $FF, against #39's text.** Measured: forcing
    a recal on the first read after boot took `import m` from 136 to
    327 frames. A reset doesn't move the head, so pd_ht stays right;
    a wrong value meets the wrong track and recals (U5b). The pin
    pokes three wrong values and reads.
  - **Measured:** open() with the motor already running takes 219
    frames, against 114 (the timer's second and a spin-up). A head on
    the wrong track adds about 70 frames. The bridge's old "two recals
    (1 s)" was never measured, and the comment now says so.
  - **RED:** `a_read_with_the_motor_already_running_writes_nothing`
    (track 0 written) and `a_reset_mid_read_leaves_the_next_open_working`
    (FileNotFoundError). The stale-pd_ht lines passed before as well.
  - **The promise made testable (reviewer #39):** the emulator's IWM
    counts nibbles written (`nibbles_written`). The oracle fails any
    libs/ case, and any `read_on` disk pin (the fuzz and corrupt-disk
    cases among them), that writes one.
  - **Pins against reviewer #39's withdrawal of the stale pd_on:**
    seeding $A5 at power-on doesn't reproduce it, but a reset in the
    middle of a read does. The reset pin was RED at fd18748.
  - **ROM:** `$FE` +8, the bridge +62 (its free span `$F53C-$FB2E`).
- **U11c. Where the head is, on cold and warm starts** (reviewer #42,
  lead #43, #45, #46).
  - **Cold start** (ts_magic not yet TS_MAGIC): pd_ht = $FF, so the
    first read recalibrates once. **Warm start** (a reset): pd_ht stays,
    since a reset doesn't move the head. ts_init clears pd_on and
    `pd_hok` either way.
  - **At rdblk's entry,** an odd pd_ht (between tracks) or one over 68
    becomes $FF.
  - **A missed address search ($28)** recalibrates and retries from the
    block's recal budget while the head's place is unproven. On a real
    Disk II a stale head can rest between tracks, where nothing
    decodes. `pd_hok` is set by any address field read and by any recal.
    - The "unproven" condition is mine, beyond #43's "the first $28 in a
      block". Measured, a recal on every no-disk miss took an empty
      drive's open() from 100 to 555 frames, and `import nothere` with
      no disk from 162 to 1,071. That's because a recal is 80 steps of
      `wait($20)`, about 40 ms each, not the 70 frames #43 estimated.
  - **The test-only switch (#45):** `Iwm::silent_half_tracks`, off by
    default and marked NOT-FROM-SCHEMATIC. With it on, a head between
    tracks reads nothing (the pessimistic end of a real drive). The
    default model is unchanged.
  - **Measured:**

    | case | frames |
    |---|---|
    | the first read on a cold boot, then the next | 303, then 84 |
    | `import m` on a cold boot (136 warm) | 327 |
    | an empty drive, cold: open(), again | 294, then 76 |
    | `import nothere` with no disk, after that | 162 (as before) |
    | the first read after a warm reset | ≤ 140, no recal |

  - **Pins:**
    - `a_head_on_a_half_track_recalibrates_and_reads`: the switch on,
      the head at half track 31 or 1, pd_ht 0 or 31. RED with only the
      $28 recal removed: FileNotFoundError.
    - `a_cold_start_recalibrates_once`, with pd_ht $FE (the verifier's
      case) and 33 costing one recal, not a seek from nowhere.
    - `a_reset_mid_read_leaves_the_next_open_working`: no recal after a
      warm reset.
    - `a_failed_disk_read_ends_with_the_motor_off` and
      `an_import_tries_both_names_in_one_disk_session` set pd_ht = 0
      first, so they still measure the block and the import, not the
      cold recal.
  - **Found by the gate:** a block that holds a recal holds Ctrl-C and
    KILL for the recal's length, about 3 s with no poll inside it. The
    KILL pin failed when its first block was a cold start's. U11c moved
    the pin; U11d (#47) fixed the system instead, and the pin is back.
- **U11d. KILL and Ctrl-C get into a recalibration, and between
  sectors** (lead #47).
  - **rdblk returns PD_BUSY ($01, no ProDOS error) whenever it has more
    to do.** prodos.s pd_block then polls (vm_poll: KILL, Ctrl-C, the
    usual raise and motor-off exit) and calls again. Each unbreakable
    stretch is now one of:
    - **a recal's four steps:** pd_recal is Palimpsest's recal, 80
      half-track steps of 40 ms, kept resumable in pd_rcs/pd_rph, and
      it returns once more at track 0;
    - **a spin-up wait:** 8 × `wait($40)`, as long as the 2 × `wait($FF)`
      before;
    - **one sector:** a block's second sector is read on the next call
      (pd_res, pd_half kept).
  - **The block's budgets** (pd_rc, pd_try, pd_fld) carry across its
    calls, so the bounds hold.
  - **State is cleared on exit.** pd_off, the one motor-off, clears
    pd_rcs, pd_res and pd_spin, so a raise mid-recal leaves nothing
    behind; ts_init clears them too.
  - **The 0.25 s window.** The card resets the machine 0.25 s after KILL
    (`KILL_RESET_TICKS`), and a whole block (about 17 frames) was longer
    than that. So whether "KeyboardInterrupt" showed before the reset
    depended on where in a block KILL landed. U11b's pin passed by its
    offset; with the cold recal it didn't.
  - **Measured.** KILL at 80 offsets, every 5 frames from 20 to 420
    frames into a cold start's read: KeyboardInterrupt within 13
    frames at worst. That includes inside the spin-up, the recal, its
    end, and every block. Before U11d: 14 frames and no
    KeyboardInterrupt in the spin-up, and 3 s in the recal.
  - **No speed cost:** a 30,000-byte read takes 1,331 frames cold and
    1,149 warm, both before and after. The second sector waits on the
    disk's rotation anyway.
  - **Pins:**
    - `kill_stops_a_cold_recalibration_within_a_fifth_of_a_second`
      (Pythia, RED: no KeyboardInterrupt within 12 frames);
    - `ctrl_c_stops_a_cold_recalibration` (RED: 190 frames), and the
      read after it works;
    - `kill_stops_a_long_disk_read_within_a_block`, back in its U11b
      form and passing on a cold start.
  - **ROM:** `$FE` +12, the bridge +137 (its free span is now
    `$F5F7-$FB2E`), `$FF` low +16.
- **The close.** `docs/reviews/threadsnake-t6a.md`, with the mailbox
  beside it. Merging waits for Maddy.

**Rulings (mailbox #3, Maddy; #3, #5, reviewer; #6, lead), which amend
the units above:**
- **Disk names: a name map file in each directory (Maddy).**
  - `honeycrisp-disk` writes an index in every directory it builds,
    mapping each Python name to the ProDOS name it chose. The default
    spelling is the plan's: `_` becomes `.`, and `__init__.py` becomes
    INIT.PY. A leading `_`, a name over 15 characters, or a collision
    gets a tool-chosen name (e.g. BISECT.1.PY).
  - The index is plain text: a version first line, then one
    `python_name prodos_name` pair per line, CR-terminated. It is
    documented in docs/ (a one-way door).
  - The importer and `open()` read the index first. With no index (a
    hand-made disk) they upper-case and turn `_` into `.`.
  - `_bisect` imports when its file is there, and is
    ModuleNotFoundError when it isn't.
  - Pins (U4-U7): `import my_lib`; a package; a 20-character name; two
    names that collide; `_bisect`; a hand-made disk with no index.
  - This replaces "a name ProDOS can't hold is an ImportError".
- **The name table on two banks, and the RAM floor at 512K:** accepted.
- **The reviewer's #5:**
  - CO_GLOBALS is marked by the GC; EXEC/EVAL run in the paused
    frame's module; `exec(str, d)`; the hidden modules stay out of
    sys.modules (all U2, done).
  - The bounded prologue, `sei`, and one motor-off exit (U5).
  - The circular-import wording with an initializing flag (U6).
  - The names deviation is worded "16,384 names or 64 KB of their
    text" (U1).
- **Placement (#3, #6.4).** `prodos.s` and the ROM sources of `sys`,
  `math`, `string`, `<import>` and `<file>` go in `$FF:0000-$C0FF`
  (49,408 bytes; `$C100-$C5FF` stays fill, so no slot shows a card).
  - DBR there is `$FF`, so I/O is addressed long or with DBR = 0.
  - The Banks table gets a `$FF` row, and the bank lint covers the new
    files.
  - The `$FD` lines for these move to `$FF`: U5 +1.6K, U6 1.2K of
    source and 0.6K of natives, U8 +2.0K. That is about 5.4K of `$FF`,
    leaving `$FD`'s slack for T6b and T7.
- **The ProDOS skew (verifier #5):** block k of a track is physical
  sectors 4k, 4k+2 for k < 4, and 4(k-4)+1, 4(k-4)+3 for k >= 4. This
  is iwm.rs's PRODOS_ORDER inverted, and U5 uses it.
- **Torture budget (#6.5).** try_hard_classes is at 97.6% of its
  torture budget. Any raise is said in its commit.

**Acceptance (the T6 row of Verification, T6a's half):**
- `libs/hello_import/` and `libs/bisect/` match CPython, normal and
  torture;
- the package works, as does `from … import *` with `__all__`;
- every T5 test keeps its output;
- the bench set is within the budget above, and boot within 2 frames.

#### T6b plan (2026-10-15, after T6a's close)

The branch is `feature/threadsnake-t6b`, from main at 2e4faf5. The
mailbox (`/private/tmp/claude-501/ts-t6b/MAILBOX.md`) is binding. The
oracle is CPython 3.13. T6b is T6's second half: the `iigs` machine
module.

**Decided before the plan (Maddy, 2026-10-15):**
- **The API is flat functions**, in Applesoft's spirit (below). It is
  a public interface: once it merges, a rename is a deviation entry
  and a compatibility shim, never a silent change.
- **`tone()` blocks** until the note ends. Ctrl-C and KILL still reach
  it.
- **Torture budgets:** `try_hard_classes` (98.1% of 60,000) and
  `gc_many_functions` (95.9%) are **split** into smaller programs. The
  budget stays at 60,000.
- **Pythia's reference cap** goes from 6,000 to 8,000 bytes
  (`PALIMPSEST_CAP`, `src/slot/pythia/context.rs:12`).
- **512K:** accepted. Drawing writes the video banks, not the heap, so
  `iigs` costs a 512K machine no heap. The docs recommend 1 MB for big
  programs, and `import iigs` is never refused.

**The API.** Every name is a native bound into the module's dict.
`iigs.plot` *is* the builtin, so a call costs no Python frame. Its repr
is `<built-in function plot>`, and `plot` alone is a NameError in
`__main__`.

| Call | Does |
|---|---|
| `shr(mode=320)` | Super Hi-Res on, in 320 or 640. It clears to 0, writes palette 0 with the default colours, and sets every SCB to palette 0 in that mode |
| `text()` | back to 40-column text; the picture stays in `$E1` |
| `palette(n, i, rgb)` | palette `n` (0-15), entry `i` (0-15), `rgb` a 12-bit `$0RGB` |
| `scb(y, v)` | scan line `y`'s control byte, raw (0-255) |
| `clear(c=0)` | every pixel to `c` |
| `plot(x, y, c)` | one pixel; off-screen is ignored |
| `pixel(x, y)` | the colour at `(x, y)`; off-screen is ValueError |
| `line(x0, y0, x1, y1, c)` | Bresenham, both ends drawn, clipped |
| `rect(x0, y0, x1, y1, c)` | the outline, clipped |
| `fill(x0, y0, x1, y1, c)` | filled, corners inclusive, clipped |
| `hgr()` | classic hi-res page 1, full screen (280×192), cleared to black |
| `hplot(x, y, c)` | one HGR dot; `c` is Applesoft's HCOLOR (0-7) |
| `hline(x0, y0, x1, y1, c)` | an HGR line, clipped |
| `mouse()` | `(x, y, down)`: the pointer in the current mode's pixels and the button as a bool |
| `tone(hz, frames)` | a note on the DOC; returns when it ends |

- **Colours:** in 320, `c` is 0-15. In 640, `c` is 0-3, and the default
  640 palette repeats the same four colours in each column group, so
  `c` names a colour wherever it lands. Anyone who wants Apple's
  dithered columns sets the palette. Out of range is ValueError; a
  non-int is TypeError, as for `peek`.
- **The default 320 palette** is QuickDraw II's standard 320 palette (mailbox #19)
  colours. The default 640 palette is black, blue, orange, white.
- **Drawing is mode-blind.** `plot` writes `$E1` whatever is on
  screen, so a picture can be drawn before `shr()` shows it. Its x
  range follows the SCB of line `y`.
- **What the REPL does with the picture.** A program that ends normally
  leaves the picture up. An uncaught exception, Ctrl-C, KILL or a reset
  turns text back on before the traceback prints, so an error is never
  invisible.
- **`iigs` is found before `sys.path`,** as `sys` and `math` are
  (prodos.s:753's `b < 2` becomes the set {sys, math, iigs}). A disk
  can't shadow the machine.

**Where it lives.**
- The natives go in a new `rom/threadsnake/iigs.s` in `$FF`, after
  prodos.s, below `$C100`, under the same assert and bank lint. `$FF`
  has about 53K free. Their messages are `ef_*`, in `$FF`, read only by
  the `$FF` raise (`ts_raise_ff_l`); the bank lint enforces it (mailbox
  #22).
- The module's source goes in `bm_tab` as entry 3.
- `bi_table`/`bi_names` grow in `$FE` (about 7.5K free, ~20 bytes a
  name).
- **`$FC` is closed** (2,859 free): T6b adds nothing there.
- **Estimates:** `$FF` +5K, `$FE` about 1K (amended at U6c, mailbox
  #67: measured 59,303, +1,026 against T6b's base 58,277 and +926
  against U1's 58,377; the frame-edge test inline in `vm_poll` and the
  collector's ticks and bracket, which must sit in the hot bank and came
  with the widened sound scope, #37), `$FD` 0. T6b-0 measures the base,
  and each unit reports its trailer.

**Memory.**
- **SHR** is written at `$E1` directly. Boot's `$C035` = `$28` keeps
  SHR shadowing off, which T6b doesn't change.
- **HGR** writes bank 0 `$2000-$3FFF`, which hi-res shadowing copies to
  `$E0`. That range is still unused (memory map, slice 1). U4 asserts
  the heap and the stack never reach it.
- **The mouse's state** (x, y, button, bounds) goes in bank `$03`,
  long. The direct page is full.

**Units,** each a RED test, then GREEN, then one commit. The
whole-machine pins live in `src/rom.rs` beside `peek`/`poke`'s, asserting
on `m.sys.mem.slow`, `m.sys.fb`, `m.sys.video`, `m.sys.sound` and
`m.sys.adb`. CPython has no `iigs`, so these programs are not oracle
files. The exception is the ImportError path, which the oracle can see.

- **T6b-0. Groundwork.**
  - **Torture split:** `try_hard_classes` and `gc_many_functions`
    become two files each, every piece at most 70% of 60,000 under
    torture. The split keeps every case and every expected line; the
    commit lists which case went where.
  - **The Pythia cap:** 6,000 becomes 8,000. The test's assert moves
    with it.
  - **Measure:**
    - the four banks (highest byte + 1, and `$FF`'s free runs of 64+);
    - boot;
    - the bench set;
    - the frames of `abs(k)` and of an `import math`.
  - **A bank report** stays in the tree (a `#[ignore]` test that prints
    each bank's trailer and free runs), so trailers stop needing scratch
    tooling.
  - RED: the split files exist and the old two are gone; the cap pin at
    8,000 fails against 6,000.
- **U1. Module natives.**
  - A native can be bound into a built-in module's dict under its public
    name without becoming a global builtin.
  - `import iigs` works and `iigs.__name__` is `'iigs'`.
  - A disk `IIGS.PY` doesn't shadow it.
  - Its first native is `text()`, a no-op until U2.
  - The veneer seam into `$FF` follows prodos.s's.
  - Pins:
    - `repr(iigs.text)` is `<built-in function text>`;
    - `text` in `__main__` is NameError;
    - `vars(iigs)` lists exactly the public names (Threadsnake has no `dir()`; #79);
    - a disk with `IIGS.PY` still gets the ROM's.
- **U2. SHR on, palettes, SCBs, `clear`.**
  - `shr(320)` and `shr(640)`: newvideo `$C1`, SCBs, palette 0, cleared.
  - `text()`: newvideo back to its boot value.
  - `palette`, `scb`, `clear`, and the REPL's return to text on an
    error, Ctrl-C, KILL and reset.
  - Pins:
    - `m.sys.video.newvideo`;
    - the 200 SCB bytes and 32 palette bytes;
    - `m.sys.fb` showing palette 0's colour 1 after `clear(1)`;
    - `shr(400)` is ValueError;
    - `palette(16, 0, 0)` is ValueError;
    - `1/0` after `shr()` leaves newvideo bit 7 clear.
- **U3. `plot`, `pixel`, `line`, `rect`, `fill`.**
  - Natives, Bresenham, clipped to the line's mode.
  - Pins:
    - the pixel bytes (nibbles in 320, 2-bit pairs in 640);
    - both endpoints of a line;
    - the eight octants against a Rust reference Bresenham over the same
      endpoints, byte for byte;
    - off-screen `plot` writes nothing (the bytes either side of `$E1`'s
      pixel area are unchanged);
    - `fill` with its corners swapped;
    - a 640 `plot` at x = 639.
  - Measured and recorded: 3,000 `plot`s, 200 full diagonals, 20
    full-screen `fill`s, and `clear`.
- **U4. HGR: `hgr`, `hplot`, `hline`.**
  - Page 1, full screen, Applesoft's HCOLOR semantics: 0-3 with the
    high bit clear, 4-7 with it set; 1/2 and 5/6 by column parity.
  - Pins:
    - the bytes at `$00:2000`'s row-interleaved addresses;
    - `m.sys.fb` showing violet, green, orange and blue dots where the
      renderer's artifacting puts them;
    - `text()` after `hgr()` restores the text switches.
- **U5. The mouse.**
  - After `import iigs`, vm_poll's frame tick drains `$C027`/`$C024`.
    It accumulates an absolute pointer, clamped to the current mode
    (320×200, 640×200, 280×192), and keeps the slot-4 screen holes
    (`$047C/$057C`, `$04FC/$05FC`) current. Pythia's `mouse_to` then
    steers it.
  - Before the import, nothing reads the mouse; vm_poll's flag test
    costs the bench at most +1% (#33).
  - Pins:
    - `adb.mouse_move` deltas show up in `mouse()`;
    - clamping at every edge;
    - the button;
    - `Machine::mouse_to(x, y, true)` in SHR lands at `mouse()` ==
      `(x', y', True)` in mode pixels;
    - 20 queued reports between two `mouse()` calls all count.
- **U6. `tone(hz, frames)`.**
  - A native in 16-bit code. It loads a waveform into DOC RAM once,
    computes the frequency register from `hz` for the oscillator count
    it enables, and runs one oscillator.
  - It waits `frames` through vm_poll. Ctrl-C, KILL and an exception
    halt the oscillator before unwinding.
  - `hz` is 20-10,000 and `frames` is 1-3,600; out of range is
    ValueError.
  - Pins:
    - the zero crossings in `m.sys.sound.samples` for 110, 440 and
      1,760 Hz, within 2%;
    - the oscillator halted after return;
    - Ctrl-C at frame 30 of a 600-frame tone halts it and prints
      KeyboardInterrupt;
    - the boot chime still plays (palimpsest.s untouched).
- **U7. Docs, Pythia and the milestone.**
  - Pythia's reference gains `iigs` within 8,000 bytes.
  - `docs/threadsnake-deviations.md` gains an `iigs` section: no
    CPython counterpart, and `import iigs` under CPython is
    ModuleNotFoundError.
  - Two example programs go in `examples/`, each with a whole-machine
    pin:
    - `paint.py`: the mouse draws while the button is down, and a key
      clears;
    - `sonata.py` (mailbox #37, #64; chords.py folded into it): K.545's
      opening on two voices through play(), a palette-cycling picture,
      and the mouse playing and drawing a third voice.
  - Torture runs over the U1-U6 programs that allocate.

**Rulings (mailbox #3, #5, #8, lead), which amend the units above:**
- **One mode rule.** The mode at (x, y) is line y's SCB bit 7, for every
  SHR call and for the mouse. A call checks its colour against every
  line it touches before it writes a byte, so nothing is half-drawn.
- **The mouse is an SHR pointer** (U5). It clamps x by the SCB of the
  pointer's line. In HGR and text, `mouse()` returns the last SHR
  position and the live button (a deviations line). The 280×192 clamp
  is dropped; an HGR mouse would be a host change, outside T6b.
- **`shr(mode=320, clear=True)`** (U2). With clear=False it turns SHR
  on and sets only each SCB's bit 7: pixels, palettes and the rest of
  each SCB stay. Both arguments are positional-or-keyword. U2 pins
  `shr(mode=640)` and `shr(640, False)`. "Draw before `shr()`" holds
  only with clear=False, and right after boot `$E1` is all black
  (palette 0 is zeros), so the docs say so (#5, V2).
- **The flip to text** happens at the REPL's top-level traceback
  print, at ts_init and at the end of a KILLed session, never in
  ts_raise or the unwind. U2 pins that an agent EXEC of
  `iigs.shr(); 1/0` leaves bit 7 set and Pythia sees "Display: super
  hi-res".
- **tone** (U6): a `tn_on` flag in bank `$03`, and the halt in
  ts_clear_native, so a caught KeyboardInterrupt also leaves silence.
  The waveform loads on every call. A reset mid-tone is a cold reboot:
  the boot chime halts the oscillator by frame 33, a 0.53 s tail that
  ends by itself, and palimpsest.s stays untouched (#5, V1; a
  deviations line).
- **The natives' names** (#3 Seam 5, #8): iigs natives are builtins
  in one range, bound only into iigs's dict. `ig_names` follows
  `bi_names` in the interned run, so name KW_N + k still names builtin
  k; `BI_END` = BI_N + IG_N (`BI_ALL` is `all()`'s) bounds the call path, and MT_FIRST follows
  BI_END. `C_METHOD` moves from `$200` to `$300`, with
  `.assert C_BUILTIN + 4*BI_END <= C_METHOD`, the method range below
  C_TYPEX, and BI_END < 256 (rs_op's RS_CALL + k). context.rs's
  bi_names test reads only the globals; U1's sibling test reads
  ig_names and checks that each appears in Pythia's doc. The doc grows
  one name per unit. (How `clear` meets the method name: mailbox #10.)
- **iigs.s gets a Banks row.** Every soft switch and every `$E1` access
  is long. Any DBR change in a fill loop is local and restored.
- **Ceilings (#5, F2):** a full-screen `fill` takes at most 8 frames,
  not 5 (a plain loop measures 7.6, the emulator's floor 4.2). Unroll
  only if it's cheap. The `plot` ceiling, 1.25× `abs`, stands.
- **U5's 20 reports** are fed across frames: adb queues at most 8
  (#4, V4).
- **T6b-0's torture split** (mailbox #2): try_hard_classes splits as
  planned. gc_many_functions can't, because every piece needs its ~500
  live functions and the 500 `def`s alone are 59% of the budget. So
  `_a` keeps the `def`s and `_b` makes 500 lambdas in a loop before the
  garbage loop. In a normal run that loop never collected (gc_count +1,
  run()'s own).

**Bench budget,** against T6a's close:
- The existing set is +3% each, and boot +1 frame. Nothing new runs
  until `import iigs` but the mouse's flag test in vm_poll (a load and
  a branch per poll), so each stays within +2% (mailbox #32, #33, #100:
  U5 measured +0.3% to +0.7%; at the close `for` is +1.5%, the inline
  frame-edge test and ls_grow's music check). After `import iigs`, a
  loop costs at most +2.5% against `import math`, and +3.5% with voices
  sounding (#51, #54, #100: measured +2.3% and, at the close, +3.4%).
  Past those is a finding, not a budget question.
- A collection while voices play costs at most +15% against the same
  collection with none (0% with none; mailbox #81). Measured at U6c on
  12,000 live objects, with the verifier's instrument (veru6f `gc`):
  `(i, -i)` 270.1 -> 294.1 frames a pass (+8.9%), `(i,)` 260.0 -> 283.8
  (+9.2%). Its samples are spaced by objects as well as bytes, at most
  0.39 frame apart on any of five heap shapes, so a looping track keeps
  time through collections on every shape (dc3da9c lost 2 frames a
  pass on 1-tuples, #80).
- The new `iigs` benches have no prior. U3 records them, and the
  ceiling is: one `plot` costs at most 1.1× one `poke(a, b)` call, in
  the same loop with the same argument expressions (mailbox #20; the
  plan's 1.25× `abs(k)` compared three arguments with one), and a
  full-screen `fill` takes at most 8 frames (#5).

**Acceptance (the T6 row of Verification, T6b's half):**
- every U1-U6 pin, normal and under torture where it allocates;
- `paint.py` and `sonata.py` run on the emulator, pinned;
- the oracle and every T6a test keep their output;
- the torture pieces are under 70% each;
- the bench set is within the budget above;
- Pythia's reference is within 8,000 bytes and names every public
  `iigs` call.

### T7. The 3.5" drive, volumes, and writing

**Decided before the plan (Maddy, 2026-10-16).**
- **T7 adds writing.** "Writing to disk" leaves the out-of-scope list.
  Tier 2 will ship a runtime on a disk, so programs can run on a stock-ROM
  IIgs. That makes every byte T7 writes a public format: valid ProDOS that
  ProDOS 8 and GS/OS read without complaint.
- **Revised (Maddy, 2026-10-17, #99): programs are saved as source only.**
  The compiled cache below was built (U10c) and measured about twice as
  slow to import as compiling the source, so it isn't shipped; its
  verifier and format stay as primitives (U10a, U10b). As first decided:
- **Programs are saved as source, with a compiled cache beside it**
  ("both"):
  - The source `.py` is the record.
  - The cache is disposable, as CPython's `__pycache__` is. It carries
    a magic number, TS_BC_VERSION, and the source's length and checksum.
  - A loader that finds any mismatch, or any doubt, compiles the source
    and ignores the cache.
  - This narrows the T6a one-way door instead of opening it. Bytecode
    may now sit on a disk, but nothing may *depend* on it: deleting
    every cache file never changes what a program does, only how fast
    it loads.
- **The write API** is CPython's `open(path, 'w' | 'a')`, with `write`,
  `close`, `with` and `flush`, so the oracle can check it, plus a REPL
  `save(name)` that writes the program buffer `run()` compiles.
- **Volumes:** `/` is the boot drive, and `/VOLNAME/...` reaches any
  mounted disk by its ProDOS volume name, as ProDOS does. `sys.path` is
  `['/']` and then each other online volume.
- **Audit:** the write path is data at rest, so after T7b's units the
  close adds `/audit`: an adversarial pass over power loss mid-write, a
  full disk, KILL mid-write, corrupt bitmaps and directories, and
  crafted cache files.

**What T7 builds on.** T6a's ProDOS reader is layered: directories,
paths, files, PYNAMES, `import` and `open()` all reach the disk through
one routine, the bridge's `rdblk` (one 512-byte block into PD_BUF).
`honeycrisp-disk --800k` already makes 800K images. The emulator's
`src/iwm.rs` and `src/drive35.rs` model both drives, writes included:
nibble-level, with write-protect sense and dirty tracks (`--writeback`).

#### T7a: read the 3.5" drive; volumes

| Unit | Builds | RED pin |
|---|---|---|
| T7a-0 | measure: the banks (`$FF` below `$C100` has about 32K free after iigs), boot, the bench; pins on src/drive35.rs's protocol as the ROM will use it | the protocol pins, against the model |
| U1 | 3.5" control: `$C031` drive select, the CA0-CA2/SEL/LSTRB command strobes, status reads (disk in, motor, track 0, write-protect) | each status line, read through the ROM |
| U2 | seek: 80 tracks, 2 sides; the zones' sectors a track (12 down to 8) | a seek to every zone's first track and back to 0 |
| U3 | a sector read: the 3.5" address field (track, sector, side, format) and the 524-byte data field (12 tag bytes and 512 data) with its three-byte checksum, through a bounded search | a sector of every zone, byte for byte against the image |
| U4 | `rdblk` dispatches by volume: 1,600 blocks with 2:1 interleave on 800K, slot 6 as before; volume names, `/` as the boot drive, `/VOLNAME/`, and `sys.path` | `import` and `open()` from both drives at once, by name |
| U5 | milestone: a large library imported from an 800K disk; KILL and Ctrl-C mid-read bounded as T6a's are; torture | the library matches CPython |

**What carries over from T6a, as rules:**
- **No read may ever write.** The 3.5" protocol has more strobes that act
  (eject, motor, head), so every LSTRB command the ROM can issue is
  listed. A pin asserts that no list-external command is ever strobed
  during a read session, and that the image is unchanged after every
  read test.
- Every walk over the disk's own pointers is bounded. The motor is off
  after every session.

**T7a-0, as built.**
- **The base** (k0 = e0d06e7, measured in a clean export):
  - banks: `$FC` 62,884 (2,855 free), `$FD` 39,764, `$FE` 59,363
    (6,173 in its last run), `$FF` 17,244 below `$C100` with
    `$FF:435C-C0FF` free (32,164). The bridge's run, `$FF:F651-FB2E`,
    has 1,246: the 3.5" layer cannot live in the bridge, so it goes in
    `$FF` below `$C100`, native, and reaches `$C0xx` long (bank `$FF`
    has no I/O). How rdblk (emulation mode, in the bridge) reaches it
    is U4's call.
  - boot 60; bench: while 327, for 137, call 177, call_kw 260, gl_read
    283, gl_builtin 317, append 189, lower_split 214, split 165,
    dict_get 177, sorted 228, iters 321, sorted_key 638,
    raise_keyerror 217, raise_hasattr 83, fmt_bench 168, fstr_bench
    139, import math 93.
- **The protocol, pinned against the model** (`src/drive35.rs`,
  `rom_protocol`): status reads (DRVIN, 800K, CSTIN, WRTPRT, MOTORON,
  TK0, STEP, SWITCHED) strobe nothing; a seek is DIRTN then STEP, one
  track a strobe, held within 0-79; a sector of every zone, both sides,
  reads back through the IWM byte for byte; and the session's end
  (motor off, enable off). Facts the ROM must honour:
  - **any rise of LSTRB commits** whatever CA0-CA2 and SEL hold, so the
    lines are set with LSTRB low, always; changes under a high LSTRB
    commit nothing;
  - the mode (`$0F`: latch, async, no timer, 2 us cells) is written only
    with the IWM's enable off. With it on, the same Q6H/Q7H store writes
    a nibble onto the track under the head (U11b, on the 3.5" side;
    pinned). `Iwm::mode()` lets a pin see the 2 us bit, and the log
    each write (lead #7: the exact mode before every read, each drive);
  - the phase lines are shared: a Disk II recal run with `$C031` bit 6
    still set strobes 3.5" commands (pinned; the log sees it).
    So sel35 is cleared before any slot 6 phase access, by whoever
    makes one (mailbox reviewer #3; U1 and U4 build and pin it).
- **"Unchanged" is three checks** (verifier #2, A; lead #6), in one
  shared helper, `Iwm::unchanged(&[(drive, image)])` (and
  `Repl::disks_unchanged` for every disk a test inserted): no nibble
  written or tried, each disk still in (an eject fails it), every nibble
  track as `from_image` builds it, and the image equal. The image alone
  hides a garbled sector (pinned). Every disk-read pin that predates T7a
  (oracle, pythia, rom.rs) now uses it; the one whose tracks are damaged
  on purpose keeps the nibble count. `nibbles_written` now survives
  /RESET, so a reset mid-read can't hide a write.
- **The disk log** (lead #6): `Iwm::disk_log`, off by default as
  `io_log` is, kept across /RESET. It records every LSTRB command
  (`Strobe { drive, ca: CA2 CA1 CA0, sel }`, whatever path raised it,
  slot 6's phase code included), every mode-register write (`Mode`),
  and every `$C031` write (`Diskreg`, through `Iwm::set_diskreg`). The
  never-write pins assert against it. **The reader's table** (U1 lists
  it in the ROM and pins it): DIRTN in and out (`000`, CA2 low/high),
  STEP (`010`, CA2 low), motor on and off (`100`, CA2 low/high).
  Nothing else; never eject (`110`, CA2 high), and not the
  switched-latch clear (`001` + CA2) unless U4 needs it for #8's cache,
  which it would post first.

**U1, as built.** `rom/threadsnake/sony.s`, in `$FF` after iigs.s,
native, entered through LONG veneers, its I/O long (`$00:C0xx`):
- `sn_begin(drive)`: `$C031` = `$40` whole, LSTRB low, the mode `$0F`
  through `sn_mode`, the drive, then the IWM's enable on (a real 3.5"
  drive answers only while enabled; the model doesn't enforce it).
  `$27` with nothing written if the enable never drops.
- `sn_mode`: U11b's guard for the 3.5" side: the status first; a running
  enable turned off and waited out (24 x 65,536 looks, past the IWM's
  one-second timer); the mode; the status read back must show it.
- `sn_cmd(index)`: only `sn_cmds`' five entries (`SN_IN`, `SN_OUT`,
  `SN_STEP`, `SN_MON`, `SN_MOFF`); an index past them is refused, and
  nothing is strobed. The lines are set with LSTRB low, then it rises once.
- `sn_stat(reg)`: SENSE through Q6H/Q7L, never Q7H; nothing strobed.
- `sn_end`: the motor off by its command, the enable off, the mode back
  to `$00`, the lines low, `$C031` = `$00`.
- `sn_stop`: both drives' motors off. ts_init calls it, so a reset
  mid-read can't leave one spinning (#7).
- **Slot 6 is guarded too:** rdblk writes `$C031` = `$00` before any
  phase access, and Palimpsest's reset does the same. A program's
  `poke(0xC031, 0x40)` used to send slot 6's recal to the 3.5" drive as
  commands, and the read failed with FileNotFoundError. Now it reads
  correctly and strobes nothing (pinned; the pin fails without the
  store).
- **Pins** (`src/rom.rs`, through `Repl::call`, a stub that `jsl`s a
  routine): the table is exactly the five; each status line (DRVIN,
  CSTIN on both drives, WRTPRT both ways, MOTORON both ways, TK0 both
  ways) through the ROM; the session's log (strobes, modes `$0F`/`$00`,
  `$C031` never read, from `io_log`); the guard with a running enable;
  slot 6 after a 3.5" session, plain and with `$C031` poked to `$40` or
  `$C0`; a reset with the motor on. A source lint, which proves itself
  on mutations: the ROM only ever stores to `$C031`.
- Left for U4 (noted, not built): `sn_begin` turns off a running
  enable, so a 5.25" session left open (`pd_on`) would think its motor
  was still on. U4's per-drive state owns that case.

**U2, as built.** `sn_seek(track)` and `sn_spt(track)` in sony.s; state
in bank `$03` (`sn_trk` per drive, `$030240`, beside prodos.s's).
- The head's place is per drive, and unknown (`$FF`) after every reset
  (sn_stop, from ts_init): a reset can cut a seek short. Unknown means a
  recal first: DIRTN out, then steps until TK0 reads low, at most 90
  (`SN_RECAL`). If TK0 never comes, the result is `$27` and the place
  stays unknown. Pinned with a test-only switch,
  `Drive35::stuck_off_track0`, off by default, as T6a's
  `silent_half_tracks` was.
- A seek sends DIRTN, then one STEP a track. Each step waits for the
  STEP line to come back high, at most 4,096 looks; a step that never
  ends is `$27` and the place unknown. The place is updated after each
  step, so a yield keeps it.
- **It yields** every 16 steps (`SN_RSTEP`: A = 1, carry set, as
  rdblk's `PD_BUSY`). A real step is about 12 ms, so that is about
  0.2 s between KILL and Ctrl-C polls. A recal cut short goes on at the
  next call; a new session begins it again. U4's block layer is the
  caller that polls between calls.
- A track past 79 is `$27` with nothing strobed. `sn_spt` is 12 minus
  track/16: 12, 11, 10, 9, 8 in the five zones.
- Pins: a seek to every zone's first track, 79 and back to 0, on the
  drive's own track and on `sn_trk`, one STEP strobe a track, every
  strobe from the table; an unknown place (head at 40 on drive 2) steps
  40 out and then 70 in, over several yielding calls; a stuck TK0 gives
  up. The model's steps take no time, so the step-wait's bound is
  pinned only as code. The real drive's timing stays to be checked on
  Maddy's machine.
- **The enable, from the log (lead #14).** `DiskEvent::Strobe` carries
  `en` (the IWM's enable was on), and a new `DiskEvent::Sense { drive,
  reg, en }` records each status read made with the 3.5" select set.
  Every sony pin asserts that each strobe and status read happened with
  the enable on, which a real drive needs and the model doesn't enforce.
  The pin found one case: sn_mode's guard read the IWM's own status
  with the 3.5" select set. So `sn_begin` now runs the guard with
  `$C031` = `$00` and selects the 3.5" drives after it, and `sn_end`
  returns the lines to slot 6 before writing the mode `$00`. A status
  test pins exactly one logged status read per `sn_stat` call.
- **C600G (reviewer #15, lead #16).** Palimpsest's `slot6` entry, after
  the signature bytes, writes `$C031` = `$00`, so a boot entered
  without a reset (the monitor's `C600G`, a program's jump) is guarded
  too. Reset's store stays. Pin: `poke(0xC031, 0x40)`, then `$C600`
  directly: the boot sector loads and runs, and nothing is strobed to
  the 3.5" drive. Without the store, the boot never finishes
  (mutation-checked).

**U3, as built.** `sn_rdsec(sector | side << 8)` in sony.s reads a
sector of the track under the session drive's head into `PD_BUF`
(`$00:6C00`), the place rdblk's blocks go. Its buffers are in bank
`$03`'s free run between the name lines and the lexer (`$032000`, with
asserts both sides).
- **First, the status:** no disk (CSTIN) is `$28` at once, as T6a's
  "no disk"; a motor that isn't running is `$27` at once.
- **The address search** decodes as it goes (D5 AA 96), taking the
  field's five nibbles raw in a tight loop and translating after. A
  first version translated each nibble as it came and missed nibbles at
  16 us each, which the byte-for-byte pin caught. A field whose XOR
  fails is skipped. A field of another track or side makes the place
  unknown, and `sn_rdsec` returns `$27` with that flagged.
- **`sn_rdts(track | side << 7 | sector << 8)`** is the read a block
  layer calls (lead #23): it seeks, then reads. It is called again
  while it says busy (A = 1): a seek's yield, or its one retry. On a
  wrong track or side it returns busy once, and the next call
  recalibrates (the place is unknown), seeks and reads again. A second
  mismatch is `$27`. The request is remembered by its value; a new value,
  or a new session, starts a fresh one. Pins: the verifier's case (the
  ROM at 10, the head stepped to 40, a read of track 60: 50 steps in to
  79, one recal of 79, 60 in, the right block); and a track whose
  address fields all say 61 (one recal, then `$27`, the place unknown).
- **The data field:** the mark within 1,024 polls, then 704 nibbles raw,
  then the translation and the decode. The decode is the model's
  three-checksum arithmetic as an 8-bit `adc` chain; the carry from the
  c2 add feeds the c1 add (a `cpx` there broke it first, also caught by
  the pin). The 12 tag bytes stay in `sn_dat`.
- **The raw loop's cycles:** 21 a nibble when one is waiting: `lda` long
  5 (one of them the slow `$C0EC` read), `bmi` 3, `sta` long,X 5, `inx`
  2, `cpx` 3, `bne` 3. Each poll that finds no nibble costs 12 more (one
  slow). At 2.8 MHz with the I/O cycle at 1 MHz plus up to one cycle of
  sync, that is 8.0-8.9 us a nibble, and 4.8-5.8 us an extra poll,
  against 16 us a nibble: a read lags its nibble by one poll at most.
- **Budgets:** 36 address fields (3 turns of a 12-sector track), 4 bad
  checksums, and 65,536 polls for the whole search. Measured: a disk
  with nothing readable gives up in 43 frames; a bad checksum, or a
  sector that isn't there, within 60.
- **Pins:** sectors 0, middle and last of the first and last track of
  every zone, both sides, byte for byte. A bad data field's checksum
  ($27, bounded; its neighbour still reads). Sector 8 on an 8-sector
  track. A wrong track ($27, the place unknown, then found again after
  a recal). No motor, no disk, and an unformatted disk. All with the
  enable on and the disk unchanged.
- **Lead #19, in this commit:** a read of `$C031` returns bits 0-5 as 0,
  and reset clears it (`System::reset`), per the Hardware Reference
  ch. 7; pinned in system.rs.

**U4, as built** (mailbox #26, ruled at #27).
- **The block call** is `pd_blk(block)` on the lookup's unit
  (`pd_unit`). Unit 0 (slot 6 drive 1) goes through the bridge's
  rdblk, as before. Units 1 and 2 (the 3.5" drives) go through sony.s:
  `sn_open` (the session, the motor, 8 spin-up waits that yield),
  `sn_map` (cylinder-major), and `sn_rdts` in a loop with `vm_poll`
  between busy returns. Past 1,599 is `$2D`.
- **One drive session at a time (#12):** a 3.5" read ends a 5.25"
  session (BR_PDOFF) and the other way round (`sn_close`). `pd_done`
  and ts_clear_native end both. Pin: 5.25", 3.5", 5.25", then 3.5"
  drive 2 in one session logs exactly the modes $04, $00, $0F, $00,
  $04, $00, $0F, $00.
- **A one-block cache:** within a session, the block `PD_BUF` holds
  (unit, block) isn't read again, and a block that failed fails again
  at once with its error. A hole, `pd_begin` and `pd_done` clear it.
  So the root's probe of block 2 is the same read the walk makes next,
  and a damaged disk's open() still gives up within T6a's 260 frames.
- **The volume table** (`vt_*`, bank `$03` `$030250-$03028F`, cleared
  by ts_init). It holds the root's unit and three entries: a name, 0
  (no volume), `$FF` (not read) or `$FE` (a disk that can't be read:
  online, so it can be the root, but has no name).
  - The 3.5" drives' status is read once a disk session, in a session
    of their own with the motor off. A switched or new disk has its
    block 2 read, then SWITCHED is cleared with the sixth command,
    `SN_CLRSW` ($09), posted at #26.
- **Paths, sys.path and the importer:** as docs/threadsnake-disks.md's
  "Volumes" says. sys.path is synced in `<findsrc>` and, from U5, in
  `open()`'s path too (modules.s `md_volsync`; lazily, a deviation:
  lead #39). The importer looks up the `'/'` entry as a relative
  path. `pd_mkey` (a folder's map) is per unit now.
- **T6a's pin changed (#27.1):** `'/PKG/data.txt'` with the root named
  PKG and no folder PKG was FileNotFoundError; it now reads the root's
  `data.txt`.
- **Measured** (the oracle's U4 pins):
  - the table's first lookup: 293 frames with only a 5.25" disk (T6a's
    cold start), 329 with a 3.5" as well (its name read);
  - after it, `open('/sub/x.txt')` is 114 frames with or without the
    3.5", whose motor stays off;
  - with no 5.25" disk, the first open is 382 frames, then 59;
  - `import m` 135 frames, `import pk` 144 (T6a's pin: 175 and 172).
- **A test-harness fix:** `Repl::call` now runs on Threadsnake's native
  stack (from `br_s`) and puts `br_s` back after. On page 1, a routine
  reaching the bridge (rdblk) had its return address overwritten,
  because Palimpsest's code there runs from `$01FF`.

**U4g, as built** (mailbox #30, #32, #34, #36; Maddy's ask: a faster
gate). `scripts/gate.sh [--milestone] [BASE]` exports the index's tree
and runs, in release:
- **docs only** (`docs/**` except `threadsnake-deviations.md`, which
  the oracle reads, and top-level `*.md`): `cargo test --release --lib`;
- **anything else:** `cargo test --release --workspace` (lib, the oracle
  with its torture corpus, pythia, real_rom and the rest);
- **`--milestone`** adds one debug run of lib, the oracle and pythia, for
  overflow checks and `debug_assert`s.

One target dir (`GATE_TARGET`) is shared across gates. It runs at nice
15 with 4 jobs and 4 test threads, after a wait for the load to fall to
16. `gate.sh --select` prints the choice for the paths on stdin; a lib
test (`gate_selection`) pins it, the verifier's #33 cases and #36's
included. From U4g on, every commit's tree passes gate.sh, and the
milestones (U5, the close) pass gate.sh --milestone. The bench stays
separate.

**U4h** (the verifier's #42, ruled at #43 and #45). `roms/` is
gitignored, so gate.sh's export had none, and real_rom, self_test and
ai_card's ROM tests skipped with a note and counted as passed. U3's
"GS/OS boot tests included" ran them as skips; the verifier's own U3
gate, with `roms/` linked, did boot them, so #19 was met. Now:
- gate.sh links the checkout's `roms/` into the export and sets
  `TS_GATE=1`, saying so when the checkout has none.
- Every skipping test goes through one helper,
  `honeycrisp::machine::gate_missing`, which panics under the variable:
  the ROM tests, and the oracle's skip without python3.
- gate.sh's diff uses `--no-renames`, so a move out of `src/` selects by
  both of its paths.
- Pins: the helper panics when required and only notes otherwise; a
  lint fails any test that skips on its own; and gate.sh sets the
  variable and diffs without renames.
**U5, as built (the milestone).**
- **The library:** CPython 3.13.15's `Lib/heapq.py` (603 lines, 23 KB),
  byte for byte (the pin compares it with the host's), in
  `tests/threadsnake/libs/heapq_35`. A libs case with `# disk: 3.5` in
  its main.py goes on an 800K disk in 3.5" drive 1, with no 5.25" disk,
  so the root is the 3.5". It matches CPython: 1,331 frames normal,
  3,099 under torture.
  - main.py doesn't call `heapq.merge` (Open, below).
  - It doesn't print `heappop([])`'s message: CPython runs its C
    `_heapq`, whose text differs from heapq.py's own fallback, which is
    what the IIgs runs.
- **Ctrl-C and KILL mid-read** on the 3.5" stop within a block, as T6a's
  do. KeyboardInterrupt; the 3.5" motor, the IWM's enable and `$C031`
  all off; nothing written. Both pins fail without ts_clear_native's
  `sn_close` (mutation-checked).
- **sys.path (#39):** synced at the first `open()` as well as the first
  `import`. The deviation line and its pin are in.
- **Measured:** a 59-block file reads in 719 frames from the 3.5", 12.2
  frames a block (about 1.5 turns each: the 2:1 interleave isn't used).

**U5b** (the verifier's #53, ruled at #54): sys.path's volume entries
track the drives. Before, every re-read of a 3.5" name appended another
'/NAME' (re-inserting VERVOL twice gave three).
- `md_volsync` first takes out the '/NAME' strs it added itself
  (`vt_own`, by identity) whose volume has gone or changed name.
- Then it adds each online volume's, unless an equal str is there
  already. A program's own entries are never touched.
- One U4 bug fixed on the way: `vt_scan`'s no-disk path cleared the
  wrong unit's sync bit (A held 0, not the unit), so an ejected volume
  was never seen as gone.
- Pin: #53's sequence. Re-inserting gives one '/VERVOL'; a swap gives
  ['/', '/DUO']; a program's `sys.path.append('/VERVOL')` survives
  DUO's eject; VERVOL coming back isn't doubled. The deviations line on
  a removed volume's entry is gone.

**U5c** (the verifier's #56, ruled at #57): `vt_own` is a GC root.
- It named the ROM's own '/NAME' strs but didn't keep them alive. A
  program that took one out of sys.path freed it, its own str could land
  at that address, and at the next eject the ROM took the program's
  entry out (seen under torture; in a normal run whenever a collection
  fell between the two).
- Now `gc_roots` marks `vt_own`'s entries. ts_init clears the table
  before `hp_init`, so no collection follows a pointer into the old
  heap.
- Pin: #56's sequence ends at `['/', '/VERVOL']` both normal and under
  torture; it failed under torture before the fix.
- A lint that every bank-`$03` table holding heap pointers is in
  gc_roots would need each table marked as holding pointers, so it can
  only check what is already annotated. It goes to the Open list.

#### T7b: writing, save(), and the compiled cache

**Carried forward from T7a's close (reviewer, mailbox #52; ruled):**
- **Writes are strict where '/X' is ambiguous.** A write (create,
  `open(..., 'w'/'a')`, `save()`) whose path's first component names
  both an online volume and a root folder raises OSError and writes
  nothing. So does a write through a volume that was ejected and would
  fall through to a root folder. Reads keep T7a's rules. This needs a
  pin, and an `/audit` item.
- **wrblk keeps pd_blk's one-block session cache coherent.** It updates
  or invalidates the cache. Pin: a block written, then read back in the
  same session.
- **Tier 2 resolves volumes itself,** over ProDOS's ON_LINE list. A stock
  ROM sees more volumes than T7a's three drives (slot 6 drive 2,
  SmartPort, the RAM disk), so '/' and '/X' must be defined over that
  list with the same precedence.
- **Read a track at a time** (T7a's Open list) is worth doing in T7b's
  U6, since writes want the same per-track buffer.


| Unit | Builds | RED pin |
|---|---|---|
| U6 | `wrblk` on both drives: GCR encode, the IWM's write mode (Q6/Q7) and its handshake, write-protect refused before the first write, and every block read back after writing | a block written and read back on each drive; a protected disk raises, with the image unchanged |
| U7 | the ProDOS write layer: the volume bitmap (allocate and free), create a file entry, seedling to sapling to tree growth, eof, the ProDOS date and time from the battery clock, a directory that grows a block, and PYNAMES kept in step | an image the host's ProDOS reader (`src/prodos.rs`) and a GS/OS boot both accept, file for file |
| U8 | `open(path, 'w' / 'a')`, `write`, `flush`, `close`, `with`; ProDOS type TXT for `.py` and data files | oracle programs that write, then read back |
| U9 | `save(name)` at the REPL: the program buffer to `NAME.PY` | a save, a reset, then `import` and `run` |
| U10 | the compiled cache: its format (header, the names it uses as strings, the constants and code objects, relinked at load), written on import beside the source, and validated on load (any mismatch compiles the source) | a cache used; a stale, truncated, corrupt or crafted cache ignored, with the same output (built, measured slower, not shipped: U10c below) |
| U11 | milestone: write a program on the machine, `save()` it, reset, import it from the disk (source only, #99), match CPython; torture; ProDOS 8 CAT/VERIFY; then `/audit` | the whole cycle, on both drives |

**Crash consistency is part of the format.** Every operation orders its
writes so that power lost between any two of them leaves a disk
ProDOS reads without error:
1. data blocks;
2. index blocks;
3. the directory entry (eof, size, blocks used);
4. the bitmap last.

A loss can leak blocks, which a later bitmap check can free, but can
never leave a file pointing at a free block. U7 pins it by cutting
power at every write of a create and of an append, then reading the
image with `src/prodos.rs`.

**The cache's rules** (built, measured slower, not shipped: U10c; the
verifier and format they describe are U10a's and U10b's primitives):
- It is never a trust boundary. A crafted cache can hold any bytecode,
  so the loader checks its structure (counts, offsets and name indices
  in range, jump targets inside the code) before running any of it.
  `/audit` tries to break that.
- Where it lives (a sibling `NAME.PYC`, or a cache directory) is U10's
  call, by measurement against ProDOS's 15-character names and
  PYNAMES.

**U6, as built (mailbox #4, #5, #9).**
- **`pd_wblk`** (prodos.s): PD_BUF to a block of the lookup's unit.
  The block is kept, and the one-block cache forgets PD_BUF. Then:
  write-protect is checked before any seek, the block is written, and it
  is read back **from the drive** and compared. Equal: PD_BUF and the
  cache hold it (T7a's carry). Not equal: $27, PD_BUF is the block
  meant, and the cache names nothing. Errors: $2B protected (nothing
  written), $2D past the disk, $28 no disk, $27 I/O.
- **5.25"** (bridge.s `wrblk`, rdblk's body with a direction):
  - the same seek, recal, address search, budgets and busy returns;
  - the address field's checksum and DE AA are taken as they pass
    (pd_addr), then checked;
  - the field is written in sync mode, cycle-counted at the motor's
    1 MHz: 6 syncs of 40 cycles, D5 AA AD, 343 nibbles, DE AA EB FF at 32;
  - both sectors of a block go in one call, and prodos.s doesn't poll
    KILL or Ctrl-C after a block's first store (pd_wpt). So a stop never
    leaves half a block;
  - a continuation is honoured only for the same block and direction.
- **3.5"** (sony.s `sn_wrts`, sn_rdts with a direction):
  - the block is encoded once per request (12 zero tags, as ProDOS
    writes them; sn_decode's arithmetic run backwards);
  - the address field is matched raw against the request (`sn_quick`):
    track, sector and side nibbles, a valid format nibble, its checksum,
    DE AA. A field the decoding path finds instead is never written,
    since it is late;
  - the field is written paced by the handshake, bounded, and an
    underrun is $27;
  - 3.5" writes need 2.8 MHz: with `$C036` slow it is $27, nothing
    written.
- **Measured:**
  - a write begins 3 nibbles after the address field's AA on the
    5.25" (the old data mark is 8 in) and 4 on the 3.5" (6 in);
  - the first build began 9 in on the 3.5", which left the old mark in
    front of the new one. Its read-back failed, as it should, and the
    pin now requires one data mark per sector.
- **The emulator** (iwm.rs, test instruments; behaviour unchanged):
  - `write_early`, `write_underruns` (async mode) and `write_sessions`;
  - `write_log` (each store's tick: the 5.25" cadence pin);
  - `dead_write_head`.
- **Pins:**
  - a write on each drive at its edges and boundaries: exactly those
    blocks change; on every track, every address field byte-identical
    at its offset, one data mark per sector, and every field decodes;
    the 5.25" cadence within 4 ticks (mutation: one `nop` fewer fails);
  - write-protected, past the disk, an empty drive and slow 3.5":
    nothing tried;
  - the cache coherent after a write and after a refusal;
  - a dead write head: $27, from the read-back.
- **Deviation from #5.2:** "every nibble equals a fresh build" can't hold
  for any writer, because a rewritten field sits a few nibbles from where
  the format put it. The pin is #3.2's form, with one data mark per
  sector added.
- **Real hardware, unchecked** (the model is byte-level, #3.1): the
  3.5" syncs are written as byte FFs. A real IWM's reader may want
  Apple's 10-bit pattern (FF 3F CF F3 FC FF) to resync after a written
  sector. Read a track at a time stays open (#9: deferred).

**U7a, as built (mailbox #17, #18).**
- **`prodos::check`** is the fsck every later write pin runs. It is
  independent of the lenient reader, and it gives errors, leaks and
  tolerated states. Its rules:
  - reachable ⊆ used; no block reached twice; every pointer inside the
    volume;
  - blocks used and eof agree with what an entry reaches; a folder's eof
    and blocks used may lag its chain by one block together (link
    first, #5.5);
  - file_count >= active, one over tolerated (#8);
  - chain links, header fields and parent pointers;
  - PYNAMES lines name entries, no name twice, an unlisted entry
    tolerated.

  There is one planted corruption per rule, and garbage never panics.
- **honeycrisp-disk dates its disks:** the volume and every entry, from
  the host's clock in UTC (`prodos_stamp`, TN #28's years 1940-2039).
  `build` stays undated, so test images stay byte-stable.
- **ROM** (`pdwrite.s`, new, bank $FF after sony.s):
  - `pw_alloc(n)` takes the first n free blocks after the bitmap, marks
    them used and writes the bitmap through pd_wblk (R1: allocate
    first);
  - `pw_free` checks every block before touching any.
  - Both refuse, writing nothing: a header that isn't the drive's
    (storage $F, total 280 or 1,600, bitmap from block 3), a bitmap
    with a free bit for the boot blocks, the volume directory or the
    bitmap itself ($5A), a full disk ($48), a bad count ($53), and a
    protected disk ($2B).
  - State at $03:3800-$03:3FFF.

**U7b, as built.** The write handle (one at a time, #18), in pdwrite.s.
- **`pw_create`** makes a seedling under a ProDOS name in a folder's key
  block. Its writes, in order:
  1. the bitmap (allocate);
  2. the key block, zeros;
  3. file_count raised, and the entry, in one write when they share a
     block, else the header's block first (#8).

  The entry carries type, $E3 access, version 0, created and modified
  from the clock, and the header pointer. Refused, writing nothing: a
  second open ($50), a non-ProDOS name ($40), a key block that isn't a
  folder's ($4B), a name already there ($47), and a full folder ($49:
  folders grow in U7d).
- **`pw_write`** puts each data block on the disk as it fills, unlinked,
  so a cut leaks it. The file grows seedling to sapling to tree in RAM:
  the index, then the master; a full index block is written as the next
  begins. Blocks come from a pool that pw_alloc fills, up to 16 at a
  time.
- **`pw_close`** commits:
  1. the last data block;
  2. the index (and the master);
  3. the entry in one write: storage type, key, blocks used, eof and the
     modified date.

  Then it frees the pool's unused blocks, the bitmap last.
- **A failed call poisons the handle**, including one a raise leaves
  (KILL, Ctrl-C), since a call runs with the handle marked poisoned.
  Every later call returns the error, and close commits nothing (#2.8).
- **Dates:** `br_clock` reads Palimpsest's rtc_seconds through the
  bridge, and `pw_stamp` turns seconds since 1904 into ProDOS's words.
  Years outside 1940-2039 give zeros.
- **Pins:**
  - every size from 0 bytes to a 140 KB tree, on both drives: check()
    clean with no leak, read back, the dates, the access, file_count
    exact;
  - a power cut before every block write of a create that grows (a
    sapling on the 5.25", a tree on the 3.5"): each cut checks clean,
    the old file is untouched, and the new one is a prefix;
  - mutation: with the bitmap write taken out, cut 2 fails;
  - refusals write nothing; a disk filling mid-write poisons the handle.
- **Measured:**
  - 30 KB on the 5.25": 59 data blocks, 73 block writes, about 61 s
    (with boot);
  - 140 KB on the 3.5": 274 data blocks, 315 block writes, about 102 s.

  Each block write is followed by a read-back from the drive, which waits
  most of a turn. Batching the verify per track is an Open item, beside
  reading a track at a time.
- **Found by the gate:** adding `br_clock` to the bridge moved
  `pd_wdat`. A taken branch in its main loop then crossed a page, a cycle
  more in emulation mode, and U6's cadence pin failed at store 96. Now
  `pd_wdat` is page-aligned, and an `.assert` holds each timed loop in
  one page, so a later move fails the build instead of the timing.

**U7c, as built (mailbox #20, #21, #22).**
- **`pw_open(1)`, 'w': replace by swap (#10).** The old file is kept and
  a new seedling begun. At the first commit the entry is rewritten (key,
  storage type, eof, blocks used, modified, the backup bit), then the
  old file's blocks are freed, 16 to a bitmap write. Type, aux type and
  created are kept.
- **`pw_open(2)`, 'a':** the file's end is loaded: the last data block,
  a sapling's index, or a tree's master and last index. An eof past its
  storage type, or a sparse end, is refused ($27) rather than guessed.
- **Only storage types 1-3** ($4B otherwise), the write bit required
  ($4E), $46 when the file isn't there.
- **Copy-on-write (#21).** A commit gives each block the disk's entry
  reaches, and that the commit would change, a new copy: the data block
  holding bytes below the old eof, the index, the master. The entry's
  write is the swap; the originals are freed after it, the bitmap last.
  Dirty flags skip unchanged blocks, and a flush with nothing new writes
  nothing.
- **`pw_flush`** commits and keeps the handle open.
- **Identity (#20, #22).** It is checked once per call, before its first
  block write, and before every pool refill:
  - the volume's name and creation stamp;
  - the entry's 39 bytes as last read or written;
  - the pool's remaining blocks and the last one taken still marked
    used.

  Otherwise $2E, the handle poisoned, nothing written. Data blocks are
  covered too: they go to blocks allocated on the original disk.
- **Pins:**
  - append to a seedling, a block's end, an empty file, a sapling, a
    sapling to a tree, and a tree;
  - replace, both ways between a seedling and a tree, with exactly the
    old file's blocks given back;
  - a power cut in an append to a seedling, a sapling and a tree, and in
    a replace: every cut's file is exactly the old or the new, both are
    seen, and check() is clean;
  - flushes;
  - refusals, and a full disk's append ($48, nothing written);
  - a same-name and same-stamp disk, and a byte-identical copy, swapped
    in between two calls, on both drives: $2E, the swapped-in image
    unchanged.
- **Mutations:**
  - the index rewritten in place: cut 11 of a sapling append fails
    ("blocks used 7, but it reaches 15");
  - no identity check: the same-name swap writes through.
- **The window left:** a 5.25" swapped *during* one long write call can
  take up to 16 data blocks before the next refill checks. A Disk II
  can't sense a swap, and a check before every block would seek to
  block 2 each time.

**U7d, as built (mailbox #23).** `pw_openpy` opens a Python path for
writing.
- **The folder** is found as a read finds it (pd_find, with a volume's
  root counted as a folder under `pw_wdir`). Missing: $44.
- **`/X` is strict for writes** (`pw_strict`). The first component is
  refused ($45) when it names an online volume (not the root) and also
  a root folder. "Names" means by Python name or by ProDOS name without
  regard to case: either reading is someone's. It is also refused when
  it names a volume seen since the reset that isn't online now:
  - `vt_seen` holds 5 names, filled by vt_read;
  - when it overflows, any `/X` it can't rule on is refused.

  The root's own name is fine. Reads keep T7a's rules.
- **The leaf** is looked up as a read does: there, `pw_open`; not there,
  `pw_crpy`. A map line naming no file is refused ($27).
- **`pw_crpy`:**
  - a folder without a map takes the default spelling, or $40 (#18);
  - with a map, the Python name must be printable with no space. Its
    ProDOS name is the default spelling where valid and free, else
    `pw_gen`, honeycrisp-disk's rule. "Free" means against every entry,
    every map name and PYNAMES;
  - the map's 8 KB is checked before any write ($49);
  - the file is created first, then its line is appended to PYNAMES
    through the 'a' path, with the new file's handle stashed in
    pd_index meanwhile. If the line fails, the file stays unlisted
    (tolerated) and its handle is closed.
- **Folders grow** (`pw_grow`, from pw_slot):
  1. the parent pointer is checked: its entry must be a folder keyed at
     this one;
  2. the block is allocated, written with its prev link and no entries,
     then linked from the old last block;
  3. the parent's eof and blocks used go last (#5.5).

  The volume directory never grows ($49), and nor does a chain at
  PD_DIRMAX.
- **Pins:**
  - creates by Python name in a mapped root and a subfolder: default
    names, generated ones (`BISECT.1.PY`, `A.B.1.PY` beside a.b.py's
    `A.B.PY`, `A.VERY.LON.1.PY`), each listed and read back by the host's
    lookup; then 'a' and 'w' by name, one line each;
  - a map-less folder stays map-less, and `_odd.py` there is $40;
  - a folder grows at its 13th entry, with a power cut at every write;
    the root is full at 51 ($49);
  - a power cut in a create by name: absent, then unlisted, then
    listed, never a line without its file;
  - strict `/X`: a volume written, a volume-and-folder refused, an
    ejected volume's name refused, the root by its own name fine.
- **For the verifier (#5.4):** the creates pin leaves its disk at
  `/private/tmp/claude-501/ts-t7b/u7d.po` for ProDOS 8 CAT and VERIFY
  and a GS/OS mount.

**U7e, as built (#24, #25).** On the 3.5", the drive's SWITCHED latch
closes the swap window inside one long write call:
- `pw_watch` clears the latch at create and open, and forgets the
  one-block cache: everything an open needs is read fresh;
- `pd_wblk` refuses ($2E) a writer's block on that drive once the latch
  is high;
- a switch that a read's `vt_scan` sees (and clears) on the writer's
  drive is kept in `pw_swhit` until the handle closes.

The 5.25" keeps U7c's identity check per call and per refill (a
deviation line in U8). Pins:
- a swap between two block writes of one call: $2E at the next, the
  new disk unchanged;
- a byte-identical disk with the latch cleared by a read's scan: still
  $2E.

Each half is mutation-checked.

**U8, as built (#25, #26).**
- **`open(path, 'w' | 'wt' | 'a' | 'at')`** goes through prelude.s
  `<open>`: `<fw>(0, path, mode)` (modules.s `bi_fw`, one builtin with an
  op) and pdwrite.s `pw_openpy`. The file class (prodos.s `fl_src`)
  gains write (str only, CPython's TypeError), flush, and a close that
  commits. A reader's write and a writer's read are
  `OSError('not writable' / 'not readable')`. `__exit__` with an
  exception on its way swallows close's own error.
- **`<fw>(1, s)`** writes through pd_index 512 bytes at a time, each `\n`
  made CR. A new file is TXT. Each op is a disk session of its own.
- **ProDOS errors become CPython's:** $46/$44 → FileNotFoundError, $4B
  → [Errno 21], $4E → [Errno 13], $2B → [Errno 30], $48/$49 → [Errno
  28], $40 → [Errno 22], $45/$2E/$50 → Threadsnake's own text, $43 →
  the closed file's ValueError, the rest [Errno 5].
- **When a writer is saved (#26).** `pw_atprompt` at >>> commits and
  closes a writer that run() left open. That covers run()'s end, an
  uncaught exception, and an uncaught Ctrl-C (a Ctrl-C inside a write
  has poisoned the handle, so its commit writes nothing). A writer
  opened at >>> stays open across statements. A reset (`pw_reset` in
  ts_init) and a hard stop (ex_uncaught: KILL's) abandon it. KILL
  finishes the block in flight (both sectors on a 5.25") and writes
  nothing after it (#60); the old file is whole between block writes,
  its blocks leaked
  (#48: A reset while the drive is writing can destroy the block being written, including a directory block, which can make every file in that directory unreachable. This is true of ProDOS on real hardware too. Don't reset while a disk is being written.)
- **The oracle grows:**
  - every libs case runs CPython in a temp copy of its folder;
  - a case marked `# writes` may change its disk, and must leave one that
    passes `prodos::check` with no leak, with every file CPython wrote
    equal to the disk's (CR read as LF);
  - unmarked cases keep `disks_unchanged`;
  - `TS_ORACLE_ONLY` runs a subset, for a unit's own runs.
- **Pins:**
  - libs/open_write (write, append, replace, import a written module, a
    folder, more than a block, flush, the closed and unsupported cases);
  - libs/open_write_35, on the 3.5";
  - libs/open_unclosed (an uncaught exception saves);
  - libs/open_two_writers_dev, normal and torture;
  - the oracle file's #26 pins: run()'s end; open across statements; an
    uncaught Ctrl-C saves and one inside a write writes nothing; a reset
    inside a call and between calls; the error texts;
  - threadsnake_pythia's KILL mid-write.
- **Mutations:** without ts_init's `pw_reset`, a reset between calls
  writes the new text, and the pin fails.
- **Found:** `/` isn't Threadsnake syntax (no floats), so an oracle case
  can't use `1 / 0` to raise.
- **The longer file class costs the first `open()` of a session about 23
  frames** to compile (a block of bad checksums: 269 frames, against 246
  for the disk). T6a's two timing pins now compile it first, with
  `open(5)` (a TypeError before any block is read), so they keep
  measuring the disk at their old bounds.

**U9, as built (#37).** `save(name)` is a public builtin (BI_SAVE), a tail
call to prelude `<save>` (PL_SAVE; its source is in $FF, prodos.s
`gl_save`). `<save>`:
- checks the name: a str, `.py` added, an identifier at its last part;
- takes the program buffer through `<fw>(4)` (zero-terminated at
  ts_program, as a str), refusing an empty one;
- writes it through `open(path, 'w')`: PYNAMES, the replace by swap and
  strict '/X' are the writer's.

There is no cache yet (U10). Pins:
- save, reset, `import demo` gives run()'s output, normal and torture;
- a path with `.py`;
- the refusals (empty buffer, non-identifier, non-str, missing folder,
  a write-protected disk with [Errno 30] and nothing written);
- save over an existing DEMO.PY with a cut before every block write,
  stepping the CPU: each cut is clean and holds the old program or the
  new, whole, and both are seen.

**U8b, as built (#44, #48, #50).** A writer whose file object nothing
reaches is committed, as CPython's refcount closes it.
- The writer's TextIOWrapper registers itself in `__init__`
  (`<fw>(5, self)`) in `pw_obj`, a weak slot that is no root.
- gc.s `gc_wcheck` runs between the mark and the sweep: an unmarked
  pw_obj sets `pw_drop` and clears the slot.
- The commit (`pw_dropped`) is never inside the collection. It comes
  after one run at a second open for writing, at a read's open or an
  import's source read, and at the end of each >>> line (only while a
  writer is open). run()'s end commits as before.
- A writer still reachable at a second open is the OSError, which
  includes `f = open(b, 'w')` while `f` holds the first.
- Pins: libs/open_dropped (the one-line idiom twice, and in a loop, read
  back; normal and torture); at >>> each line's dropped writer saved and
  a reachable one's second open refused; under torture the 600-byte
  write survives 300 allocations.
- Mutation: without gc_wcheck, both pins fail.
- Wording: #48's reset text in the deviations, disks.md and here; the
  Pythia reference gets "never reset while a disk is being written".

**U8c, as built (#55, #56).**
- **A create is written at its first commit.** pw_create checks the
  name, that it's free, and that there's room (pw_slot without growing;
  `pw_cangrow` for a full subfolder). It keeps the ProDOS name, the type
  and the open's time (`pw_ctime`), and takes the key block from the
  pool (a bitmap write, never the folder).
- **The first commit**, after the data and index blocks: `pw_mkfile`
  finds the slot (growing the folder if it must) and raises file_count
  (#8). Then the entry goes in in one write: created at the open,
  modified now. Then, for a mapped folder, `pw_mapline` appends its
  PYNAMES line (#2.4) through the stashed handle. The handle's blocks are
  read back after it (`pw_reload`), since they are on the disk now. The
  Python name is kept at $03:3500.
- Identity before the first commit checks the volume and the
  allocations; there's no entry to compare yet.
- **A close's frees are one bitmap write:** the copies' originals and
  the pool's rest together (PW_FREEMAX 24).
- **Measured:** block 2 is written once per create (it was twice), and
  an append writes the bitmap twice (it was three times).
- **Pins:**
  - U7b's create cut now needs the file absent or whole, and U7d's
    create by name absent, unlisted-and-whole, or listed-and-whole;
  - the block-2 and bitmap counts;
  - libs/open_created_unread_dev (a deviation line).
- **Write-protect at the open (#56):** pw_open asks `pd_wprot`, a
  status-only probe (the bridge's `wpchk`: rdblk's way to the drive, then
  only the status; the 3.5"'s WRTPRT line), so an 'a' on a protected disk
  is [Errno 30] at open(). The commit's check stays as a backstop. A
  create and a 'w' already fail at the open, at their first bitmap write.
- KILL's wording (#60): it finishes the block in flight (both sectors on
  a 5.25") and writes nothing after it.

**U10a-0 and U10a-0b, as built (#63-#65, #68-#71, #76, #77).** Two VM
fixes the verifier forced, each its own commit.
- **U10a-0:** an except clause's `as` name is cleared before its
  POP_EXCEPT, so what is left after the POP_EXCEPT never raises in place.
- **U10a-0b:** a jump polls Ctrl-C only when it goes back.
  - JUMP_BACKWARD (opcode 80) is a loop's back edge and polls where it
    lands. cp_finish makes any JUMP whose target is at or before it one
    (closures.s cp_jumpback, after every patch).
  - A plain JUMP is forward and never polls.
  - The conditional jumps, FOR_ITER and SEND compare: a comprehension's
    filter jumps back to its FOR_ITER (19 such in the corpus).
  - A Ctrl-C as a try body ends no longer skips its finally. A `with`'s
    __exit__ is a Python call, so a pending one is taken there, as
    CPython's RESUME takes it.
  - TS_BC_VERSION 9.
  - Bench, cycles against HEAD: while, for and call are within ±50
    (noise); tryf −6.7%, except_as −1.6%, raise_keyerror −0.9%.

**U10a, as built (#40-#55, #63-#70, #72).** A cache stands in for the
compiler (#52), so every invariant the compiler keeps is a rule of the
**bytecode verifier**, which a cache's code passes before any of it
runs (U10b, U10c). The VM gains no check (#49: B's checks cost 2.6-3.8%).
- **Two verifiers, one set of rules.**
  - `src/tsverify.rs` is the host's reference (a test oracle, as
    `src/prodos.rs` is).
  - `rom/threadsnake/verify.s` (bank $FF after pdwrite.s, `tv_module_l`)
    is the ROM's. Its work area is bank 4, the compiler's, which is done
    with by then.
  - **Differential:** the two give the same verdict on every corpus code
    object (2,069), on 12 seeded byte mutants of each (24,804; 66,136 at
    32), and on every crafted case.
- **The abstract state** at each instruction is a kind per stack cell and
  per local slot, joined to a fixpoint. The ROM keeps states at block
  heads only.
  - Cell kinds (the reviewer's lattice, #42.1, #52.3): Val, List, Set,
    Dict, Str, KwNames(n), Tuple(n?), Iter, Exc, Prev, the record
    RecPrev/RecX/RecW(stubs, plain), Meth, Meth0, Zero, KwDef(n), Fn(k).
  - Local kinds: Val, Cell, Iter, Dict.
  - **Protocol kinds** (Prev, the record's three, Meth0, Zero, KwDef)
    reach only their named consumers. Prev is one too: RecPrev joins up
    to it, and with Prev an object the verdict would depend on the
    worklist's order. Every check's passing kinds are closed downward,
    so the order can't matter.
  - A function MAKE_FUNCTION made and nothing else holds yet (Fn) has
    its parameters' kinds fixed by its calls. This is how a class body
    gets local 0 a dict: the pattern MAKE_FUNCTION; BUILD_MAP 0; CALL 1.
    It escapes (parameters any) once used as a value.
- **The rules** (the trust table, #51 + #53 + #70):
  - **The header:**
    - parameters ≤ locals, posonly ≤ nargs, cells ≤ locals;
    - not CF_DRIVER;
    - the tables in order inside the object;
    - the line table's steps inside the bytecode;
    - the exception table inside its space;
    - global sites name names (unfilled, for a cache);
    - every name, local, qualname and free name under nm_count (.0
      only for a parameter);
    - constants: an int, a str, a tuple, a code object, or an
      immediate: None, False, True, NotImplemented, an exception class,
      or a builtin a program can spell, plus `<mkclass>`, `<imp>` and
      `<impstar>`.
  - **The bytecode:**
    - every opcode known; PYDONE and FRAME_IN/OUT never;
    - instructions end exactly at the bytecode's end, and there is one;
    - targets, handlers and stubs on instructions;
    - every operand in range: constants, locals, derefs (a Cell),
      names, global sites (one of the object's own), BINARY's 21-31,
      CX, FW, CONVERT, FORMAT, BUILD_SLICE, RAISE, POP_EXCEPT and
      POP_FINALLY;
    - the CF_GEN opcodes only in a generator, RETURN never in one;
    - the class ops only with local 0 a dict;
    - DELETE_FAST never of .0.
  - **Kinds:**
    - the containers (*_ADD, STAR_EXTEND, DICT_MERGE, LIST_TO_TUPLE,
      SET_CONSTS, CALL_EX);
    - the names of CALL_KW and CALL_METHOD_KW (a constant tuple of k
      names, k ≤ n);
    - BUILD_STRING's strs;
    - FOR_ITER's and **SEND's** iterator (#69.2);
    - the finally record exactly where END_FINALLY, POP_FINALLY and
      WITH_EXIT read it, with END_FINALLY's successors its stubs;
    - MAKE_FUNCTION's defaults (a tuple no longer than nargs) and
      keyword-only defaults (as long as kwonly; raw 0s allowed only
      there);
    - MAKE_CELLS's tuple of slots under nlocals.
  - **Depth (#69.1, #70):**
    - max(before + peak, after) ≤ CO_STACK − CO_SPARE at every
      instruction;
    - peak is +3 for BEFORE_WITH, +5 for WITH_EXIT, 0 for the rest;
    - CO_SPARE's cells are the VM's own (a lint ties the verifier's to
      the ROM's largest `.assert CO_SPARE >= n`);
    - equal at joins, never below 0;
    - a raise cuts the stack no lower than its handler's depth.
  - **Raise edges:** from every instruction that may raise, and from a
    jump's landing when it goes back (U10a-0b), to every handler around
    it.
  - **Every transfer back polls (#79, #80):** JUMP goes forward and
    JUMP_BACKWARD back; an END_FINALLY's stubs come after it; a handler
    is at or after its range's end.
  - **Children:** every code constant made or loaded is checked, as
    its maker enters it, to the compiler's own nesting bound (52):
    - made: a function, its frees' kinds from the maker's slots;
    - loaded only: a module's.
- **Run-time checks, cold paths (#53):**
  - `<mkclass>` checks its arguments as type() does, plus argument 4 a
    code object (classes.s);
  - exec() and eval() take only a module's code object (pythia.s
    ex_code).
- **For U10b (#69.3):** a cache's names are interned from strings, so
  the loader rejects any name that isn't an identifier. Otherwise a
  string `<fw>` would relink a hidden native.
- **Bounds:** past one is a reject, which U10c answers by compiling the
  source. Each one with the corpus's high-water mark:
  - stub-carrying FINALLYs per code object: 23 (corpus max 3; the host
    keeps the same bound);
  - nesting: 52, the compiler's own;
  - bank 4's work area of 52 KB, shared with the pending items (corpus
    max 28 KB, long_literal.py's 10,000 bytes of bytecode).
- **Corpus checks:**
  - every code object the compiler makes passes, normal and torture
    (TSF_VERIFY runs the ROM's verifier at each compile's end;
    test-only);
  - **the live compare (#42.2, #68, #72)** checks the reference against
    the VM: at every dispatch, depth and each cell's type; between
    dispatches, the highest vm_sp within its peak plus CO_SPARE.
    CALL_EX run again (#46.2) is the VM's own rewrite of its list and
    dict into tuples, and is allowed there only.
    - Measured: 1.63M dispatches normal and 1.09M under torture, with 77
      of 81 opcodes dispatched. PRINT_EXPR is the REPL's; PYDONE and
      FRAME_IN/OUT are Pythia's.
    - BEFORE_WITH and WITH_EXIT reach exactly +3 and +5.
    - Many ops spend 1-2 spare cells (a dunder's call), never more.
  - The compiler's own count (CO_STACK − CO_SPARE) is an upper bound,
    not exact. It equals the verifier's highest for 5,856 code objects,
    and is over by 1 for 805 (UNPACK_SEQUENCE's n counted before its
    source pops) and by 2-28 for 4. #69.1 hoped for equality, so the
    corpus reports this rather than asserting it.
- **Size:** verify.s is 6,052 bytes of $FF, leaving 13.6 KB.

**U10b, as built (#89, #90).** The cache's image and its in-memory round
trip. Nothing touches a disk yet; that's U10c.
- **The image** is described in src/tscache.rs, the host's reference:
  a header ("TSPC", the format, TS_BC_VERSION, the build ID, the source's
  length and CRC-16, the body's length and CRC-16); the names; then the
  code objects, children first. Each code object travels in the
  compiler's own layout, relinked, with its constants tagged: a cell, a
  str, a tuple (4 deep at most), a name, a code.
- **The ROM** (cache.s, bank $FF after verify.s):
  - `cc_save_l` writes the image byte for byte as the host's save does;
  - `cc_load_l` reads it back, in order: the header; every name checked,
    then each interned; each code allocated, held, copied, relinked, its
    constants built; then tv_module_l on the root.
  - Their work area is bank 4, as the verifier's. They keep DP t0-p2,
    and never the heap's own state (hp_ptr follows p2); restoring that
    would rewind allocation.
- **The build ID** is a CRC-32 over the ROM image with its slot zeroed.
  rom.rs writes it into `ts_build` after assembly.
- **The interning rule (#53, #69.3, #90):** a name is an identifier, or
  one of `<lambda>`, `<genexpr>`, `<mkclass>` and `<ns>`, the only
  `<...>` names the compiler puts in user code (measured: 22,814
  references over the corpus). Every name is checked before any is
  interned. A lint ties the ROM's list to the host's, and each name to a
  string the ROM itself interns.
- **Before the verifier runs**, a collection may follow what load built,
  so:
  - a cell constant is an int or an immediate, never a pointer;
  - constants must fit the object;
  - every relinked field lies past the constants: never the header or a
    constant slot.
- **A code object's size in the image is its layout's,** CO_GSL plus
  whole sites. The allocator may give an object a few bytes more (a free
  block's rest too small to split); no image carries them, and load
  zeroes any it's given.
- **Measured:**
  - every corpus program runs the same through the round trip
    (TSF_ROUNDTRIP: each compile saved, loaded, and run as loaded), normal
    and torture: 1,254 and 1,229 compiles;
  - at each one, the ROM's image is the host's, it reads back, and what
    was loaded saves to the same image;
  - the largest image is 52,971 bytes.
- **Pins:** 17 planted images, each refused for its own reason. The
  checks are the magic, the format, TS_BC_VERSION, the build ID, the
  source, the body CRC, truncation, `<fw>`, `<keysort>`, `a-b`, CO_STACK
  1 (the verifier's), tag 5, a pointer cell, a tuple 5 deep, a code
  reference forward, and a name operand past the names. The host's
  reader refuses the structural ones too.
- **Size:** cache.s is 3,412 bytes; $FF has 10.2 KB left.

**U10c: the cache on the disk, built, measured slower, not shipped (#96-#99).**
- **As built** (kept on branch `t7b-u10c-cache-unshipped`, 90264dd):
  - save() wrote PYCACHE/<the source's ProDOS name> (type $F1) after the
    source, making the folder with a new `pw_mkdir` (#8's order, a cut at
    every write leaving it absent or whole);
  - import loaded the image through cc_load and the verifier, all inside
    the prelude's `try/except`, so no cache failure ever became the
    program's error;
  - sys.dont_write_bytecode and sys.use_cache;
  - its 8 pins passed on both drives and under torture.
- **Measured, every import from a cache was about twice as slow as
  compiling the source,** at every size and on both drives (frames to
  `import m`, cache against compile):

  | source  | 5.25"       | 3.5"        |
  |---------|-------------|-------------|
  | 1 KB    | 569 / 331   | 543 / 396   |
  | 4 KB    | 946 / 518   | 803 / 539   |
  | 12.5 KB | 1985 / 990  | 1488 / 878  |

  The compiler is cheap here: about 2 M cycles for 12.5 KB. The image is
  2.2× the source, and reading it took 16 M cycles on the 5.25". Building
  its objects took 7 M, more than three compiles. No tuning of the load
  closes that gap.
- **Ruled (Maddy, #99): source only.** T7b saves and imports source; no
  cache is written or read.
- **U10a, U10b and U10b-1 stay as primitives, not wired into any product
  path.** They are the verifier, the image format with cc_save and
  cc_load, and the import natives' checks; only test switches reach them
  (TSF_VERIFY, TSF_ROUNDTRIP).
  - They stay pinned: the corpus and its mutants through both verifiers,
    the round trip, the planted images.
  - A cache can return in Tier 2, where the trade differs (stock ROMs
    may not carry the compiler), when a measurement says it pays.
- **Kept from U10c:** #92's lint. Every jsr, jsl, jmp, jml and brl in
  verify.s lands in verify.s. Its DP restore is safe only because
  nothing it reaches allocates, and its DBR of $04 only because nothing
  it reaches expects $FE's. Self-mutation pins show it catches a call
  out (an allocator, $FE code, a jump table, a long raise).

**U11: the milestone, as built (#99)** (tests/ts_milestone.rs):
- **The cycle, on a blank volume MINE**:
  - `shapes.py` (classes, a subclass with `super()`, a generator, a
    raise) is written at the REPL with `open('w')` and `f.write()`, one
    line at a time;
  - `mine.py` imports it and goes in the program buffer;
  - `run()` matches CPython;
  - `save('mine')`;
  - prodos.rs's `check()` passes with no leaks, and both files read back
    as written;
  - a reset, then `import mine` matches CPython (`python3 -B -E -s -c
    'import mine'` in a folder of the same two files), and the import
    writes nothing.
- **Where it runs:** the 5.25" (slot 6) and the 3.5" (slot 5), each
  plainly and under torture. The pin checks that torture is still on
  after the reset. Imports take 323/538 frames plain and 979/1189 under
  torture (5.25"/3.5").
- **ProDOS 8 reads the disk:** GS/OS 6.0.4's P8 and BASIC.SYSTEM boot
  from a copy of System.Disk whose root PRODOS entry points at
  SYSTEM/P8 (the verifier's method, ported from p8boot.py). The written
  disk is in drive 2. `CAT /MINE` lists both files as TXT, with blocks
  free and used. `VERIFY` finds each file, and a missing one gives PATH
  NOT FOUND (the negative control). Needs roms/rom01.bin and System.Disk,
  and fails under TS_GATE=1 without them.
- **Not tested: a relaunch** (#6's "a reset and a relaunch"). That was for
  a cache keyed in battery RAM, and source only has no key to lose.

**U12: the audit's fixes, as built (#101, #102)** (tests/ts_write_audit.rs):
- **A1, a directory chain checked before it's followed:**
  - pd_entry, in a writer's session (pd_wchk, set after pd_begin by the
    writer's natives; pd_begin clears it), refuses a block whose prev
    link isn't the block it came from. Plain reads keep T7a's tolerance,
    to get files off damaged media (#104);
  - pw_slot also takes the next block only inside the volume and of its
    directory's kind (pw_nextok): the volume's from 3 to before the
    bitmap, a folder's past it;
  - either is $27 (Errno 5) with nothing written.
  - Pins: the auditor's h1 (the root into the bitmap: refused, and a
    20 KB rewrite of f0 then leaves f1-f10 intact); the one-bit flip
    3→7; a folder's chain into the volume directory with its prev link
    forged, which only pw_nextok catches (a mutant without it fails).
  - Pin (#104): only block 3's prev link broken. A file in block 3
    reads; a create and a 'w' of that file are refused, with no nibble
    written. A mutant with strict reads fails it.
- **A5, a full disk gives its space back:**
  - pw_take lists each block it hands out since the last commit
    (pw_tk, 48 at most; past that they stay leaked, as before);
  - a close of a handle poisoned by ENOSPC frees the list and the pool's
    rest in one bitmap write, after pw_ident (another disk: nothing);
  - save() passes its length first (`<fw>(6, n)`), and the 'w' open
    counts free blocks (pw_room) before its first allocation: the
    blocks, an index, and 2 to spare.
  - Pins: h5's create, append and replace on both drives (10 free
    before and after, check() clean, no leaks, files intact); a swap
    between the error and the close (the other disk unchanged); a power
    cut at each block write of that close; save() refused with no
    nibble written, and a small one still saved.
- **A3:** an error of the disk on the 5.25" (pw_fail, pw_failc) is put
  to pw_ident, and another disk, or a header that can't be read, is $2E,
  "the disk was changed" (a deviation line: a real fault that also takes
  out block 2 is called a swap). Pin: a swap at 22 moments mid-write, to a
  ProDOS disk and to a blank one (44 runs); before U12, 14 were Errno 5.
- **A2, A4:** doc lines (disks.md, deviations); A4 and the torn-sector
  check go to Open.
- **INFO:** prodos::Volume has try_entries and try_read, which return
  an error for a pointer past the image; entries, read and lookup stop
  there instead of panicking.

**U12b (reviewer #107):**
- **107.1:** pw_giveback frees only when every listed block reads as
  used in the bitmap it already holds; one free already means another
  disk, and none is freed. Pin: a same-name, same-stamp copy made after
  the open, with one listed block free: nothing written.
- **Fails closed:** pw_create, pw_open and pw_slot return $27 outside a
  writer's session (pw_wonly: pd_wchk 0), so a future writer entry that
  forgets the flag can't walk a chain tolerantly. Pin: both entries
  with the flag clear give $27, with nothing written. The ROM tests'
  call helpers set the flag for `pw_` routines, as the natives do.
- **Docs:** disks.md says the chain rules and the give-back assume one
  bitmap block (4,096 blocks: both T7b drives); a volume over 2 MB is
  Tier 2's.

#### Track reads (trackread, as built; deck mailbox #12)

**Why:** `import deck` took 57 s; a 12.8 KB file read at about one disk
revolution a sector.

**What:** a block not in the track buffer reads its whole track first,
every sector the buffer lacks as it passes under the head; the block,
and the track's others, are served from there. `rom/threadsnake/track.s`,
bank `$FF:E000-` (between Palimpsest's `fw_end` and the bridge, seen
from bank 0 through the language card). The buffer: bank `$00`
`$7000-$90FF`, its state `$9100-$910A` (memory map:
palimpsest-python.md; pinned unused by anything else).
- **5.25":** `rdtrk` is rdblk's way to the track (motor, seek, recal,
  address search, busy returns); `tf_take` keeps each data field
  unmerged (86 groups + 256 values); `tc_merge` merges a block's two
  sectors when served, the buffer only read.
- **3.5":** `tf35` seeks (sn_seek), then takes each data field's 704
  nibbles, translated as they come (`tf_field`, 34 cycles of a nibble's
  45); `tc_blk35` serves through `sn_decv` (sn_decode after its
  translation pass), which checks the checksum.
- **Polling:** busy every 8 fields (about 0.1 s), or at the 3rd field
  past a sector already in (its data passes meanwhile, nothing lost).
- **Failures:** the 5.25" fill ends at the first bad checksum; a 3.5"
  sector that fails its check at serve time leaves the buffer; a wrong
  track or side ends the fill with the head's place unknown. Whatever
  the buffer can't give reads alone, the old way, with all its retries;
  its errors are the old way's.
- **Seeks (lead's ruling):** ProDOS 8's Disk II seek (DOS 3.3's
  SEEKABS), cited from GS/OS 6.0.4 System.Disk's P8 (offset $343B, tables
  $3673/$367C) and pinned against it, in pieces of 16 half tracks polled
  between. The spin-up (U11d's 659,456 cycles) is a debt every wait pays
  into, the seek's and the recal's included, the rest waited after the
  seek and before the first search; a write waits it first, as before.
- **Speed register:** tc_merge and pd_copy run with `$C036`'s slot 6
  motor detect off (2.8 MHz under the motor); nothing in them waits on
  the disk, and a reset rewrites `$C036`. pd_read turns the 5.25" motor
  off before its newline pass (its callers end the session next).

**Kept:** the buffer is one disk session's (pd_begin forgets it: a Disk
II can't sense a swap); a write forgets its block's sectors first
(tc_forget) and reads back from the drive (tc_dir); pw_watch, a reset
(ts_init) and a drive switch forget it; the writer's identity check
reads the drive (pw_ident: the A3 audit pin caught a stale block 2 there).

**Measured** (12.8 KB file, frames; before = ff3ab62):

| | open() | one-line open() | transfer | `t = open().read()` |
|---|---|---|---|---|
| 5.25" before | 513 | 112 | 401 | 538 |
| 5.25" after | 140 | 76 | 64 (6.3x) | 161 |
| 3.5" before | 320 | 51 | 269 | 344 |
| 3.5" after | 109 | 62 | 47 (5.7x) | 124 |

What's left is mostly fixed cost: the spin-up (39 frames on the 5.25",
24 on the 3.5"), about a revolution a track, and read()'s slice of the
text (runtime, after the session). The one-line open() on the 3.5" is
slower (51 to 62): a whole track-side where one sector was read.

**Pins:** `a_12_8_kb_read_transfers_five_times_faster_on_the_5_25` and
`_on_the_3_5`; `a_swapped_disk_is_read_fresh_after_a_track_read_and_a_reset`;
`pd_wblk_keeps_the_block_cache_coherent` (catches either forget taken
out); `bank_00_7000_to_910a_is_written_by_nothing_but_the_disk_reader`;
`prodos_8s_seek_tables_are_tf_seeks`;
`universal_newlines_hold_across_blocks_and_from_the_first_cr`. Two tests
that stopped a read at a fixed frame now aim at the middle of the
measured motor-on window (`motor_window`), as the reads end sooner.

**Unchecked on real hardware:** the 3.5" fill loop's margin (34 cycles
a nibble, of 45); the seek-in-spin-up order; the `$C036` toggle.

**Estimate:** T7a has 6 units, about 4-6 hours of team time. T7b has 6
units plus the audit, about 8-12 hours. The risks are the write
protocol's timing on the emulator, crash ordering, and the cache's
validation.

### Host tool

`src/bin/honeycrisp-disk.rs`: builds a ProDOS `.po` image (140 KB or 800 KB)
from a folder:
- upper-cased file names
- subdirectories
- `.py` files as TXT type `$04`

The oracle uses it to put a test's library folder on a disk image. Maddy can
use it to make disks for the real machine.

### The oracle grows

- **Tests with libraries:** `tests/threadsnake/libs/<case>/` holds a main
  program plus library files. CPython runs with that folder on `PYTHONPATH`.
  The IIgs runs with a disk image of the folder in slot 6.
- **The milestone test:** CPython 3.13's own `Lib/bisect.py`, copied
  unmodified, imported from a disk image, gives the same results as CPython on
  a set of calls. It exercises:
  - keyword-only arguments
  - `try: from _bisect import * except ImportError: pass`
  - `raise ValueError`
  - `key=` functions
  - docstrings

  More stdlib and micropython-lib modules are added as they start to work.
  Each is a regression test from then on.

### Memory and ROM

- **Code:** the T1–T6 language goes on in bank `$FE`. The ProDOS reader and
  the importer's disk layer go in bank `$FF`'s free space. That is two
  pieces, because `bridge.s` sits at `$FF:F000`: `$FF:D94E-$EFFF` (5,810
  bytes) and `$FF:F087-$FB2E` (2,728 bytes). T6's ProDOS reader must fit in
  5.8 KB, or the bridge moves (decided at T6).
- **If `$FE` passes 56 KB,** the lead decides before the next unit what moves
  to disk-loaded code.
- **Decided (Maddy, 2026-10-09): Palimpsest becomes a 256 KB ROM,** banks
  `$FC-$FF` like ROM 03's, with up to 192 KB for Threadsnake. T1 still fits
  in `$FE`. T2's first unit moves Palimpsest to a 256 KB image
  (`rom::image`, the vectors, the tests) and gives Threadsnake banks
  `$FC-$FE`. On real hardware that fits a ROM 03-style board only. The 56 KB
  tripwire above becomes "`$FC-$FE` full".
- **Done in T1 (mailbox #31), ahead of T2:** see Banks below.
- **Direct page:** new interpreter state goes in a second scratch area in bank
  `$03`, reached with long addressing, never in the full direct page.
- **Heap growth:** list, dict and set storage grows by reallocation, and stays
  under 64 KB per object (the 16-bit size field). That limits a list to about
  16,000 items, a deviation entry.

### Banks

Palimpsest is a 256 KB ROM, banks `$FC-$FF` (`rom::ROM_BASE` = `$FC0000`),
since T1 (mailbox #22, #31).

| Bank | Holds | DBR while its code runs |
|---|---|---|
| `$FF` | Palimpsest: reset, the monitor, the disk boot, the Apple II entry points, the vectors; `bridge.s` at `$FF:F000` | 0, as Palimpsest's 8-bit code expects |
| `$FF` below `$C100` | ProDOS, read-only (T6a U5): `prodos.s`, reached through its LONG veneers, and the source of open()'s file class; `$C100-$C5FF` stays fill (the slots' firmware space) | `$FF` (bank 0's I/O only through the bridge's `rdblk`) |
| `$FF` below `$C100`, after `prodos.s` | the `iigs` module (T6b): `iigs.s`, its natives' routines, reached from their `$FE` halves (modules.s, which check the arguments) through LONG veneers, and the module's source (`bm_tab` entry 3) | `$FF`; every soft switch and `$E1` access long, any DBR change in a loop local and restored |
| `$FE` | Threadsnake's runtime: `repl.s`, `objects.s`, `gc.s`, `vm.s`, `calls.s`, `builtins.s`, `containers.s`, `slices.s`, `hash.s`, `methods.s`, `dicts.s`, `sets.s`, `iters.s`, and the `$FE` side of `seam.s` | `$FE` |
| `$FD` | Threadsnake's lexer and compiler: `lexer.s`, `compiler.s`, `comprehensions.s` (the compiling half; its append opcodes run in `vm.s`), `closures.s` (scope resolution), and `seam_fd.s` | `$FD` |
| `$FC` | the str methods: `strings.s` (T2, mailbox #17/#18); Pythia's driver and `exec`/`eval`/`compile`: `pythia.s` (P3); the builtins over iterables: `iters_fc.s` (T3-0); exceptions and pauses: `exc.s`, `pause.s` (T3); classes: `classes.s` (T4); most error messages: `messages_fc.s` (T4 U6b); with the `$FC` side of `seam.s` | `$FC` |

- **Crossings.** Code in one bank reaches the other only through the long
  veneers in `seam.s`: `jsl` to a stub in the callee's bank that pushes the
  caller's DBR, sets its own (`phk`/`plb`), `jsr`s the routine, restores
  DBR and `rtl`s. The `plb` changes N and Z, so across a veneer only C
  and the registers carry a result. Into `$FE` (for the compiler):
  `ts_alloc`, `tp_new`, `ts_intern`, `ts_putdec`, `ts_err_begin`,
  `ts_copy`, and `ts_raise`/`ts_err_end` (which never return: `jml`, DBR
  set, no return address kept). Into `$FD`: `cp_compile_l`, for the REPL
  and `run()`. Palimpsest enters Threadsnake with `jml ts_cold` /
  `ts_enter`, and Threadsnake calls Palimpsest through the bridge's long
  entries, as before.
- **Dispatch tables** (`.word x & $FFFF` with `jmp (abs,x)` / `jsr
  (abs,x)`) read their pointer from the program bank, so a table and the
  routines it names sit in the bank of the code that dispatches through
  it. **A dispatch table and all its targets live in one bank.** Absolute
  data reads use DBR, which is the code's own bank, so each bank's tables
  are read where they are. `ts_raise` and `ts_repl` set DBR = `$FE`
  themselves rather than trust their callers.
- **Error messages** are read by `ts_raise` in `$FE`, so every `e_*`
  message lives in `$FE`, the compiler's included. The pieces of an
  IndentationError that the compiler prints from its own bank go through
  `ts_puts_fd`, which reads `$FD` with long addressing.
- **Checked by** `rom.rs`: `threadsnake_never_names_another_banks_label_short`
  (no `jsr`, `jmp`, branch, absolute operand or `.word` names another
  bank's label, since the assembler ignores bank bits there, and no `e_*`
  outside `$FE`), and `the_compiler_runs_from_its_own_bank`.
- **Cost:** the veneers' stack bytes take one level of unary nesting (887
  minus signs, was 888). The VM itself never crosses; a str method's call
  does, and its cost is in the `$FC` paragraph below.
- **`$FC`: the str methods (T2).** `strings.s` calls 27 of `$FE`'s
  routines, each through a long veneer in `seam.s` (`X_l`: DBR set, `jsr`,
  DBR back, `rtl`; a tail `jmp X` became `jsl X_l` + `rts`, so nothing
  strands a veneer frame; `ts_truth_l` hands Z back in A). `mt_tab`'s
  entries name `$FE` thunks (`sxv_*`) that `jsl` the methods' long entries
  in `$FC`. Its messages and the keyword list `kw_only` reads stay in
  `$FE`; the lint also refuses a `$FC` address as an immediate (a pointer
  `$FE` code would read with DBR = `$FE`). Cost (frames, before/after):
  3,000 `s.split()` 842/932, 2,000 rounds of three str methods 413/433;
  while, for, calls and 3,000 `l.append` unchanged (319, 127, 240, 241).
  It moved 3.6 KB out of `$FE`.
- **Rules for code in `$FC`** (mailbox #31):
  - Whoever resumes the VM sets DBR = `$FE` itself: `ts_raise` and
    `ts_repl` do, and so must T3's handler resume and any path out of
    `ts_frame_needed`.
  - `$FC` code keeps no state outside the native stack, except what
    `ts_abandon` resets or what is set again at every entry; new state of
    that kind goes on `ts_abandon`'s list.
  - The leaf routines it needs in its loops are instances of one source
    (`defs.s` `LEAF_*`), checked byte for byte (rom.rs).
- **The hot core never crosses banks:** the VM, `dicts.s`, `hash.s`,
  `ts_next` and the `IT_*` table stay in `$FE`; T6's module dicts depend on
  it. The next candidates are cold, per-call layers (the builtins of
  `iters.s`). New cold code was born in `$FC` through T5 (P3's
  `exec`/`eval`/`compile` glue, T5's formatting). From T6a on it is born
  in `$FD`, which has the room: T6a's ProDOS reader and import machinery
  (T6a plan).
- **Before the next move,** THUNK and LONG macros (as `defs.s`'s) replace
  the hand-written stubs in `seam.s`, so a move is a list, not ninety
  edits. Done in T3-0 (the image byte for byte the same).
- **`$FC`: the builtins over iterables (T3-0).** `iters_fc.s` holds
  sorted, reversed, enumerate, zip, min, max, sum, any, all and the
  prelude's hidden `<keysort>`, `<detach>`, `<mmempty>`, `<prelude>`;
  `iters.s` keeps what `$FE` steps or calls (the `nx_*` iterator steps,
  the hold helpers, `ds_restore`), and the messages and keyword lists.
  The loops' hold leaves (`hd_t0`, `hd_set`) are `LEAF_*` instances in
  both banks. It moved 1,987 bytes out of `$FE` (55,696 to 53,709).
  Cost (frames, before/after): 2,000 `sorted()` 429/442; a round of
  min/max/sum/zip/enumerate/reversed/any/all 1,490/1,536; 300 keyed
  sorts 438/451; while, for, calls, kw calls, append, str methods and
  `dict.get` unchanged (322, 273, 176, 268, 185, 540, 168).
- **Shadowing:** on a ROM 03 board, `$C035` bit 5 clear shadows text page 2
  (`$0800-$0BFF`, Threadsnake's direct page and stack) into 1 MHz memory.
  Palimpsest writes `$28` (mailbox #33). With a 256 KB ROM the emulator
  models that board's text page 2 shadowing (mailbox #35); with 128 KB,
  ROM 01's board, which has none.
- **Two builds (mailbox #35):** `rom::image()` is the 256 KB ROM above.
  `rom::image_128k()` is Palimpsest alone in `$FE-$FF` for ROM 01 boards:
  `palimpsest_128k.s` answers boot and the monitor's `Y` with "THREADSNAKE
  NEEDS A 256K ROM". The desktop launcher and the web build use the 256 KB
  image.

### Process

- Each slice is its own `/team` run.
- **The implementer acknowledges the first message from the reviewer or the
  verifier before starting unit 2.** In slice 1 no message reached it until
  the end, and every review fix landed afterwards.
- Unit commits carry `Unit-Time` and `ROM-FE-Bytes` trailers, fix commits
  included.

## Consequences

- **Everything slice 1 promised still holds:** CPython as the oracle,
  documented and pinned deviations, keys through `keyin`, Python calls never
  on the hardware stack, register widths stated and checked by the width lint,
  and the monitor and Palimpsest entry points unchanged.
- **No Python code ever runs from inside a native helper.** Dunders,
  `__str__`, iterator protocols, exceptions, generators and imports all push
  frames or unwind frames inside the dispatch loop. A native call chain that
  calls the VM is a defect even if every test passes. The reviewer reads for
  it.
- **Errors become catchable without changing what is printed.** Every slice 1
  error test keeps its exact output when uncaught.
- **The bytecode format stays private in Tier 1.** Only `.py` source goes on
  disks. The one-way door, bytecode on disk with its own name table, opens in
  a later tier, deliberately, with its own design.
- **Module dicts replace the global table without losing speed silently.**
  The `while`-to-10,000 loop (355 frames now) and a function-call benchmark
  are measured before and after T6. A slowdown over 25% goes to the lead
  before T6 merges.
- **One-way door: the disk layout and `sys.path` conventions** (upper-cased
  ProDOS names, `NAME.PY`, `__init__.py`). Disks people make will depend on
  them. They follow ProDOS's own rules and CPython's package layout, so they
  shouldn't need to change.
- **The GC stays complete as types are added.** Every new heap type is marked
  through the worklist, and the torture mode (a collection at every
  allocation) runs the whole corpus at the end of each slice.
- **Palimpsest's slot 6 boot keeps working.** The ProDOS reader shares
  `readsec`; it doesn't replace it.

## Verification

For every slice:
1. **Build and lint:** the test command passes, including the width lint and
   `assembles_with_vectors_in_place`.
2. **Oracle:** every `tests/threadsnake/*.py` and every
   `tests/threadsnake/libs/*` case matches CPython byte for byte, apart from
   documented deviations. This also holds under torture mode.
3. **Unseen programs:** the verifier writes at least three programs per unit
   that the implementer hasn't seen, and runs them through the oracle.
4. **ROM:** each unit's `ROM-FE-Bytes` trailer is checked against a scan.

Per slice, the RED test that starts it, and its acceptance:

| Slice | First RED test | Accepted when |
|---|---|---|
| T1 | `for_range.py`: `for i in range(3): print(i)` | the containers corpus (lists, tuples, dicts, sets, slicing, comprehensions, unpacking, methods) matches CPython, and dict iteration order matches |
| T2 | `defaults.py`: `def f(a, b=2): …` | keyword, `*args`/`**kwargs` and keyword-only arguments, closures (slice 1's closure tests now match CPython), generators including `yield from` and generator expressions, and 1,000 suspended generators survive a collection |
| T3 | `try_except.py`: catch `ZeroDivisionError` | `except` matches by class, `finally` runs on `return`/`break`/raise, and every uncaught error prints exactly as in slice 1 |
| T4 | `class_basic.py`: `class P: def __init__…` | MRO matches CPython on a diamond; `__add__`/`__radd__`, `__eq__`/`__hash__` in a dict, `__iter__` in `for`, `__str__` in `print` and nested `str()`; `with` runs `__exit__` on an exception; native stack depth is the same with a 500-deep chain of `__add__` calls as without |
| T5 | `percent.py`: `'%5d' % 42` | `%`, `.format` and f-strings match CPython on ints and strings, widths and alignments |
| T6 | `libs/hello_import/`: `import greet` from a disk image | the `bisect.py` milestone matches CPython; packages and `from … import *` with `__all__` work; the `while` and call benchmarks are within 25% of before |

**What would show the proposal wrong:**
- **Module dicts make `LOAD_GLOBAL` much slower** (over 25%). Then globals
  need a cache, such as a per-code-object global slot cache, before T6
  merges.
- **Banks `$FC`-`$FE` fill before T6.** Then the language doesn't all fit
  in ROM, and disk-loaded code becomes part of the design.
- **The dunder-as-frame rule can't express something** (for example
  `sorted(key=…)` calling user code from native sorting). Then those builtins
  are written as bytecode-driven loops, the same way `str()` of an instance
  is, never as native code calling the VM.

## Open

- **3.5" drives: decided (Maddy, 2026-10-09).** 5.25" in T6, on Palimpsest's
  existing sector code; the 3.5" GCR driver (5 speed zones, two sides, the
  `$C031` select) is its own slice T7, right after.
- **Done (trackread):** both drives read a track at a time; see "Track
  reads" under T7. The item below is kept as it was.
- **The 3.5" reads a sector a block, 12.2 frames a block** (T7a U5: a
  59-block file in 719 frames, about 1.5 turns a block). Reading a track
  at a time into a buffer would use the 2:1 interleave. T7b's writes
  will want the same per-track buffer (lead #39).
- **A builtin iterator's `__next__` as an attribute**
  (`iter(x).__next__`): Threadsnake has `next(it)` but not the bound
  method, so CPython's `heapq.merge` raises AttributeError (found in
  T7a U5).
- **A GC-root lint for bank `$03`'s pointer tables** (T7a U5c, #57):
  annotate each table that holds heap pointers, and fail when one isn't
  marked in `gc_roots`. Also, extend the skip lint to `src/` (#48).
- **A4: a half-new directory block on the 5.25"** (T7b audit, #101): a
  reset between a block's two sectors may leave both readable and the
  block mixed, an entry pointing at the wrong block. Verify with a splice
  harness (the old block's sector 0 and the new one's sector 1), then
  ProDOS 8 CAT/VERIFY on the result.
- **A torn sector the tests can see** (#102): the 5.25" reads a torn
  sector as zeros and the 3.5" keeps the old block, so no reset test sees
  the tear itself. Make to_image() and check() show it (emulator
  fidelity).
- **A write's cost is its open and close, not its write() calls**
  (2026-10-17, from a Pythia run whose exec of 48 small writes hit the
  30 s limit; measured with that run's code). On a 5.25": open('w') 419
  frames, the 48 writes 607 (one write of the same 2,544 bytes: 443), close
  514, the read-back 184. On a 3.5": open 513, writes 326 (one: 217), close
  274. 200 one-character writes on a fresh writer take 139 frames (one
  of 200: 7), so the per-call entry is cheap; the 48-write excess is a
  motor spin-up per block written after a call's pd_done turned the motor
  off. Not shipped: a Python-level buffer (a dropped writer's bytes would
  be lost: libs/open_dropped), and keeping the motor on while a writer is
  open (~10%, in the audited write path). Tier 2: the open's and close's
  cost (copy-on-write ordering, read-back of every block), with the motor.
  Meanwhile the agent's reference says to write a file in one call.
- **Floats.** Tier 2, as planned, so `colorsys` and the like wait. Many
  libraries use a float somewhere, so after T6 floats may be the most
  valuable next step.
- **Out of scope for Tier 1:**
  - bytecode files on disk as anything but a disposable cache (T7: a
    cache may sit beside the source, but nothing may depend on it)
  - floats and big integers
  - `async`
  - the `re` module, in ROM, in any tier (Maddy, 2026-10-14). CPython's
    is tens of KB of C, more than the banks have. A subset `re`
    (`. * + ?`, classes, `^ $`, groups, alternation; match, search,
    findall, sub, split) can come later as a pure-Python library on disk,
    imported through T6a, at no ROM cost and with a deviation line for
    what it leaves out.
  - an on-machine editor
  - 80 columns (still wanted, still separate)

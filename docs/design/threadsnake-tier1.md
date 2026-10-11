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
  frame. The `cap_buf` capture becomes a stack of capture regions so that
  nested `str()` works. The capture shares bank `$04` with the compiler, so
  a `__repr__` that calls `run()` (or, in T6, imports) while a capture is
  open stops with a SystemError rather than compile over it.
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
- **Inside native loops:** the same instance check is in `ts_binary`'s
  generic path, because `ts_eq` and `ts_cmp` call it from native loops
  (`seq_lex`, `seq_eq`, sorting) where no opcode handler is involved. There
  it leaves through `ts_frame_needed`, which abandons the native work, runs
  the method as a frame, and reruns the recorded operation on a slow path
  (the choke points and the restart record, `rom/threadsnake/containers.s`).
- **Builtin types in the hierarchy (from T1 U11c):** builtin types are
  type cells today (immediates: `int`, `list`, ... and `C_TYPEX` cells),
  and `isinstance` special-cases bool as an int. With classes, isinstance
  walks an MRO, and user classes may subclass builtins (`class L(list)`).
  The builtin hierarchy (bool -> int -> object; every builtin -> object)
  becomes data that the MRO walk reads, not a special case. Heap class
  objects and builtin type cells must both be accepted wherever a class
  is expected: bases, isinstance's second argument, and `type()`.
- **REPL line history (Maddy, 2026-10-11).** At `>>>` and `...`, Up
  ($8B) recalls the previous entered line and Down ($8A) goes forward
  again, like CPython's readline:
  - It keeps the last **10** lines, oldest dropped, in RAM (not the ROM,
    not the heap: a fixed ring outside the GC).
  - A recalled line replaces the line being typed and can be edited
    before Return. Down past the newest gives back an empty line.
  - The lines of a block are recalled one at a time, as CPython does.
  - Blank lines and immediate repeats aren't stored.
  - What goes in: every line entered at the prompt through GETLN
    (`palimpsest.s` `getln`, reached by `bridge.s` `br_getlnp`). That
    includes keys an agent types in Keyboard mode. A Pythia EXEC never
    goes through GETLN, so it doesn't.
  - The ring survives an error and a Ctrl-C, but not a reset.
  - Verification: type 12 lines, then Up ×10 recalls them newest first,
    and an 11th Up stays on the oldest. Up, edit, Return runs the edited
    line. A headless test drives it with `--type` and `\x8B`.

### T5. Formatting

- `%` formatting for `%s %r %d %x %o %c %%`, widths, `-` and `0` flags.
- `str.format` and f-strings, compiled to the same formatting core, with the
  int and str format specs: width, fill, alignment, sign, `x`/`o`/`b`/`d`.
- Floats are not in Tier 1 (see Open), so `%f` and `{:.2f}` raise
  `ValueError` with a deviation entry.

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
- **ProDOS, read-only, in ROM:** block reads, the volume directory and
  subdirectories, and reading a file by path. The 5.25" (140 KB) driver comes
  first, on Palimpsest's existing `readsec`; 3.5" (800 KB) after that, as its
  own slice T7 (see Open).
- **Search order:** `sys.path` starts as `["/"]`, the root of the disk in
  slot 6 drive 1. The importer looks for `NAME.PY`, then `NAME/__init__.py`.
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
| `$FE` | Threadsnake's runtime: `repl.s`, `objects.s`, `gc.s`, `vm.s`, `calls.s`, `builtins.s`, `containers.s`, `slices.s`, `hash.s`, `methods.s`, `dicts.s`, `sets.s`, `iters.s`, and the `$FE` side of `seam.s` | `$FE` |
| `$FD` | Threadsnake's lexer and compiler: `lexer.s`, `compiler.s`, `comprehensions.s` (the compiling half; its append opcodes run in `vm.s`), `closures.s` (scope resolution), and `seam_fd.s` | `$FD` |
| `$FC` | the str methods: `strings.s` (T2, mailbox #17/#18); Pythia's driver and `exec`/`eval`/`compile`: `pythia.s` (P3); the builtins over iterables: `iters_fc.s` (T3-0); with the `$FC` side of `seam.s` | `$FC` |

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
  `iters.s`), and new cold code is born in `$FC`: P3's
  `exec`/`eval`/`compile` glue, T5's formatting, T6's ProDOS reader and
  import machinery.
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
- **Floats.** Tier 2, as planned, so `colorsys` and the like wait. Many
  libraries use a float somewhere, so after T6 floats may be the most
  valuable next step.
- **Out of scope for Tier 1:**
  - bytecode files on disk (the deliberate one-way door)
  - floats and big integers
  - `async`
  - the `re` module
  - writing to disk
  - an on-machine editor
  - 80 columns (still wanted, still separate)

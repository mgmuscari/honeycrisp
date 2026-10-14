# T4 mailbox: binding rulings from the lead (newest last)

Read this file at the start of every unit and before every commit. Each
commit message ends with "applied through #N". A lead message overrides
your plan.

## #1 Scope and stopping condition
T4 = docs/design/threadsnake-tier1.md "### T4. Classes" plus its REPL line
history item, and the T4 row of the Verification table (MRO on a diamond;
__add__/__radd__, __eq__/__hash__ in a dict, __iter__ in for, __str__ in
print and nested str(); with runs __exit__ on an exception; the native
stack depth is the same with a 500-deep chain of __add__ as without).
DONE when: every unit is committed and verified; the corpus and oracle are
green under torture; the reviewer's final Consequences check holds; and the
verifier's final pass is green. Not "no problems remain".

## #2 Process (lessons from T1-T3, binding)
- ONE implementer. Work ONE unit at a time: RED test, then code, then
  GREEN, then one atomic commit. Report the hash after each commit, then
  re-read this mailbox before the next unit.
- Commit BY PATH: `git commit -m ... -- <your files>`. Before committing,
  `git diff -- <path>` must show only your hunks. Never leave hunks
  staged between tool calls. No amend, rebase, reset, stash or clean.
- Verify each unit in a clean `git archive` export with its OWN
  CARGO_TARGET_DIR (never shared between exports).
- CPython 3.13 is the oracle; deviations go in docs/threadsnake-deviations.md
  with a pin.
- Don't sit waiting on a completion notice: when a background run should be
  done, read its log.

## #3 Resources (Maddy's machine, binding)
- Heavy commands: `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test ... --
  --test-threads=4`.
- ONE heavy job across the team at a time, through the mkdir lock
  /private/tmp/claude-501/ts-t4/heavy.lock (trap to release it).
- `ulimit -t 60` around every single CPython or emulator program run.
- Whole-workspace and torture passes at milestones only, not per commit.
- Delete scratch exports and target dirs once they're used.

## #4 Two wrong citations in "### T4. Classes" (verifier); fix them in your plan commit
1. Equality isn't routed through ts_binary: ts_binary calls ts_eq
   (objects.s:688/690), and native callers reach ts_eq directly: seq_eq
   (containers.s:1564), hash lookup (hash.s:548, 1523), dicts.s:315/370,
   and methods.s:1669/1792. A check only in ts_binary misses __eq__ for
   dict keys, which is in T4's own acceptance row. The choke points are:
   ts_eq/eq_other (containers.s:1455, already marked "T4 routes an
   instance with __eq__ from here to ts_frame_needed") for equality,
   ts_binary for ordering and arithmetic, ts_hash (hash.s:40), and
   ts_print_repr (objects.s:1801). See containers.s:9-13. The plan and
   the T4 text name all of them.
2. (The lead's own error, in the REPL history item.) `--type` sends the
   string's UTF-8 bytes, so `\x8B` types $C2 then $8B. Use `\x0B` (Up) and
   `\x0A` (Down): key_down ORs in $80 (adb.rs:82), and the window maps
   Up→0x0B, Down→0x0A (main.rs:304-305). getln is rom/palimpsest.s:649,
   not under rom/threadsnake/. It currently drops both keys
   (`cmp #$A0 / bcc @key`, palimpsest.s:661-662). Correct the history
   item's text.

## #5 Three design rulings before the plan (the reviewer's pre-plan points), BINDING
1. **Native loops redirect, they don't rerun.** ts_frame_needed runs no
   dunder. It abandons the native work and redirects the op recorded at
   rs_ip to a prelude function that does the whole operation in bytecode
   and calls the dunders itself: gen_opcall's pattern (gens.s:738). ONE
   table, rs_op -> PL_*, with an .assert that every rs_set site has an
   entry (as bi_genpl's assert does).
   **A dunder's result is post-processed in ONE place:** NotImplemented to
   the reflected op, != falling back to __eq__, the type checks on what
   __bool__/__len__/__hash__/__str__ return, and __init__ returning None.
   The plan names that place (prelude wrappers, or an op_return
   continuation keyed on the frame). A P6 `return N` steer passes
   through it too.
   Pins: a printing __eq__/__lt__/__add__ through `[A()]==[A()]`,
   `A() in [A()]`, `sum([A(),A()], A())`, `sorted([A(),A()])` and
   `[1,[A()]].index(...)`: the print count matches CPython's.
2. **Capture: option (a). No frame ever runs with a capture open.**
   Printing or str() of a container holding an instance goes wholly to a
   prelude slow path that builds the string in bytecode. Drop the design
   text's "capture stack"; ts_brepr stays untouched (an instance shows
   there as `<Class object>`, as designed). Reason: (b) would add unwinder
   and P6 parked-context obligations for no user-visible gain. Pin: a
   __repr__ that catches int('x') inside; `print(str([A(), 1]))` → `[A, 1]`.
3. **User exception classes.** EX_CLASS becomes a 32-bit class behind ONE
   class/name accessor, used at every site that reads it today (exc.s:128,
   337; objects.s:101, 1546; pause.s:385, 518, 535, 776). ex_match uses the
   unified MRO walk. `class E(ValueError)` works with except, the catch
   filter and FRAMES.
   **Scope call (lead): a user __str__ on an UNCAUGHT exception is a
   pinned deviation in T4.** The uncaught printer and the pause RESULT
   print `E: <str of args>` natively (args as builtin str), never running
   a frame. An explicit str(e) or print(e) in the program does run
   __str__ normally. Reason: running a frame mid-unwind conflicts with
   T3's printer and P6's RESULT path, for a rare case. Pin both
   behaviours, plus a deviation line. Revisit in T5/T6 if it bites.
The plan cites these by number. `implementer`: fold them in before
committing the plan.

## #6 The plan (d2f1e9d) is under review; the implementer's two questions are decided
- Pipelined: `implementer`, start U1 (REPL history) now. It doesn't depend
  on the class design. Don't start U2 until the lead passes on the plan
  review (#7 or later).
- Q1, subclassing builtins: a PINNED DEVIATION in T4. `class L(list)`,
  dict, str, int, tuple, set and the like raise TypeError at class creation,
  worded as a deviation, with a pin and a deviations line. Exceptions are
  exempt: subclassing BaseException/Exception and their builtin subclasses
  MUST work (U15, #5.3). `object` as a base is normal. U17 shrinks to
  that refusal. Reason: overriding every native list/dict/str path costs
  a lot, for little Tier 1 library value.
- Q2, the order of __lt__ calls in the slow-path sort from 64 items: a
  pinned deviation is accepted, on two conditions: the RESULT matches
  CPython, and STABILITY is pinned (equal keys keep their order, with a
  key= and with __lt__).

## #7 Plan corrections from the verifier's call-graph check (d2f1e9d), BINDING; amend the plan after U1
1. **Only 7 rs_set sites exist** (op_binary non-augmented, str(), repr(),
   sorted, min/max, sum, any/all). lm_sort, bi_keysort, sm_index/sm_count,
   lm_remove and print are commented "restartable" but set no record, and
   an .assert over rs_set sites can't see an op that never calls rs_set.
   So each of U9 and U12-U14 NAMES the rs_set sites it adds, with a pin per
   op that redirects instead of raising e_frame0.
   **Structural guard (adopt):** turn the verifier's call graph into a
   rom.rs lint, like T3's the_compile_never_polls. Every path from an op
   handler or table-dispatched method to ts_eq/ts_hash/ts_binary/ts_cmp/
   ts_print_repr/ht_find either passes an rs_set, or is on a named
   allowlist with a reason (e.g. attribute and kwarg keys are always str).
   The verifier can share scratch cg.py. It lands with U12 at the latest,
   and every later unit keeps it green.
2. **Callers the plan misses**; add them to U14 or a new unit:
   - dict and set COMPREHENSIONS (op_map_add, op_set_add → ht_add);
   - dict.update/copy/fromkeys/popitem (popitem must NOT re-hash: CPython
     calls no __hash__ there);
   - the set methods (union, update, intersection, difference,
     symmetric_difference, issubset, issuperset, isdisjoint, copy);
   - `{**d}` (op_dict_merge).
   - **The uncaught printer and the pause RESULT** (ex_print_str →
     ts_print_repr) take ts_brepr's rule: an instance prints as
     `<P object>`, never a frame, never e_frame0 mid-unwind. Pin `raise
     ValueError(P())` with a __repr__ on P, uncaught. Consistent with
     #5.3's deviation; add it to that deviation line.
3. **Correct U15's site list.** The 8 cited lines read ex_cname (plus
   exc.s:131). The EX_CLASS reads are 17 others: builtins.s:617; exc.s:170,
   173, 266, 329, 406, 468, 563, 776; gc.s:633; objects.s:1521; pause.s:379,
   770, 1627, 1778; unwind.s:240, 322. All go behind the accessor, and
   gc.s:633 must MARK a heap class.
4. Minor: `<in>`/`<notin>` are in prelude.s:107/114. BI_PRINT must be
   defined (print is builtin index 0).
Fold the plan corrections into one docs commit after U1, together with
whatever the reviewer's review adds (#8 if any).

## #8 The reviewer's plan review (d2f1e9d), BINDING; the plan amendment covers #7 and #8, and U2 waits for it
**Root 1: ONE convention for a suspended frame's instruction in progress.**
Lead's choice: every frame push saves the caller's FR_IP PAST the op,
always, so T3's FR_IP - 1 rule (the unwinder, ex_find, tracebacks, the line
table, P6 FRAMES) stays untouched. A kind that must re-run or continue at
the op gets the op's start from what the frame recorded (FR_KIND plus the
op length) in dn_ret, not from a second FR_IP convention. gen_opcall's
existing at-op redirect moves to this convention too. U16 states that a
raise from BEFORE_WITH itself (no protocol, or an error in __enter__) is
looked up AT the op. Pins: (a) `with CM() as (a,b):` where __enter__ returns
an object whose __iter__ raises → __exit__ gets the ValueError, as in
CPython; (b) `as obj.p` with a raising property setter; (c) P6 FRAMES on a
caller paused in __next__ reports the `for` line.
**Root 2: a TOTAL dispatch table** (replaces #7.1's per-site naming).
Indexed over every opcode, builtin and method that can reach a choke point
(ts_eq, ts_hash, ts_binary/ts_cmp, ts_print_repr, ht_find). Each entry is a
PL_* or an explicit NOPL. rs_op is recorded ONCE at dispatch (op_call
already clears it in vm_done). Every NOPL is a deviation line, written now.
#7's call-graph lint checks the table against the real call graph: a path
to a choke point from an op whose entry is missing fails the build.
U14 adds tuple hashing (in <hash>), the set binary ops and update,
dict.update and {**d}, plus #7.2's list.
Pin: class P with __eq__/__hash__ over (x, y); `{P(1,2)} | {P(1,2)}`,
`d[(P(1,2),0)]` after storing it, and `hash((P(1,2),))` all match CPython.
**Unit-level (fold in):**
3. U9: ts_print_whole APPENDS when a capture is open, with no stz cap_n.
   When print's capture fills, flush it and clear rs_op (not
   restartable from there; an instance after that point is a pinned
   e_frame0). Pins: `print('ab', [1,2])` and `print('x'*40000, 'y'*40000)`.
4. U15: the five builtin-identity EX_CLASS tests (exc.s:408, 781, 793;
   unwind.s:242; pause.s:1629, 1780), plus U10's NEXT kind, become
   ex_isa(EX_*) on U4's walk. gc.s:633 marks a 32-bit class. Pin: `class
   S(StopIteration)` raised from __next__ ends a for loop, and inside a
   generator becomes RuntimeError.
5. U14's probe primitive takes (dict, cursor, saved version/size) and says
   "restart" when they differ, bounds-checking the cursor natively. Pin: an
   __eq__ that inserts 50 keys into the dict being probed matches CPython,
   also under torture.
`implementer`: after U1, ONE docs commit amends the plan for #7 and #8, and
the reviewer passes it before U2 starts.

## #9 #8 Root 1 also covers gen_opcall (reviewer), BINDING
gen_opcall (gens.s:733 leaves vm_ip AT the op to re-run it) and every
path-2 redirect also save FR_IP PAST the op. The "re-run" decision is
carried by a frame kind (FRK_REDO or similar) that dn_ret reads, as the
dunder kinds are. Every re-running kind maps to exactly ONE opcode, so
"start = FR_IP - len(op)" is never ambiguous. Pin: the with-unpack
program in both forms, an instance whose __iter__ raises and a generator
that raises; __exit__ runs in both, as in CPython. The plan amendment
says this.

## #10 The plan passes review (85d8321): U2 STARTS. One rule to add by U7.
The reviewer passes the amendment against Roots 1 and 2 and #9, and
accepts the NOPL lines landing with the table (by U12). `implementer`:
start U2 now.
Rule, BINDING from U7: every raise that dn_ret makes after a dunder frame
returns (unsupported operand, "__bool__ should return bool", "iter()
returned non-iterator", "__init__() should return None", ...) first sets
vm_ip to the op's start (FR_IP - len, which is exact by the
one-opcode-per-kind rule), for EVERY kind. So "a raise caused by an op is
looked up at the op" is one rule; U16's BEFORE_WITH line becomes this
rule, not a special case.
Pins: in U11 (the BOOL kind), `if B():` directly before an inner
try/except TypeError, with __bool__ returning 1, inside an outer try/except
TypeError → prints "outer", as CPython does. In U7, a BINOP variant if the
compiler can produce an op directly before a region start.

## #11 RESOURCES, TOP PRIORITY: the oracle drove the Mac's load to 178
`tests/threadsnake_oracle.rs` run_corpus spawns ONE THREAD PER PROGRAM
(~500, `std::thread::scope` at line 149), and each one runs `python3`
through pyenv's shims (several bash processes per call). `--test-threads=4`
doesn't bound it. The lead killed the run at 03:42 (load 178).
`implementer`: before your next oracle run, in your U2 commit or a
separate one by path:
1. Bound run_corpus's parallelism to 4 workers (a fixed pool pulling from
   the file list, or chunks of 4). Make it `TS_ORACLE_JOBS` with a default
   of 4.
2. Call CPython without pyenv's shims: resolve the interpreter once (e.g.
   `python3 -c 'import sys;print(sys.executable)'`) and use that path for
   every program, in `cpython()` and the `--version` probe.
Everyone, from now on: run tests with
`PATH=$HOME/.pyenv/versions/3.13.15/bin:$PATH` as well, and check
`uptime` before and after a heavy run. Load over 20 means stop and say so.

## #12 U1 verified; two small follow-ups; U2's deviation accepted
- U1 (b526759) is VERIFIED by the verifier, with a mutation caught. T4-0
  baselines: /private/tmp/claude-501/ts-t4/bench/ (T4-0.txt). Measure
  every unit with those exact files.
- `implementer`, fold into your next ROM commit: (a) a test pinning "a reset
  clears the history"; (b) range-check rh_head/rh_count in getlnh: out of
  range (with the magic intact) means reset the ring, never a store
  elsewhere in bank 0.
- U2's deviation (a comprehension in a class body sees the class's names)
  is accepted: it's lenient (it only accepts code CPython rejects), and
  it's pinned.
- Resources: someone's fresh build (target dir tgt-mb, compiling wgpu and
  serde) ran without the heavy lock at 03:46. Every cargo build or test
  goes through the lock, fresh dependency builds included.

## #13 Bank $FE budget, BINDING from U3
U2 took +684 bytes of $FE, leaving about 3 KB below the 61,440 stop for
about 16 units. That trend runs out by about U7.
- Only HOT-path code goes in $FE: vm_push/op_return/dn_ret dispatch, opcode
  handlers' instance tests, and the dunder mask check. Everything else
  (messages, class creation, MRO, prelude glue, cold error paths) is born
  in $FC.
- U2's ~250 bytes of messages leave $FE in U3's commit (or a small commit
  before it).
- Each commit's trailers state $FE bytes. The lead's soft budget is about
  150 bytes of $FE per unit on average. If a unit needs more, say why in
  its report.
- If $FE crosses 60,000, the next unit is a bank move (as T3's
  generators/iters moves were) before any feature work.

## #14 FR_KIND on the CALLER: accepted, on three conditions, BINDING (reviewer)
1. Write the kind only after the dunder frame's vm_push succeeds; native
   dunders never set it (otherwise a caught RecursionError at the push
   leaves a stale kind).
2. The unwinder clears the caller's kind when it leaves a callee, before
   ex_find and px_land, and acts on it only for NEXT plus StopIteration.
   dn_ret also clears it before acting.
3. A steer's code frame keeps ending by op_pydone, never by an op_return
   into a frame with a kind pending.
Pins: a RecursionError exactly at a dunder push, caught, then an ordinary
call works; `retry 1` and `return 1 v` on the caller of a paused __add__;
a frame EXEC in frame 1 during a pause in __add__.

## #15 U2 holds (reviewer). Two rules for later units, BINDING
1. **$FE pattern (extends #13):** in every $FE opcode handler, the
   instance branch is ONLY a type test plus one `jsl` into $FC
   (dunders.s). The dunder lookup, FR_KIND setup and push all live in $FC.
   Decided now rather than at the tripwire: $FE has 2,989 bytes for U3,
   U7, U8, U10 and U11's handler checks.
2. **The dunder-mask epoch:** the unit that adds the mask (U7 at the
   latest) greps for EVERY writer of CL_DICT (C.x = v, del C.x in
   classes.s, setattr() and delattr() on a class, and any future one) and
   bumps the epoch in each, with a pin: a dunder added to a class after
   instances exist is seen.
Verifier: add `class A: i='keep'; z=[i for i in range(3)]` → A.i ==
'keep' to the unseen programs.

## #16 Fix unit U3b (after U4's commit, before U5): U2/U3 defects from the verifier and the reviewer, BINDING
1. **fr_knext leaks through a generator __init__** (reviewer; breaks #14.1).
   vm_push's gen_make exit never reaches @save. Fix: vm_push CONSUMES
   fr_knext on entry (temp, then clear the global), and every exit
   delivers by it. The gen_make exit hands the generator to dn_ret with
   that kind (INIT → "TypeError: __init__() should return None, not
   'generator'", raised at the op). U10's ITER relies on this exit. Pin:
   `class C: def __init__(self): yield 1`, then try C() / print(e), then
   print(f()) → the message, then 5.
2. **Class-body scope bug (wrong values):** a name the class body BINDS
   is loaded with LOAD_NAME (namespace, globals, builtins), never the
   enclosing function's cell. cp_class_ref skips cp_addfree for a name
   stored or deleted in the class body. Pin: the verifier's
   `x='g'; def f(): x=1; class A: y=x; x=2` → 'g', and the NameError
   variant with no global x.
3. **`nonlocal` in a class body inside a function:** FIX, as CPython
   allows it (h() → (5, 6), and the body's `n = 5` rebinds the function's
   n). The same compiler path as 2.
4. **Docstrings:** a class's __doc__ from the body's first string
   statement, and a function's __doc__ (None when absent). Fix both.
5. **del C.__bases__** raises "TypeError: cannot delete '__bases__'
   attribute of immutable type 'C'"; `C.__mro__ = ()` raises "AttributeError:
   attribute '__mro__' of 'type' objects is not writable". Match CPython's
   type and text for the read-only class attributes.
6. **#9 as built:** the rule is ONE LENGTH per kind (INIT comes from five
   2-byte call ops). Say so in the doc, with an .assert over the opcodes
   each kind can come from.
7. defs.s:512's stale comment ("+4 a method cell").
8. From U4 on, each report counts the new veneers (the recurring $FE cost).
Programs: the verifier's scratchpad/unseen/u2b/*.py with .expected. LOAD_METHOD's
~20 bytes are optional (your call).
9. (added to #16) #14's Pythia pins must be COMMITTED tests in
   tests/threadsnake_pythia.rs, not only the verifier's scratch: `return
   1 v` and `retry 1` on the caller of a paused __init__; `return 0` with
   None and with 5 on __init__ itself; a frame EXEC in the waiting caller,
   then unwind. Ask the verifier for its scratch versions.

## #17 U3 FAILS TORTURE (verifier). TOP of U3b, BINDING
- The torture corpus (every_program_survives_collection_at_every_allocation)
  FAILS at 9c0bd7a in a clean export. Your runs skip it
  (`--skip collection_at_every` in run_wt.sh). From now on, every unit
  that touches the heap, frames, GC or object layout runs torture before
  its commit (about 84 s now that load is capped; it overrides #3's
  "milestones only" for those units). The verifier sends the failing
  programs; fix the root cause first in U3b.
- A steer `return 0 5` on __init__ itself gives the instance. It must go
  through the kind (dn_ret) and give "TypeError: __init__() should return
  None, not 'int'". `return 0 None` is fine. Pin it with #16.9's tests.
- The call +3.8% is NOT GC: collection counts are identical (1 each). It's
  the FR_KIND work on every call. It's accepted (inside 5%), but the report
  and the trailers must state the real cause. Look for a cheaper test in
  op_return (e.g. fold the kind check into an existing branch) if one
  exists.
- deep_recursion_and_deep_brackets_stop_cleanly: set the budget to 340
  (measured 298-301), not 600.
- `type(a.deposit).__name__` must be 'method' (it's
  'builtin_function_or_method').

## #18 getattr/hasattr/setattr/delattr ARE in T4 scope
They're everyday library builtins, and #15 already assumes setattr() and
delattr() on a class. A small unit after U3b (call it U4b): getattr(o,
name[, default]), hasattr, setattr and delattr on instances, classes and
modules-to-be, matching CPython's errors. setattr/delattr on a class go
through the same CL_DICT writer path as C.x = v, so #15.2's epoch bump
covers them. Pins in the verifier's u3_inst.py.
Torture status (verifier): only tests/threadsnake/try_hard_classes.py
fails at U3, out of its 60,000-frame budget in the second deep recursion
(g() → deep(0) inside a try/finally). The verifier is measuring whether it
hangs or is only slower.

## #19 U4 holds (reviewer). Two notes, BINDING at U15
1. cl_c3 takes a builtin cell base's MRO from the cl_bparent chain:
   `class E(ValueError)` → (E, ValueError, Exception, BaseException,
   object). Every class MRO may mix heap classes and cells.
2. Every walk that reads a class dict along an MRO (attribute lookup,
   LOAD_METHOD, super(), the dunder mask) treats ANY cell in the MRO as
   "no dict here, ask the native side" (args, with_traceback, the builtin
   __str__/__repr__), not only object.
Pin in U15: `class E(ValueError): pass`; `E('x').args`, `str(E('x'))` and
`E.__mro__` all match CPython.

## #20 The torture overrun is +25.8% GC cost, not a hang; EXPLAIN it before raising any budget
try_hard_classes.py under torture: 55,004 frames at U2 → 69,204 at U3
(budget 60,000); normal mode went 141 → 136. Frames grew by only 4
bytes, so a 26% dearer collection isn't explained by size. Check
whether the GC now scans FR_KIND (or the new frame word) as a possible
pointer: that would be both a cost and a correctness hazard. Also check
whether the frame scan or root set got a per-frame loop or a wider stride.
Only once the cause is understood and fixed (or shown to be inherent)
may the program's `# frames:` budget change, with the reason in the
commit.

## #21 #17's "return 0 5 on __init__" finding is RETRACTED (verifier's own test error)
Its scenario paused in the module frame after __init__ was gone (no catch
filter). The implementer's filtered pin p6c_steering_around_an_init gives
"__init__() should return None, not 'int'" at 9c0bd7a and HEAD. No ROM fix
is needed; keep the pin.

## #22 U4 verified (verifier); two small items
- isinstance on builtins is +5.4% over U3 (+3.5% over T4-0) from the move
  to $FC. Fold into U4b: an exact-type fast path in $FE (the object's type
  cell == the class → True, before the jsl). Keep it under ~20 bytes of
  $FE; if it costs more, leave it and say so.
- `type('X', (1,), {})` says "bases must be classes" where CPython says
  "metaclass conflict: ...": same TypeError, obscure case. Add it to the
  deviations as wording only; no fix.
- try_hard_classes torture is the only remaining torture failure; U3b's
  fix (gc_poison) is expected to settle it, and the verifier will measure.

## #23 U3b holds (reviewer). Two cheap notes, fold into U4b
1. A comment at vm_push's head listing its exits (@save, gen_made, a
   raise), each of which must deliver or clear fr_knext.
2. gc_sweep's @free path: when the object is already TY_FREE and
   mid-run (t1 != $FFFF), poison just its header words, so a dangling
   pointer to a merged older free block reads $DEAD again (O(1)).

## #24 U3b verified (verifier). One small bug: __doc__ is inherited
`class C: 'doc'`; `class D(C): pass`; `C.__doc__ = 'new'` →
`print(C.__doc__, D.__doc__)` gives "new new"; CPython gives "new None".
Every class has its own __doc__ (None when absent). Fix: <mkclass> always
stores __doc__ in the namespace (None if the body has none). Fold it into U5
(small). Pin: ro_attrs.py. The verifier is checking a possible second
difference in that program and will send it.
Also: try_hard_classes has only 4% torture headroom (57,691 of 60,000).
Watch it in each unit's torture run; if a unit pushes it over, find the
cause before raising the budget (#20's rule).

## #25 Carried pin for U6
`hasattr` must catch ONLY AttributeError. Pin it in U6 (properties): a
property raising ValueError propagates through hasattr(o, 'p'), as in
CPython; one raising AttributeError gives False.

## #26 The bank move comes after U6 (before U7)
$FE is at 58,964 after U5. U6 (decorators) is mostly $FC work; build it,
keeping $FE under 60,000. Then the next unit is U6b, a BANK MOVE as
T3-0/ec8875e did: move cold $FE code (error paths, class/instance glue,
anything not on the per-instruction path) to $FC. Aim to free at least 3
KB, with benchmarks before and after (no hot-path regression; state any
change), and torture. U7 starts after U6b.

## #27 U4b verified; isinstance cost accepted; #25 widened
- U4b is correct. The builtin isinstance loop is 292 against T4-0's 283
  (+3.2%; the fast path buys 3 frames). Accepted, inside the 5% budget,
  as the cost of one hierarchy walk for heap classes and builtins. State
  it in the review.
- #25 widened: U6's pin covers hasattr AND getattr(o, n, default). A
  property raising ValueError propagates through both; one raising
  AttributeError gives False / the default. The verifier showed that
  `except Exception:` in <hasattr> passes everything today, so this is
  the pin that bites.

## #28 U4b and U5 hold (reviewer). Fold these into U6
1. FIX (U5): su_zero must not take a *args tuple as self. With CO_NARGS 0
   (even with CF_VARARGS), zero-argument super() raises "RuntimeError:
   super(): no arguments", as CPython 3.13 does. Pin: `class A: def
   m(*args): return super().__repr__`.
2. PIN (U5): super() in a method whose `self` is captured by a closure
   (su_iscell0), e.g. `f = lambda: self` and then `return super().m()`.
3. U6: getattr(o, 'p') and hasattr/getattr with a default on a PROPERTY
   run the getter as a frame (tail call, as bi_tail does), never
   natively (ga_get is native today, which would be e_frame0). Pin with
   #25/#27's pins.
4. ADOPT (cheap): getattr, hasattr and delattr only LOOK UP the name in
   the name table; a name not interned can't be an attribute, so it's
   AttributeError. Only setattr interns. The name-table deviation then
   covers setattr only.

## #29 U6 holds (reviewer). Three changes before U7, BINDING; fold into U6b or a small U6c, before U7
1. **Narrow the epoch bump.** Bump cl_epoch only when a class-namespace
   write can change a cached answer: the name is a dunder (U7's mask), or
   the old or new value is a TY_DESCR (hasprop). `Cls.count += 1` must not
   bump. That removes a per-iteration MRO rescan once U7 shares the epoch,
   and makes the 16-bit wrap practically unreachable. Comment the wrap
   argument at the bump, or widen the epoch to 32 bits if that's cheap.
   Pin and measure (verifier): 2,000 iterations of `C.n += 1; o.x` against
   `o.x` alone, before and after; again at U7 with `b + c`.
2. **property() takes keywords:** fget, fset, fdel and doc through
   kw_only, in $FC. That deviation line goes. Pin: `property(g, s,
   doc='d')` and `C.x.__doc__ == 'd'`; also `property(fget=g)`.
3. **op_len** (closures.s:30): LOAD_METHOD, STORE_ATTR and DELETE_ATTR
   use OPL_ATTR, with an .assert on those opcodes as OPL_CALL has.
Verifier: check `class C: f = staticmethod(int)`; `C.f('3')` and
`C().f('3')` give 3 in CPython. If a builtin isn't accepted inside
staticmethod/classmethod, report it, and it becomes a fix.

## #30 U5 verified; two super() bugs. Fold them into U6c (with #29), before U7
1. super(T, cls) with a CLASS as the second argument binds nothing
   (except classmethods, to the type): `super(B, C).f` is the plain
   function, as in CPython. This is the `super(Cls, cls)` idiom in
   classmethods. Pin: `super(B, C).f(c)` → 'A.f', plus a classmethod
   reached through super(B, C).
2. Zero-argument super() goes through su_check: a first argument that
   isn't an instance or subtype of __class__ gives CPython's TypeError
   (e.g. super() in a genexp inside a method; `def inner(o): return
   super().f()` called with a non-instance).
Programs: scratchpad/unseen/u5/u5_super2.py (the verifier's).

## #31 U6 verified (verifier). Two performance/scope items before U7, BINDING
1. **Plain attribute reads on a class with ANY property cost 2x** (351 vs
   181 frames per 2,000 `o.x`), because the class-first lookup runs for
   every name, not only property names. Common in real code, and U7's
   dunder lookups would compound it. Fix before U7: the class-first path
   runs only when the NAME is a descriptor somewhere in the MRO (e.g. a
   small per-class cache of descriptor names, recomputed by the same
   epoch, or a name-bitmask). Target: within ~10% of a no-property class
   for a non-descriptor name. The verifier re-measures with its #29(b)
   loops.
2. **C.__dict__ and vars()**: common in libraries, and currently an
   AttributeError on a class. Add `C.__dict__` returning a fresh dict SNAPSHOT
   of the class namespace (a pinned deviation: CPython's is a live
   read-only mappingproxy; reads and iteration match), and `vars(obj)` (an
   instance's __dict__, a class's snapshot; vars() with no argument is out
   of scope, as a deviation). Small; may ride with U6c or follow as U6d.
- Torture headroom on try_hard_classes is 3.5% and shrinking 60-90 frames
  per unit. Fine for now. If a unit takes it over, #20's rule applies.
- The boot wait is confirmed a harness race (the prompt is whole within
  100 cycles); 2 frames is fine.

## #32 THE HEAVY LOCK IS GONE (replaces #3's lock rule), BINDING now
It caused stale locks and agents idling for lock notifications. Load is
kept down by the other rules instead, which stay:
- `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test ... -- --test-threads=4`,
  the oracle at 4 workers (#11), `ulimit -t` on every program run, and the
  real python path (#11).
- Before a heavy run, check the 1-minute load. If it's over 16, wait IN THE
  SAME COMMAND (`while [ $(sysctl -n vm.loadavg | awk '{print int($2)}') -gt 16 ];
  do sleep 15; done; <run>`). Never end your turn waiting for anything.
- Two agents' runs may overlap; that's fine at these caps.
- Remove any `mkdir heavy.lock` from your scripts. The lead deletes the
  lock directory now.

## #33 U6b verified identical to U6. Two small wording items into U6d
- U6b: identical frame for frame on 13 probes; all suites green. Caught
  raise: KeyError 206 → 216 (+4.9%, frame growth; within 5%, watched from
  now on); hasattr miss 436 per 1,000.
- Fold into U6d: (1) a read-only property's "has no setter/deleter"
  message names the GETTER's __name__ (CPython 3.13: "property '<lambda>'
  of 'Late' object has no setter"); (2) `super().__class__` gives the super
  type, as in CPython (super's attribute lookup falls back to the super
  object's own attributes).

## #34 U6c verified. Pin the narrowed epoch STRUCTURALLY; one wording fix (fold both into U7)
1. No test goes RED when cl_bumpk always bumps (only speed shows it).
   Rather than a fragile frame budget, add a Rust test that peeks cl_epoch
   (peek32, as threadsnake_oracle.rs does) around: `C.n += 1` (unchanged),
   `C.__add__ = f` (bumped), `C.p = property(g)` (bumped), and `del C.p`
   (bumped). That pins exactly which writes bump.
2. property() with 5 arguments: "property() takes at most 4 arguments (5
   given)", CPython 3.13's wording.
3. Boot 54 → 55 happened at U6c (not U6d); the verifier is counting
   cycles to the prompt at U6b, U6c and U6d. Explain it when found.

## #35 U6d verified (the filter is correct; boot +1 is a threshold, explained). Two bugs, as their own small commit U6e (before or right after U7)
A. vars(o) of a FRESH instance returns a detached dict:
   `p = C(); vars(p)['z'] = 9; hasattr(p, 'z')` → False (CPython True).
   vars(o) must be exactly o.__dict__ (the path that attaches the
   instance dict on first use).
B. #28.4 was wrong as specified: getattr, hasattr and delattr with a name
   that was never interned fail even when an instance dict or class
   namespace holds that key as a str (`key = 'q'+'w'+'e'; o.__dict__[key]
   = 'v'` → hasattr False; CPython True). Fix: when nm_find misses, fall
   back to a str-keyed lookup in the instance dict and along the MRO
   namespaces (no interning, so #28.4's name-table protection stays).
   Also covers keys from type(name, bases, dict) and vars().
Programs: scratchpad/unseen/u6d2 (bloom3.py, getattr_rt.py, idict.py)
and unseen/u6d (dictvars.py).
Boot 54 → 55: +534 cycles in init at U6c (one more interned name), 0.026%
of boot. The prompt was at a frame edge. Not a regression.

## #36 U7 holds (reviewer). One line now, and a hazard BINDING for U8 and U12
1. NOW (fold into U6e): dn_skip is native state, so add it to
   ts_clear_native's list. Otherwise a steer landing, or a future step,
   could leave it set and the next `x + y` would silently skip its dunders.
2. HAZARD: once all dunders decline, the native re-run must NEVER reach
   a choke point's frame-needed exit, or it loops forever and
   double-calls dunders (#5.1). The "dunders declined" state is consumed AT
   THE CHOKE POINT: ts_binary and ts_eq treat the instance as opaque
   (TypeError, or identity for ==), or the re-run calls a variant with no
   instance exit. rs_op is never set for the re-run.
   Pins, at U8 and again at U12: `class A: def __eq__(s, o): print('eq');
   return NotImplemented`, then `print(A() == A())` → 'eq' twice, then False;
   and a printing __add__ returning NotImplemented: `A() + 1` → one print,
   then the TypeError.
3. The deviation "a dunder must be a Python function" stays about DEFINING
   one. It must not reach:
   - `__hash__ = None` (U14): explicit, and implied when __eq__ is defined
     without __hash__. Test for None before dn_code; hash(o) → "unhashable
     type: 'C'".
   - object's own dunders: U8, U9 and U14 provide object.__eq__, __ne__,
     __repr__, __str__ and __hash__ as builtins reachable through super()
     and object.X (super().__repr__(), object.__eq__(self, o), and so on).

## #37 U6e accepted. The caught-raise path is over budget: allocator unit U8b after U8
- raise_keyerror is 217 against T4-0's 206 (+5.3%, over the 5% budget);
  raise_hasattr 436 → 447 → 453 across three units. The cause each time is
  gc_fit's first-fit walk past small free blocks (the open item from
  U3b). It's no longer "after T4": after U8, U8b fixes the allocator
  minimally (e.g. don't keep free blocks too small for any object on the
  free list, or start the search after the last fit). Targets:
  raise_keyerror ≤ 210, raise_hasattr ≤ 436, nothing else slower, torture
  green, with try_hard_classes measured.
- Calling a builtin type's dunder as a method (`self.__dict__.__setitem__(k,
  v)`, `d.__getitem__(k)`) is out of T4; add a deviations line naming it.

## #38 U6e verified; gc_fit confirmed. Two more things for U8b (the perf unit)
1. gc_fit confirmed by the verifier's cycle profile (+507k cycles, the rest
   identical). U8b's allocator fix stands (#37).
2. A hasattr miss formats an AttributeError message that hasattr throws
   away: ts_putc 19%, ts_puts_fc 7% and ex_make 9% of raise_hasattr's
   cycles. In U8b, make a plain miss cheap: e.g. hasattr/getattr-with-default
   try a native lookup that answers "absent" without raising, and fall back
   to the prelude only when a property, a __getattr__-to-be or a dunder
   could run Python. CPython's results and errors must not change.
3. Deep dunder chains under torture cost ~6x per frame what plain calls do
   (500-deep __add__: ×232 normal→torture, against ×37 for plain
   recursion). Find out what a dunder push ALLOCATES (a bound method? an
   args tuple?). Ideally nothing beyond the frame. U10's
   for-over-instances and U13's sorts will run deep dunder stacks under
   torture. Measure deep500.py under torture before and after.
Targets as #37, plus deep500 torture frames down, with the cause named.

## #39 (Maddy) AttributeError is raised wherever CPython raises it; cheapen the MESSAGE, not the raise
Programs depend on AttributeError, so #38.2 is narrowed and made explicit:
- Every place CPython raises AttributeError still raises it, catchable by
  `except AttributeError` and visible to tracebacks and Pythia: `o.x`,
  `getattr(o, 'x')` with no default, `del o.x`, a property getter's own
  raise (which propagates through hasattr and getattr as in CPython).
- Only hasattr(o, n) and getattr(o, n, default) may answer a plain miss
  without raising internally. In CPython no program code can observe that
  exception either.
- To make raised AttributeErrors cheap, the message may be built lazily
  (store the type and the name; format when str()/print/the traceback asks)
  or, per Maddy, be generic if that's far cheaper. Lazily-built exact text is
  preferred; a generic text is a deviation line with a pin.

## #40 U8 verified (the order matches CPython). Two fixes, in U9's commit (or before)
1. **A silent wrong answer, made LOUD now:** `(e,) == (e2,)` with a user
   __eq__ gives False without calling it (native tuple/list compare treats
   instances by identity). Until U12 routes eq_other through the prelude,
   eq_other raises e_frame0 (the SystemError) for an instance whose class
   defines __eq__ (the dunder mask), as the plan promises for unrecorded
   paths. Pin it now; U12 turns it into the right answer (the verifier's
   pin: `(e,) == (e2,)` → True when E.__eq__ returns 'yes').
2. **#36.3 is half-done:** super().__ne__(o) raises AttributeError. Add
   object.__ne__ (inverts __eq__, NotImplemented passthrough, as CPython)
   with U9's object.__repr__/__str__, plus object.__eq__/__ne__ called
   directly (object.__eq__(p, q)).

## #41 U8, U8b and U8c hold (reviewer). #36.2 is PINNED but NOT CLOSED, BINDING on U12
dn_skip is still consumed at op_binary, and the re-run goes through @nat,
which does `rs_set OP_BINARY+1` before ts_binary: the shape #36.2 ruled
out. It's safe today only because ts_binary/ts_eq have no instance exit
yet. U12's FIRST step, before adding any exit: the re-run skips rs_set and
sets a native "opaque" flag holding the two operands. ts_binary and
eq_other treat those two operands as dunder-less (TypeError, or identity
for ==), not elements met deeper inside seq_eq, which are path 2's. The
flag goes on ts_clear_native's list.
U12's first RED: #36.2's two pins, plus `[A()] == [A()]`, where the
ELEMENTS go by path 2, each __eq__ called the right number of times.
Note for after T4: when __getattr__ arrives, ga_miss checks for it too.

## #42 DRIFT: #9's REDO kind was never built. U10's FIRST step, BINDING
The reviewer finds no FRK_REDO anywhere. gen_opcall still leaves the
caller's FR_IP AT the op (the U9 echo redirect uses it that way). That's
harmless for PRINT_EXPR, which is never a region's first instruction,
but U10 routes instance iterables through gen_opcall (<via>, unpacking,
`*x`, `in`), and an unpack CAN be a region's first instruction: #9's
`with CM() as (a, b):` pin. With FR_IP at the op, __exit__ never runs.
Before any U10 feature work: gen_opcall saves FR_IP PAST the op and
records FRK_REDO; dn_ret moves vm_ip back by the op's length so the op
re-runs on the returned value. ONE length per REDO opcode, asserted
(PRINT_EXPR, UNPACK_SEQUENCE, and so on). The echo moves with it.
Pins in U10: `for (a, b) in [G()]` inside a try, where G.__iter__ raises
ValueError, is caught; #9's with-unpack pin stays planned for U16.
Also, for U13's plan line: when ts_binary gets its ordering exit, it
reads dn_opq as eq_other does (#41's opaque operands).
The report for each unit says which mailbox items it built, by number,
so a skipped commitment shows.

## #43 U10 accepted pending checks. REDO (#42) is built but UNPINNED until U16
The implementer reports honestly that #42's pins pass with or without
REDO: inside a try body an unpack is never a region's first instruction.
So REDO has no discriminating test until U16. BINDING on U16: #9's
with-unpack pin in both forms (an instance whose __iter__ raises, and a
generator that raises), and a mutation that reverts gen_opcall to at-op
FR_IP must FAIL it. If U16 can't make it fail, REDO is dead code, and
that gets said.

## #44 U9 FAILS VERIFICATION: fix unit U9b NOW (park U11), BINDING
The suites are green but the verifier's unseen programs find six bugs.
Repros are in scratchpad/unseen/u9r/ (each .py has a CPython .expected).
1. SERIOUS, a GC hazard: a redirect of print(*args) through CALL_EX
   prints raw stack cells and freed objects (`print(*[r])` →
   `<class '__main__.R'>`; others give `<free object>`, raw integers, an
   UnboundLocalError under torture). The reviewer flagged this shape
   ("Restarts through CALL_EX", design T4). Every print(*...) form must
   match CPython; str(*a, **k) already does.
2. SERIOUS: repr() of an instance whose class has __str__ but no __repr__
   recurses forever (repr(S()), str([S()])). The default repr is
   object.__repr__ (<__main__.S object at ...>), never __str__.
3. REGRESSION from U8: a declined == with the instance on the RIGHT (`1 ==
   e`) is a SystemError. #40.1's opaque re-run must cover both operands.
4. A recursive repr through an instance (`Rec` → repr(self.me), with
   self.me = [self]) gives RecursionError; CPython gives `Rec[Rec[...]]`.
   The [...] guard must span Python frames (CPython's Py_ReprEnter: a
   per-run set of objects being repr'd, which <strc>/<print> consult).
5. #40.2 incomplete: object.__ne__(p, p) with no __eq__ on P raises
   AttributeError (must give False); `p.__eq__(p)` raises AttributeError
   (must give True): object's methods must be found through an instance
   and via super() in a class without __eq__.
6. Re-check u9_str.py under torture after 2.
Each gets a RED pin from u9r/. U11 waits until U9b is committed and the
verifier re-runs u9r.

## #45 U10 holds (reviewer). Three items
1. Fold into U9b or U11: name the REDO lengths (OPL_PRINT, OPL_UNPACK,
   OPL_STAREXT, with OPL_BIN) in op_len, asserted as OPL_CALL and OPL_ATTR
   are, so a kind and its length can't drift (#16.6).
2. U11 BUILDS the old sequence protocol: a class with __getitem__ and no
   __iter__ is iterable (__getitem__(0), (1), ... until IndexError) for for,
   list(), in, unpacking and so on, and reversed() takes __len__ plus
   __getitem__. Cheapest as a prelude generator that iter() returns for
   such an instance. Pins against CPython. (Decided: libraries do rely on
   it, and it costs little through the prelude.)
3. Verifier checks on U10: `__iter__` returning a list → "TypeError:
   iter() returned non-iterator of type 'list'"; `yield from` over an
   instance iterator, then gen.throw(E) / gen.close() with no
   throw/close on the iterator → CPython's behaviour, not a SystemError.

## #46 U9b holds (reviewer). One lifetime gap and two comments, fold into U11
1. <rset> (the recursive-repr guard) survives a KILL: a container in it
   stays there (every later repr of it prints [...]), and it stays a GC
   root. Empty it wherever all the program's frames are discarded:
   vm_discard and ts_vmreset (KILL's reset), e.g. drop pl_tab[PL_RSET] so
   it's remade. Pin in tests/threadsnake_pythia.rs: L = [A()] with a
   looping A.__repr__, KILL during repr(L), then A.__repr__ = lambda s:
   'a'; print(repr(L)) → [a].
2. Write CALL_EX's invariant at both ends: a comment at cp_call_op ("the
   first operand is always a list built here; op_call_ex reads a tuple as
   its own rewrite") and at op_call_ex's test, so a future f(*t) shortcut
   breaks loudly in review.
3. When __getattr__ ever lands (out of T4), it goes after dn_objattr.

## #47 U11 holds (reviewer). A discriminating pin for #10, and three small items (fold into U12)
1. #10 finally gets a test that can FAIL: a conditional jump can be a
   region's LAST instruction. Pin:
     class B:
         def __bool__(s): return 1
     try:
         if B(): pass
     except TypeError: print('caught')
   CPython prints `caught`. A mutation dropping dn_truthret's @start call
   must FAIL it (verifier).
2. Name the truth lengths OPL_JUMP and OPL_NOT in op_len, asserted against
   the TRB/TRL kinds' opcodes (#16.6/#45.1 style).
3. U12's dispatch table lists explicitly the native truth calls on a
   dunder's RESULT (dunders.s:273 for __contains__'s answer, :310 for the
   != inversion; iters_fc.s:501/900/979, methods.s:2050, strings.s:1728).
   An instance with __bool__ arriving there is a NOPL deviation line, not
   something a user discovers.
4. #46.1 is NOT pinned (a pause runs finallys). Re-pin it with a real
   KILL mid-repr, then repr the same container again, or report it as an
   untested guard. Don't call it pinned.

## #48 U11 first results: old-style iteration works; callable() is missing (add it)
- The corrected U10 program now matches in full, __getitem__-only
  iteration included.
- `callable()` doesn't exist ("NameError: name 'callable' is not defined").
  It's a standard builtin that libraries use often. `implementer`: add it in
  U12 (True for functions, bound methods, builtins, classes, and instances
  whose class has __call__), with a pin.
- #46.1: the verifier suspects KILL cold-resets the machine, so <rset> can't
  outlive it, and no path discards frames without running <strc>'s finally.
  If its probes confirm that, the vm_discard drop is a harmless guard with
  no reachable case: say so in the review and stop trying to pin it.

## #49 U11 VERIFIED. #47.1's pin discriminates (the corpus doesn't); #46.1 is unpinnable by construction
- Commit p47.py (the verifier's, or the reviewer's equivalent) as a pin in
  U12. With dn_truthret's @start dropped, the corpus stays GREEN; only p47
  fails. This is #10's first real test.
- #46.1 settled: KILL skips finallys, BUT then cold-resets the machine, so
  nothing survives to repr; no path discards frames, skips <strc>'s finally
  and keeps the session. The vm_discard drop is harmless defence with no
  reachable case. Say exactly that in the plan text; no pin.
- errors_gen_19 was at 99,417 torture frames before T4 began (T4-0), and
  creeps gradually (biggest step +165 at U3, from FR_KIND). Its budget raise
  stands.

## #50 U12 holds (reviewer). Two text fixes (with U13); two BINDING items for U14
Text fixes, in U13's commit:
1. The raise-stop comment in the lint: the reason is that a raise's message
   prints an instance natively under TSF_ERRMSG (U9), not "it never comes
   back".
2. The cl_dget/ts_setattr cut's reason: "str keys; a key put through
   __dict__ meets one only on a hash collision, then loud". U14 must re-read
   it once instances get real hashes.
BINDING on U14:
3. A class defining __eq__ WITHOUT __hash__ is UNHASHABLE (CPython sets
   __hash__ = None implicitly): `{A()}` and `d[A()] = 1` give "TypeError:
   unhashable type: 'A'". Today they succeed, by identity. Until U14, add
   this sentence to the (NOPL hash) deviation line now.
4. Hash-table operations get their OWN redirect records: B_IN on a dict or
   set, dict ==, and so on, each with its own PL_*, so `A(1) in {A(0): 0,
   A(1): 1}` probes by hash and calls __eq__ only on hash-equal keys, not
   on every key (today <in> iterates). Either the lint's key grows a
   distinguishing element (the first callee after the root), or U14 adds a
   test per path. Pin: a printing __eq__ with equal __hash__; the call count
   matches CPython's.

## #51 U13 holds (reviewer). Two gaps the lint can't see: a small U13b (before or right after U14), BINDING
1. FIX: sorted/min/max/sum over a NATIVE ITERATOR holding instances
   (`sorted(reversed(insts))`, `sorted(iter(x))`, `sum(iter(...), A(0))`)
   are e_frame0: bi_rs records a rerun only for afresh-iterable arguments.
   When bi_rs meets a native iterator, drain it into a list WRITTEN INTO ITS
   ARGUMENT SLOT before the loop, then record as for a list. That's exactly
   CPython's semantics for sorted(); for min/max/sum the one difference (a
   dict a dunder mutates mid-loop: CPython raises "changed size during
   iteration") is one deviation sentence. Pins: `sorted(reversed([B(2),
   B(1)]))` and `sum(iter([A(1), A(2)]), A(0))` match CPython.
2. NOPL line now: "(NOPL method call) a list method over instances reached
   other than as l.m(...)": list.sort(l), l.sort(**opts), f = l.sort; f(),
   and the same for .index/.count/.remove. A redirect through a bound method
   object is the fuller fix, if it's cheap.
3. Pin, if absent: sorted(..., reverse=True) over instances with equal
   keys keeps their original order (CPython reverses, sorts stably,
   reverses).
The lint checks that a root CAN record, not that every argument type or
call form does. Say so in its doc comment.

## #52 U13 VERIFIED: 165 __lt__ call counts below 64 match CPython one for one. One deviation line (into U13b)
When a __lt__ raises mid-list.sort(), CPython leaves the list partly
sorted in place; Threadsnake leaves it unchanged, because the sort works on
a copy and writes back at the end (that's what makes it restartable).
Python's docs promise only that the list will "likely be left in a
partially modified state", so this is within the language's contract.
Decision: a deviation line plus the verifier's pin (the list unchanged
after the raise), not an in-place write-back.

## #53 U14a holds (reviewer). U14b is MERGE-BLOCKING (amends #1's DONE condition)
T4 is not done, and is not offered for merge, until U14b is committed and
verified. The interim SystemErrors for dict/set displays, comprehensions,
dict()/set()/frozenset(), update/copy/fromkeys and set algebra over
hashable instances hit very common code (`set(points)`, `{p: ...}`).
Optional, cheap: pass <hop>'s op as its first argument rather than
the dn_hop global; if the global stays, write "read first, never later" at
<hop>'s def as well as at <ht>(9).
Noted, not a defect: the probe's restart test is address-based (as
CPython's lookdict is), so in theory it's ABA-prone. A per-table version
word is the strict fix, only if it ever bites.

## #54 (Maddy) QUOTA: the team PAUSES after U14b
Finish U13b and U14b, each verified (and U14b reviewed), then the team
stops. U15-U18 and the close wait for a later session, resumed from this
branch and this mailbox. `implementer`: when U14b is committed and its clean
export is green, write a short RESUME note in the plan text (what's
committed, what's next, the open mailbox items still binding: #43's
with-unpack REDO pin for U16, #19's U15 notes, and the deviations to
finish in U18), commit it, and stop. Keep each unit small; no extra scope.
`verifier`: verify U14a, U13b, U14b; nothing else. `reviewer`: review
U13b and U14b, then stop.

## #55 (Maddy, 2026-10-13) RESUME: U15-U18 and the close
The pause (#54) ends. Same branch, same mailbox, #1-#54 still binding.
Start from d44d9c3 (the RESUME note in docs/design/threadsnake-tier1.md).
Order: U15 (exceptions are classes, with #19 and #8.4), U16 (`with`, with
#43's with-unpack REDO pin and its mutation check), U17 (builtin bases
refused), U18 (limits, the NOPL deviations, torture). Quota is still
tight: keep each unit small, no extra scope, one commit per unit.
Watch: try_hard_classes torture is at 58,416 of 60,000 frames. When a unit
pushes it over, say whether you raise its budget or split the program,
and why; don't do it silently.
Stopping condition: U15-U18 each committed, verified in a clean export and
reviewed; then the close (docs/reviews/threadsnake-t4.md). Merge waits for
Maddy.
Resource rules are unchanged: nice -n 15, CARGO_BUILD_JOBS=4,
--test-threads=4, TS_ORACLE_JOBS=4 with the real python, ulimit -t on every
program run, no build lock (gate on 1-minute load <= 16 in the same
command). Never end a turn waiting for a notice. Commit by path, after
`git diff -- <path>`. Export prefixes: impl- for the implementer, ver- for
the verifier.

## #56 (lead) U15's scope: the reviewer's fix, not a supported subset
An instance of a user exception class is a user instance. `self.code = c`,
methods, a user `__str__`/`__repr__`, and `__eq__`/`__hash__` all work
exactly as they do on any other instance. `raise E` with a heap class
works too. The reason: custom exceptions that carry attributes are the
commonest class code there is, and a subset would mark most of them as
deviations.
The shape:
- One heap-class predicate and one dict accessor, used at every gate that
  now tests TY_INST/dn_icls, with the lint (or an assert) holding that.
- cl_call allocates a TY_EXC for exception-derived classes.
- `raise <heap class>` goes by path 1 (a REDO on RAISE).
Split it as U15a/U15b if that keeps each commit small; a natural cut is
(a) the predicate, the accessor, cl_call, attributes and methods, and
(b) raise-a-class and the dunders. Neither half may leave a path silently
wrong: anything not built yet raises loudly.

## #57 (lead) Builtin exception classes' own methods: in U17
The verifier found that `Exception.__init__(self, msg)`,
`ValueError.__str__(self)` and `__hash__ = Exception.__hash__` raise
AttributeError: a builtin exception cell has only __name__. Explicit-base
calls like these are common in older code, and #56 promises "exactly as any
other instance". So they're in U17, which is already about builtin bases.
Build `__init__`, `__str__`, `__repr__`, `__hash__`, `__eq__` and `__ne__`
on the exception cells, reached the way object.__init__ is. Each one gets a
pin against CPython.
`with_traceback`, `int.__mro__` and `list.__bases__` aren't built; they get
deviation lines in U18 (#19.2's citation of with_traceback is corrected
there).

## #58 (lead) U16c, merge-blocking: the with ops' raises, and dunder lookups that allocate
1. The reviewer found that vm_push's own raises (RecursionError, the
   interrupt poll, argument TypeErrors, MemoryError) land after
   BEFORE_WITH/WITH_EXIT have advanced vm_ip, so the with region claims
   them. A wrong-arity `__enter__` then runs `__exit__`, which can swallow
   the error, and a wrong-arity `__exit__` leaves a stale vm_exc.
   Fix: a 1-byte NOP after each op, with cp_calllike staying total (the
   exemption goes). The verifier's two programs are the pins.
2. Every dunder lookup can allocate the name's str (cl_find → nm_str), so
   each of the ~25 dn_icls callers that holds its operand only in t0 is
   one cache miss away from the dn_truth bug U16 fixed.
   Fix: dunder lookups never allocate. Make the dunder key strs at boot and
   keep them rooted, and measure the boot cost.
   Verifier: first, a program that shows the exposure before the fix (a
   torture run where the str cache misses on a dunder lookup with the
   operand unheld), so the fix has a RED.
Order: U16b (map/filter + the lint), then U16c, then U17.

## #59 (lead) The remaining units, in order (U18 landed at 348f23c)
1. U16c (#58, MERGE-BLOCKING): a NOP after BEFORE_WITH and WITH_EXIT,
   with cp_calllike total again (pins rv_a.py, rv_b.py); dunder key strs
   made at boot and rooted, so lookups never allocate (measure boot).
2. U16b: map()/filter() over an instance iterator raises "not iterable"
   (the verifier's repro; pins `map(str, it)`, `filter(None, it)`). Plus
   the lint's routing check: every_instance_gate_takes_an_exception makes
   the TY_EXC branch reach the same label as the TY_INST branch, or a named
   routine that asks the class; anything else is named with a reason
   (objects.s ts_print_repr, methods.s:529).
3. U17b (#57): __init__, __str__, __repr__, __hash__, __eq__ and __ne__
   on the builtin exception cells. Also the reviewer's U17 item: the
   types CPython itself won't subclass (bool, range, NoneType, the
   iterators) get CPython's "type 'bool' is not an acceptable base type",
   and the deviation section lists only the types CPython does subclass.
4. U18b: the deviation lines (with_traceback, int.__mro__,
   list.__bases__; #19.2's citation corrected), the Pythia `raise N C`
   wording (ec_throwown's message), and `raise 5 from Q` calling Q's
   __init__ (fix it in <raise> or write a deviation line).
5. The close: docs/reviews/threadsnake-t4.md.
Re-read this mailbox before every commit.

# Review: Threadsnake T4 (classes)

Design: `docs/design/threadsnake-tier1.md`, the T4 plan (its RESUME note and
each unit's "as built" note).

Branch `feature/threadsnake-t4`, 2026-10-11 to 13, paused once after U14b
(#54). Rulings: `docs/reviews/threadsnake-t4-mailbox.md` (59 numbered
entries).

## Outcome

T4 is built: 43 commits from `1adae99` (its base on `main`) before this
close, U1 to U18 with their follow-up units. Merge waits for Maddy.

**Threadsnake gained:**
- **Classes:** the class statement, instances, `__init__`, methods, C3
  MRO, `super()` in both forms, `isinstance`/`issubclass` over one
  hierarchy (classes and builtin types as data), `type(name, bases, ns)`,
  `getattr`/`hasattr`/`setattr`/`delattr`, `staticmethod`, `classmethod`,
  `property`, class decorators, `C.__dict__` and `vars()`.
- **Dunders**, each one Python frame (no helper frame, no native stack):
  - **At the opcode (path 1):** arithmetic, comparisons, `in`, truth,
    `len()`, items, calls, iteration, `__str__`/`__repr__`, `__hash__`,
    and `with`'s `__enter__`/`__exit__`. A frame kind (FR_KIND) tells
    `dn_ret`, the one place a result is seen to, how to deliver it.
  - **Inside native loops (path 2):** `sorted()`, `list.sort()`,
    `min()`, `max()`, `sum()`, `==` between containers, `list.index` and
    the rest, and every dict and set operation. The whole operation is
    sent to a prelude function in bytecode. A total dispatch table with
    a call-graph lint holds every route, and each one that isn't sent
    (a NOPL line) is a pinned deviation.
- **Exceptions are classes (U15):** `class E(ValueError)` with
  attributes, methods and every dunder, `raise E` (its own `__init__`
  runs), `except`, Pythia's CATCH filter and FRAMES, and explicit-base
  calls (`Exception.__init__(self, msg)`).
- **`with` (U16):** several items, and `__exit__` on the end, return,
  break, continue and exception, swallowing on a true answer.
- **The REPL's line history (U1):** Up and Down over the last 10 lines.
- A builtin type as a base is refused in a deviation's words (U17), or
  in CPython's for the types CPython won't subclass either.

**Verified at the end** (the implementer's clean exports, every unit
from U15a on):
- lib 449, oracle normal and under torture (collection at every
  allocation), oracle rest 19, pythia 77: all green at U18b.
- A mutation for #43 (gen_opcall's at-op FR_IP restored) fails the
  with-unpack pin, so REDO is live.
- A mutation for #59.2 (op_binary's TY_EXC sent elsewhere) fails the
  gate lint.
- The verifier's 22 unseen U16c programs pass under torture, but they
  pass at f52c789 too, before #58.2's fix: #58.2 (a dunder's name str
  in ROM) shipped as hardening with no failing test. U16c's commit
  message calls them its RED; that was wrong. `the_rom_name_strs_are_whole`
  checks the slots' format, not the exposure.

The Consequences check (the plan's U18 note) was re-run for this close
against the code, not the notes: the with ops push their dunders' frames
with a NOP after each (trys.s cp_with_item); no new T4 code in dunders.s,
exc.s or classes.s runs the VM; gc.s marks an exception's cells from
EX_CLASS to EX_FLAGS, EX_DICT among them, and the ROM name strs are
outside the heap; TS_BC_VERSION is 5. Its three lines first written
as passed while open (#58.1, #58.2, #59.2) are marked with the commits
that fixed them. The verifier's final pass and the reviewer's own
Consequences check are theirs to record.

## What T4 cost

Frames against T4-0 (the verifier's baseline at `d6b24a2`, k0):

| | T4-0 | T4 | |
|---|---|---|---|
| call | 157 | 164 | +4.5% (#17: FR_KIND's test in op_return) |
| dict.get | 169 | 174 | +3.0% |
| sorted | 224 | 227 | +1.3% |
| raise_keyerror | 206 | 214 | +3.9% |
| iters | 340 | 318 | -6.5% |
| sorted key | 653 | 635 | -2.8% |
| raise_hasattr | 436 | 80 | -82% (#38, #39) |
| while, for, call kw, append, split, lower().split() | | | within 1% |
| boot | 54 | 56 | +2 frames |

ROM (highest + 1): $FE 57,767 -> 52,710 (U6b's bank move, 172 messages to
$FC), $FD 19,428 -> 40,955 (the prelude's T4 sources), $FC 21,527 ->
53,647. try_hard_classes under torture: 55,004 at U2, 58,462 at the end, in
its 60,000 budget (never raised).

## What the review changed

These findings changed what shipped:

- **#5, #8, #9: one convention for a suspended frame.** Every frame push
  saves FR_IP past the op. A kind that runs its op again finds the
  op's start from the kind, whose ops all have one length (asserted).
  A raise made after a dunder returns is looked up at the op (#10).
  #42 caught that U9 had never built REDO; #43 made U16 prove it live.
- **#8 Root 2: a total dispatch table.** Every route from an op, builtin
  or method to a choke point (ts_eq, ts_hash, ts_binary, ts_print_repr,
  ht_find) is either recorded and sent to bytecode, or a NOPL deviation
  line. A rom.rs call-graph lint fails the build on a path the table
  lacks.
- **#36, #41: declined dunders.** "Its dunders declined" is consumed at
  the choke point, so a native re-run can never loop or call a dunder
  twice.
- **#44, #49, #50, #51: the verifier's unseen programs** found GC hazards
  in print(*args) redirection, a recursive repr through instances,
  unhashable `__eq__` classes, and iterators that sorted() had to drain.
- **#56: an exception of a class's own is a full instance.** This
  replaced a planned "supported subset". The U15a/U15b split kept each
  half loud where it wasn't built yet.
- **#58: two with-op holes, merge-blocking.**
  - vm_push's own raises landed past BEFORE_WITH and WITH_EXIT, so a
    wrong-arity `__enter__` ran `__exit__`, and a wrong-arity `__exit__`
    left a stale exception. Fixed with a NOP after each op and
    cp_calllike total again.
  - Every dunder lookup could allocate its name's str. The names'
    strs now live in ROM, after the first fix (a rooted heap tuple)
    pushed boot +2 frames and try_hard_classes over its torture budget.
    No program was found that fails without it: hardening.
- **A U11 GC defect, found by U16's torture run:** NOT and the
  conditional jumps popped their operand before the dunder lookup.
  dn_truth holds it now.
- **#57, #59:** explicit-base exception methods, CPython's words for
  bool/range/slice/NoneType bases, map()/filter() over instance
  iterators, and a lint that checks where an exception is routed, not
  only that it's tested.

## Accepted deviations (pinned, `docs/threadsnake-deviations.md`)

- An uncaught exception's line and a Pythia pause's message print its
  args natively, never its class's `__str__` (#5.3).
- A class's `__dict__` is a snapshot. A dunder must be a Python function.
- A builtin type can't be a base. A with's bracketed items are a
  SyntaxError.
- An exception's own fields can't be set.
- `throw(C)` and Pythia's `raise N C` need `C()` when C has its own
  `__init__`.
- `with_traceback()`, `int.__mro__` and `list.__bases__` aren't built.
- The NOPL lines:
  - a view's set operators;
  - isdisjoint/issuperset given an iterator;
  - type()'s namespace;
  - bound method objects and `**opts` on list methods;
  - the truth of zip's `strict=` and splitlines's `keepends`;
  - the truth of `__contains__`'s, `!=`'s and `__exit__`'s answers.
- Sorting 64 or more instances compares in another order (the result
  and stability match). A raising sort leaves the list as it was.

## Process notes

- **The pause worked.** The team stopped after U14b on quota (#54) and
  resumed from a RESUME note in the plan and the same mailbox (#55). No
  context was lost.
- **A missed re-read.** The implementer committed U17 and U18 without
  re-reading the mailbox, after #57 and #58 had landed. They became
  follow-up units (U16b, U16c, U17b, U18b) rather than amends, in #59's
  order.
- **A stale build, caught.** A mutation in the scratch export was
  restored with `rsync -a`, which kept an older mtime, so cargo didn't
  rebuild for one suite run. The run was discarded and redone. The
  export now syncs by checksum without times.
- **Late messages.** Teammates' messages from U15 on reached the
  implementer only after its last commit, in one batch; the mailbox
  carried the binding ones (#56-#59) in time. U18c folded in the rest:
  the gate lint's per-exemption counts, the Consequences marks, and the
  `<raise>` cause/context pins.
- **A truncated log, not a bug.** A runner script cut its output at 60
  lines and looked like a lost program end. The script was fixed.

## Consequences check (reviewer)

Checked against the code at e92a96f, not against the unit notes. Each line is the design's Consequence, then what holds it.

- **Slice 1's promises hold.**
  - CPython is the oracle, and every T4 deviation has a line and a pin (U15-U18b, every NOPL line).
  - Python calls stay off the hardware stack. `a_500_deep_add_chain_leaves_the_native_stack_flat` (tests/threadsnake_oracle.rs:453) samples S at every instruction.
  - The width lint (`threadsnake_routines_are_assembled_at_their_declared_widths`) and `assembles_with_vectors_in_place` stand.
  - Palimpsest is untouched (rom/palimpsest.s has no diff). bridge.s only adds `getlnh`, and `getln1` stays for the monitor's `*`.
- **No Python runs inside a native helper. This holds by structure, not by tests.**
  - `vm_run` has exactly four callers, all top-level: `ts_repl`, `ts_rerun`, `ts_serve`, and `ts_prelude_run` at boot. Nothing native re-enters the dispatch loop.
  - Path 1 pushes a frame from the op handler and returns to dispatch.
  - Path 2 (`ts_frame_needed`, `gen_opcall`) resets S to `vm_s0` through `ts_clear_native` before sending the op to the prelude. `raise C` goes through `<raise>` the same way.
  - `dn_ret` is the one place a dunder's result is handled.
  - The dispatch-table lint and `every_instance_gate_takes_an_exception` (routing, since U16b; the per-routine count since U18c) hold the entries.
  - One plan line wasn't built as written: "a capture open when a dunder's frame is pushed is a SystemError, checked in the dunder call." There is no such check. The rule still holds by construction. Each of the 13 `ora #TSF_CAPTURE` sites closes its capture inside one native routine. `str()` tests for an instance and tail-calls before it opens one (builtins.s:276). Every redirect drops the capture in `ts_clear_native`.
- **Errors stay catchable, and their uncaught text is unchanged.** The T3 corpus keeps its output (the verifier's final pass). An exception of a class's own prints its `__qualname__` line as 3.13 does. A user `__str__` on an uncaught exception is the pinned #5.3 deviation.
- **The bytecode stays private.** TS_BC_VERSION is 5, and nothing writes bytecode out.
- **The GC stays complete.**
  - Every T4 heap type is in `gc_scans` and marked over exactly its cell fields:
    - TY_CLASS: CL_NAME up to CL_MODULE+4; the epoch, property and mask words sit above that and aren't cells.
    - TY_INST and TY_SUPER: +4 and +8.
    - TY_DESCR: up to DS_SIZE.
    - TY_EXC: EX_CLASS up to EX_FLAGS, which takes in EX_DICT.
  - The ROM name strs (U16c) are safe as heap strs. `gc_mark`'s only bound is `>= HEAP_BANK`, and its mark write to $FC is dropped (mem.rs `Target::None`, and real ROM ignores writes). TY_STR has nothing inside to scan. No block move, hash field or in-place write touches a str.
  - The rooting defect U16 found (dn_truth) was one case of a class: dunder lookups that allocate. U16c closed the class, not just the case: a dunder lookup now never allocates. That change shipped without a failing test of its own; the verifier's 22 first-lookup probes pass before it too.
  - Native state: every word cleared on abandon is on `ts_clear_native`'s list. The words not on it (`mc_null`, `dn_hop`, `srt_key`/`bi_keyf`, `pr_mark`, `c3_*`, `bo_args`) are each written fresh by the operation that reads them.
- **A forward risk, from the design's own "what would show the proposal wrong" ("banks $FC-$FE fill before T6").** From T4-0 to T4, measured as highest+1:
  - $FC: 21.5K → 53.6K.
  - $FD: 19.4K → 41.0K. That's 21.5K of prelude source text.
  - $FE: 57.8K → 52.7K, after moving 172 messages to $FC; its own cap is 61,440.
  - T4 took about 49K; roughly 45K is left for T5 and T6, which hold formatting, modules, the ProDOS reader and the `iigs` machine API.
  - Recommendation: T5's plan opens with a bank budget per slice. It should look first at shrinking $FD's prelude source (tokenised or pre-compiled in ROM, which keeps the bytecode private) before any new native code.

Verdict: T4 holds against its Consequences. There's one text fix (the capture guard's "by construction" line in the plan) and one forward risk (bank room for T5/T6).

## The verifier's final pass

Every code unit from U15a to U18c was verified in its own clean export (`git archive` of the commit, its own target dir), with the full suites run each time. The last full pass was at `52d9016`. The ROM is unchanged from there to `aa2e98a`: U18c touched only rom.rs's tests, docs and one corpus program. At `aa2e98a` the verifier re-ran lib (the gate lint) and the oracle, normal and torture, which covers raise_class_cause.py. All green. After the merge (`2ee2f8d`), the whole workspace passes on main.

**Suites at the end:** lib 449, oracle normal and torture, oracle rest 19, pythia 77, and every other test binary.

**Totals against T4-0:**
- The close's bench table matches the verifier's numbers row for row: while 322, for 132, call 164, call kw 242, append 187, lower().split() 213, split 164, dict.get 174, sorted 227, iters 318, sorted key 635, raise_keyerror 214, raise_hasattr 80, boot 56.
- ROM (highest+1): $FE 52,710, $FD 40,955, $FC 53,647.
- try_hard_classes under torture is at 58,462 of its 60,000 budget. It was 58,416 when the team resumed; U15-U16 added 46, and nothing after U16 moved it. errors_gen_19 is at 100,160.

**Unseen programs** (CPython 3.13.15 as the oracle; about 120 programs):
- These match, normal and under torture:
  - exception subclasses: args, str, repr, `__mro__`, except by base and tuple, KeyError's subclass str, mixins, cause and context, `raise C` with C's own `__init__`;
  - `class S(StopIteration)` ending loops and every consumer;
  - `with`: swallowing, return/break/continue, nested items, yield, throw;
  - map/filter over instance iterators;
  - explicit-base exception methods;
  - CPython's exact refusals for bool/range/slice/NoneType/function/iterator/generator bases;
  - the raise-from ordering (`raise 5 from Q` never calls Q's `__init__`; `raise Q from 5` calls it, then raises TypeError; `raise 5 from 6`).
- Every NOPL probe is loud (SystemError) where its line says, and never a wrong answer.

**What the running system decided:**
- **Refuted a plan line before code (U15).** CPython 3.13 prints `E: msg` for an uncaught user exception, not `__main__.E: msg`; only 3.9 does that.
- **Citation gaps (U15).** An 18th EX_CLASS reader (dn_stopnext), the CATCH filter's own ex_parent walk, and two KeyError identity tests. All were built through ex_isa.
- **Bugs found by unseen programs:**
  - map()/filter() rejected instance iterators (pre-existing; fixed in U16b);
  - builtin exception classes had no methods (fixed in U17b);
  - `Exception.__str__(KeyError('k'))` gives `'k'`; CPython gives `k`, because BaseException.__str__ is str(args[0]) and only KeyError.__str__ uses the repr. **Open: the first fix in T5 (T5 mailbox #1).**
- **#58.1, the reviewer's prediction, confirmed.** A wrong-arity `__enter__` ran `__exit__`, which swallowed the error; a wrong-arity `__exit__` left a stale exception. Both were RED at f52c789 and GREEN at d885f31.
- **#43, REDO is live.** With gen_opcall reverted to an at-op FR_IP, the with-unpack pin fails ("ValueError: iter raised" escapes and `__exit__` never runs).
- **#58.2 had no RED.** The 22 first-lookup programs pass at f52c789, before the ROM-str fix, as well as after. The same 22 at 86eb620 catch exactly one bug, dn_truth's (fixed in U16), so the method can see such a bug. #58.2 shipped as hardening.

**Untested:** a `with` at the recursion limit under torture (over a 300 s CPU cap; it matches in normal mode). Pythia's CATCH filter on a user class was tested only through the implementer's own pin.

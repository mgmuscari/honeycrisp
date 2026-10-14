# Review: Threadsnake T5 (formatting)

Design: `docs/design/threadsnake-tier1.md`, the T5 plan (the bank budget
and each unit's "as built" note).

Branch `feature/threadsnake-t5`, from main at 2ee2f8d (T4 merged),
2026-10-13 to 14. Rulings: `docs/reviews/threadsnake-t5-mailbox.md`.

## Outcome

T5 is built: the plan (3acaf04, 0efea9a), T5-0, U1-U5 with U3b, U5b,
U5c and U5d, and U6 with U6b, U6c, U6d and U6e, one commit each (U6d is 6cf1edd's test cleanup, then 0c3456f's KILL fix). Merge waits for Maddy.

**Threadsnake gained:**
- **`%`:** `%s %r %a %d %i %u %x %X %o %c %%`, the `- + space # 0`
  flags, widths and precisions with `*`, a tuple, one value or a mapping
  (`%(name)s`), with CPython's errors in CPython's order.
- **The spec mini-language and `format()`:** fill, align `< > ^ =`,
  sign, `z`, `#`, `0`, width, `,` and `_` grouping (zero padding grouped
  as 3.13 does), precision on strs, types `b c d n o x X s`.
- **`str.format`:** automatic, numbered and keyword fields, `.attr` and
  `[key]` chains, `!s !r !a`, nested specs, `{{ }}`; the parse as
  CPython's MarkupIterator, its errors word for word.
- **f-strings,** compiled to CONVERT, FORMAT and BUILD_STRING: `=`,
  conversions, nested specs, nested f-strings, PEP 701's quotes, `rf`,
  `fr`, `f'''`.
- **Instances:** `__format__`, `__str__` and `__repr__` from every
  surface. Path 1 (a dunder's own frame) at CONVERT and FORMAT and at
  `format()`/`ascii()`; path 2 (the native loop redone in bytecode) for
  `%`, `str.format` and containers holding instances. `object.__format__`,
  `int.__format__`, `str.__format__` and `x.__format__`; `__class__` on
  every builtin value.
- **`ascii()`.**
- **Strings:** triple-quoted and raw literals everywhere, adjacent
  literals folded at compile time, 3.13's docstring dedent.
- **The REPL** goes on inside open brackets and triple quotes, and
  Ctrl-C at its prompt throws the statement away.
- Carried from T4: `BaseException.__str__` of a KeyError is
  `str(args[0])`; KeyError's own `__str__` keeps the repr.

**Verified (my clean exports, every unit):** lib 456-461 and the
oracle's normal run (20 tests, the whole corpus) green at each commit;
each unit's new programs under torture; the full torture corpus
(collection at every allocation) green on U6's, U6b's and U6c's
trees.

## What T5 cost

ROM (highest + 1):

| | base (2ee2f8d) | T5-0 | T5 (U6c) |
|---|---|---|---|
| `$FC` | 53,647 | 51,979 | 61,277 (+9,298 on T5-0) |
| `$FD` | 40,955 | 34,322 | 38,095 (+3,773) |
| `$FE` | 52,710 | 52,710 | 53,333 (+623) |

T5's `$FC` stayed under mailbox #7's 10.5K stop. `$FC` has 4,259 bytes
left: T6b's plan starts in `$FD` (#7, #8). T5-0's re-indent of the
prelude by tabs paid for most of `$FD`'s growth.

Frames against T5-0 (70ce68a), T4's set and two of T5's:

| | T5-0 | T5 | |
|---|---|---|---|
| while | 322 | 323 | |
| for, call, call kw | 132, 164, 242 | the same | |
| append | 187 | 188 | |
| lower().split(), split | 213, 164 | 214, 164 | |
| dict.get | 174 | 176 | +1.1% |
| sorted, iters, keyed sort | 227, 318, 635 | 227, 318, 636 | |
| raise_keyerror, raise_hasattr | 214, 80 | the same | |
| boot | 56 | 56 | |
| `'%d %s' % (i, s)` ×1,000 | (TypeError) | 167 | |
| `f'{i} {s}'` ×1,000 | (SyntaxError) | 138 | |

The hot-path shift the verifier measured after U5 (#22) was U3b's
mt_jname call on every method call's name; U6 reads it inline again
(append 190→188, dict.get 178→176).

## What the review changed

These findings changed what shipped:

- **One core (#2).** `%`, the spec, `.format` and f-strings share one
  record and one layout; the prelude's drivers hold no second copy of
  the mini-language. `<pmod>` runs the native `%` twice (collect, then
  take), `<pformat>` walks the native parser's fields.
- **`str % x` before any dunder (#2.2):** op_binary takes a str's `%`
  before its instance gate, so `'%s' % P()` never asks `P.__rmod__`.
- **Containers holding instances at FORMAT, CONVERT, `format()`,
  `ascii()` (#3):** records to `<strc>`/`<ascii>`; the NOPL lines
  became PL lines at U5.
- **Shared readers and message templates (#8, #9):** one character
  reader and one decimal reader; the "not allowed", "Single '{'",
  "cannot switch" families as templates (571 bytes back).
- **`<format>` (#10, #11):** "format" is both a builtin and a method
  name; one routine each way maps it, with a lint, after `fn_desc`
  printed `str.<format>()`.
- **A field's `.attr` interned (#12.8, #13), merge-blocking:** 671
  distinct names ran the name table out. U3b looks it up as getattr
  does, never interning; pinned with 700 names.
- **Triple-quoted and raw strings (#15, #16):** built for every literal
  rather than refusing `f'''`, because T6's `bisect.py` needs them; the
  docstring dedent came with them.
- **`%`'s error order (#18, #19):** the first pass's errors no longer
  jump ahead of the values' `__str__`s (U5c).
- **The REPL (#21, #23, #25-#27):** continues inside brackets and
  triple quotes; a backslash in a one-line string no longer leaves a
  `...` waiting; Ctrl-C at the prompt discards the statement (the only
  way out of a `...` before was its closer).
- **`__format__` and `__class__` on builtins (#17, #21).**
- **KILL at the prompt (Maddy, #30):** cancels the agent's half-typed
  statement, so the user's next Return can't run it (U6d). It touches
  `rom/palimpsest.s` (KEYIN's dropped key waits again through KSW): the
  Consequences check's "Palimpsest is untouched" holds through U6c only.
  U6e (mailbox #34, #35) confines that re-wait to while Threadsnake's
  prompt hook holds KSW (`kq_rewait`), so every other KSW hook keeps
  KEYIN's own wait, pinned with a foreign hook that jsr's KEYIN.
- **A raw f-string's `\\` before its quote (#28):** paired with the
  quote, so the text ran past it (U6c).

Found by the work itself:
- U1's `%` lost an instance mapping across `dn_findt` (fm_dict got the
  class); `'abc' % G()` hid it until U5's `'%(a)s' % G()`.
- Bank `$03`'s Tier 1 state block was full at U5: four small variables
  moved past the indentation stack, asserted.
- CPython 3.13 dedents docstrings; `__doc__` needed it once docstrings
  could span lines.

## Accepted deviations (pinned, `docs/threadsnake-deviations.md`)

- Formatting has no float types: `e E f F g G %` and `%e %f %g` are a
  ValueError on an int (`fmt_float_dev.py`).
- `%c` takes 0..255, as `chr()` (`percent_c_dev.py`).
- (NOPL format) `%` looking a key up in an instance mapping is the
  SystemError; a mapping changed by a value's `__str__` is looked up
  again (`percent_inst_dev.py`, `percent_mutate_dev.py`).
- A builtin type's `__format__` is `format()`: its repr and one
  message differ (`format_method_dev.py`).
- No TabError (`taberror_dev.py`; the fix is T6a's).
- A formatted str past 64 KB is MemoryError (`fmt_huge_dev.py`).

## Process notes

- **The mailbox carried every ruling in time.** Each unit re-read it
  before its commit; U3b, U5b, U5c and U5d were units the mailbox
  added, taken in the order it gave (U5d before U6 meant setting U6
  aside, staged, and building it on top).
- **Units with docs in flight:** when a mailbox unit cut in, its files
  were committed alone and the other unit's edits put back after;
  each commit's tree was the one its clean export tested.
- **A trailer guessed, then measured:** U5c's first commit carried
  estimated ROM trailers; it was amended (not pushed) to the measured
  ones. Trailers are measured in the export from then on.
- **Over estimate, said so:** U5b ($FD +846 against 300-400) and U5d
  ($FE +226 against 100-150), each in its commit with why.
- **The pythia binary was missing from my exports** (lib and oracle
  only), so U5d's break of `no_queued_key_is_taken_after_kill` (its
  Return-per-iteration cleanup now continues at `...`) reached the
  verifier first. 6cf1edd first mended only the test (a Ctrl-C
  cleanup, option B); Maddy's #30 asked for option A, built in 0c3456f:
  a KILL at the prompt cancels the agent's statement, which mends the
  test too. Every export runs pythia since (79 with U6e's pin).
- **A torture run killed and redone:** U6's first full torture run was
  stopped when #23 put U5d ahead of U6; it ran on U6's tree after, and
  again on U6b's and U6c's.

## The close's own checks

- The full torture corpus: green on U6's (320d1b6), U6b's (74fbc1b)
  and U6c's (86c0f32) trees, about 2¼ minutes each at 4 jobs.
- The Consequences check, the verifier's final pass and the reviewer's
  verdict are theirs to record.

## Consequences check (reviewer)

Checked against the code at 86c0f32, not the unit notes. Each line is the design's Consequence, then what holds it.

U6, U6b, U6c and U6d were reviewed with it.
- U6's `__class__` and `__format__` on builtin values go through mt_xattr. `__format__` is format(), bound by cl_bind, a pinned deviation.
- U6b's Ctrl-C copies the attention path: rh_cc is tested after py_attreq, and the cancelled line isn't stored. The rp_scan backslash fix covers raw strings too.
- U6c pairs a raw f-string's `\\`.
- U6d (0c3456f) makes a KILL at the prompt cancel the agent's half-typed statement (mailbox #30).

- **Slice 1's promises hold.**
  - Every T5 deviation has a line and a pin (the six above).
  - Python calls stay off the hardware stack. T5's dunders are frames: FRK_CVS/CVR/CVA/FMT/FMTS at CONVERT and FORMAT, and FRK_FMTC/ASCC by tail call. The one native recursion, a spec's nested fields, is bounded at two levels (fm_depth).
  - The width lint and `assembles_with_vectors_in_place` stand.
  - Palimpsest changes only KEYIN's dropped-key wait (0c3456f and U6e, below); bridge.s changes getlnh and br_attkey.
- **No Python runs inside a native helper.**
  - vm_run still has exactly four callers, all top-level (repl.s).
  - format.s reaches Python only by path 1, a frame pushed from the op, or by path 2, ts_frame_needed and then a prelude function.
  - <pmm> and <fsplit> are native builtins that bytecode calls. They call nothing back.
  - The dispatch-table lint sees the $FE op handlers through their jsl into format.s. The verifier's mutation, deleting op_convert/op_format, failed it with both paths named.
  - What the lint can't see is held by pins (format_dunder*.py): an instance at the top of FORMAT or CONVERT leaves through ts_frame_needed, which is a cut.
- **No frame runs with a capture open.**
  - Every T5 capture opens and closes in one routine, either inline or through the fm_open/fm_close pair: fm_mod, bi_format, bi_ascii, sx_format, fm_opconv, fm_opfmt, <fsplit>.
  - Each tests for an instance, and pushes path 1's frame, before it opens a capture (e.g. bi_format's fm_fmtinst, fm_opfmt's fm_inst).
  - A raise drops the capture in ts_err_begin, and a redirect drops it in ts_clear_native.
  - A full capture during % is a MemoryError, never written to the screen, because pr_flush is print's alone. The verifier checked it, normal and torture.
- **$FC's state rule holds.**
  - The fm_* words are set again at each entry.
  - The one word that a raise can leave set mid-pass, fm_pm (<pmm>'s pass), is on ts_clear_native's list (repl.s:743).
- **Errors stay catchable, and the uncaught text is unchanged.** The T4 corpus keeps its output (the verifier's final pass).
- **The bytecode stays private.** TS_BC_VERSION is 6, and nothing writes bytecode out.
- **The GC stays complete.**
  - T5 adds no heap type.
  - The format state's pointers aren't roots, but their objects are: op_binary's operands stay on the VM stack, and str.format's looked-up object is held in gc_tmp.
  - The full torture corpus is green on U6, U6b and U6c.
- **The REPL's continuation state doesn't cross statements, and a KILL can't leave the agent's fragment behind.**
  - rp_dep, rp_tq, rp_skip and rh_ag are zeroed only at ts_repl's head, beside rp_len and rp_block. Every exit to the prompt goes there.
  - A KILL never ended the line being typed. Since U5d, an agent fragment with an open bracket was an open statement, which failed `no_queued_key_is_taken_after_kill`.
  - 0c3456f: br_attkey's once-a-frame poll returns Ctrl-C to getlnh when the statement holds the agent's keys (rh_ag) and the card is KILLED. The pin `a_kill_mid_line_then_the_users_return_runs_nothing` is RED at a0d3b61 and green at 0c3456f, and pythia ran 78 three times.
  - Palimpsest changed in one line for it: KEYIN waits again through KSW after dropping a KILLed key, only while br_attkey holds KSW (kq_rewait). Every other KSW hook keeps KEYIN's own wait.
- **One thing the code relies on without saying so.** fm_opfmt's FORMAT 0 pushes a '' spec cell past the compiler's depth, which is one of CO_SPARE's two cells. Every other spare-cell user asserts CO_SPARE (dunders.s:1066, gens.s:825), and this one doesn't. Add the one-line .assert with the next format.s touch. *(Done in the close's commit: `.assert CO_SPARE >= 1` in fm_opfmt.)*
- **Not pinned, accepted:** a live Pythia session cancelling a line with Ctrl-C. The type-ahead pin covers the agent's key path, and the deviation bullet states the behaviour.
- **Forward, from the budget (#6, #7):**
  - $FC has 4,259 bytes left, so T6b's plan starts in $FD.
  - T6a's first unit re-keys `the_compile_never_polls` to the compiler's files and gives messages a home in $FD before runtime code goes there.
  - $FF's 8,538 bytes are the ProDOS reader's overflow, not its home.
  - TabError is T6a's.

Verdict: T5 holds against its Consequences. There's one text fix (the CO_SPARE assert in fm_opfmt) and the forward items above for T6a's plan.

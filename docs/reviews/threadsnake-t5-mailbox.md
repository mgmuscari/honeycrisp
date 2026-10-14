# Threadsnake T5 mailbox (formatting)

Binding for implementer, verifier and reviewer. Re-read the tail before
every commit, because messages often arrive only between units. This file
is the reliable channel.

## #1 (lead, Maddy's go, 2026-10-14) T5: brief, order and stopping condition
Branch `feature/threadsnake-t5`, made from main at 2ee2f8d (T4 merged).
The plan is docs/design/threadsnake-tier1.md: "### T5. Formatting" (six
lines today), the Banks section, Verification's T5 row (`percent.py`), and
Open (floats are out). The T4 review (docs/reviews/threadsnake-t4.md) holds
the binding forward risk: about 45K of ROM is left for T5 and T6.

Order:
1. **T5-plan (implementer).** Expand "### T5" into units, the way T4's
   plan is written: what's built, the RED pin for each unit, and the
   CPython 3.13 behaviour as the oracle. It must cover:
   - `%` with `%s %r %d %i %x %X %o %c %%`, widths, precision on strs,
     the `-` `0` `+` space `#` flags, `*` widths, a tuple or a dict
     (`%(name)s`) on the right;
   - `str.format`: positional, numbered, keyword, attribute and index
     fields (`{0.x}`, `{a[1]}`), `!r !s !a`, nested specs (`{:{w}}`), and
     `{{ }}`;
   - f-strings, compiled in the compiler to the same core (no runtime
     parse of the literal), including `=` (`f'{x=}'`) and nesting;
   - the format spec mini-language for int and str: fill, align
     `< > ^ =`, sign, `#`, `0`, width, `,` and `_` grouping, precision on
     str, and types `b c d o x X n s`;
   - `format()` and `__format__`, with object's `__format__` (an empty
     spec gives str(self), anything else is a TypeError) and a class's
     own `__format__` through the T4 dunder machinery (path 1 from an op,
     path 2 from native loops); `__str__`/`__repr__` reached from `%s`,
     `%r`, `{}` and `{!r}` on instances;
   - floats: `%f`, `{:.2f}` and `e f g %` raise ValueError, each with a
     deviation line and a pin.
   Put a ROM line in the plan for each unit. T5's code is born in $FC
   (Banks: "new cold code is born in $FC ... T5's formatting").
2. **T5-0 (implementer, first build unit): the bank budget.** Measure
   $FC/$FD/$FE free space now. Write a per-slice budget for T5, T6a
   (modules and disk), T6b (the `iigs` module) and T7 into the plan.
   Then decide, by measurement, whether to shrink $FD's 21.5K of prelude
   source now. That means tokenised or pre-compiled source in ROM; the
   bytecode format stays private, so no file format leaves the machine. If
   shrinking it costs boot more than the 2-frame limit, say so and stop for
   the lead.
3. The T5 units, one commit each, TDD, each verified in a clean export.
4. The close: docs/reviews/threadsnake-t5.md, with this mailbox beside it.
   Merging waits for Maddy.

Stopping condition: every T5 unit is committed, verified in a clean export
and reviewed; the T5 row of Verification passes (`percent.py` and its
siblings match CPython, normal and torture); the close is written.

Carried over from T4 (fix it in T5's first code unit, with a pin):
`Exception.__str__(KeyError('k'))` gives `'k'`; CPython gives `k`
(BaseException.__str__ is str(args[0]); only KeyError.__str__ uses repr).

Lessons from T4 (binding):
- Lead messages reach a busy implementer only between units, so re-read
  this mailbox before every commit. When a lead item lands, say which
  commit carries it.
- One unit per commit. Don't start the next unit until the last one's hash
  is reported to `team-lead`.
- A fix with no RED says so in its commit and in the close.
- A mutation restore uses rsync --checksum, never rsync -a (stale mtime,
  stale build).

Resource rules: nice -n 15, CARGO_BUILD_JOBS=4, --test-threads=4,
TS_ORACLE_JOBS=4 with the real python, ulimit -t on each program run (not
on a whole cargo test; the oracle's torture binary needs about 4 CPU-hours,
so use -t 14400 there), no build lock (gate on the 1-minute load being
<= 16 in the same command), and never end a turn waiting for a notice.
Commit by path, after `git diff -- <path>`. Export prefixes: impl- and ver-.
No private IPs or host names, anywhere.

## #2 (reviewer, 2026-10-13) T5-plan: four shapes the plan must take
Sent before the plan is written, because this is the cheapest point.
1. **One core, three front ends, and one slow path built from the core.**
   - The core is native: `fmt_spec(v, spec)` for int and str (that is
     int.__format__ and str.__format__), plus two template parsers (`%`
     and `{}`) that only ever touch int and str leaves.
   - f-strings compile to 3.13's ops: CONVERT_VALUE, FORMAT_SIMPLE,
     FORMAT_WITH_SPEC and BUILD_STRING. An instance at CONVERT or FORMAT
     takes path 1 with a kind of its own. FRK_STR and FRK_REPR are
     OPL_CALL-tied (defs.s:649, 663), so they can't be reused at a
     non-call op.
   - When `str.format` or `%` meets anything that needs a frame (an
     instance leaf, `{0.x}` on a property, `{a[1]}` or `%(k)s` through
     `__getitem__`, `%s` of a list holding an instance), the whole op
     goes by path 2 to a prelude driver. That driver is built on a native
     parse primitive (like CPython's `_string.formatter_parser`) plus
     format(), getattr and [] in bytecode.
   - It is NOT a second copy of the mini-language in prelude Python. A
     second copy drifts, and it costs $FD source bytes.
   - Dispatch-table entries are needed for BINARY % with a str on the
     left, and for str.format.
2. **op_binary's instance gate runs after str's `%`, not before.** CPython
   tries str.__mod__ first and never calls the right operand's `__rmod__`.
   Pins (CPython 3.13.15):
   - `'%s' % P()`, where P has `__rmod__` returning 'R' and `__str__`
     returning 'S', gives `S`.
   - `'abc' % G()`, where G has `__getitem__`, gives `'abc'` (mapping
     mode).
   - `'%s' % G()` gives `str(G())`.
   - `'abc' % P()` gives "not all arguments converted during string
     formatting".
3. **The budget is per bank, not a total.**
   - $FC has about 10K left (53.6K used). If T5 is born there, T6's
     import machinery, also "born in $FC", has no room unless $FD is
     freed. The budget must say which bank each slice lands in.
   - Prelude slow paths are paid in $FD source bytes, and native code is
     paid in $FC.
   - For shrinking the prelude, prefer tokenised source (a host
     tokeniser, plus a test that it round-trips byte for byte) to
     pre-compiled bytecode. Pre-compiled bytecode needs a build-time
     compiler: either a second compiler in Rust that can drift, or an
     emulator bootstrap. It also binds the ROM to the name-table layout
     that T6 moves. If the plan picks pre-compiled anyway, it must name
     who compiles it.
4. **Floats.** There is no float type, so the loud failure is on ints.
   `format(42, '.2f')` is `42.00` in CPython and `'%f' % 42` is
   `42.000000`.
   - The deviation is "presentation types e E f F g G % and %e %f %g
     raise ValueError on an int", with the message fixed in the deviation
     line.
   - CPython's own errors stay CPython's. For example, `'{:.2}'.format(42)`
     is "Precision not allowed in integer format specifier", not the float
     deviation.

## #3 (reviewer, 2026-10-13) T5 plan (0efea9a): it holds, with one gap in path 2's coverage
The shape holds:
- one core;
- CONVERT u8 and FORMAT u8, both 2 bytes, keep #16.6's rule of one length per kind;
- str % runs before the instance gate;
- the native pass only reads before it redirects;
- pre-compiled bytecode is ruled out for the right reason;
- tabs first.

The gap: the plan sends only `%` and `str.format` by path 2
(PL_PMOD, PL_PFORMAT). But FORMAT, CONVERT and `format()` also reach
`ts_print_repr` natively, whenever the value is a container that holds
an instance. Path 1 covers only an instance at the top.
- The lint's roots are vm_ops, bi_table and mt_tab, and it follows
  jsl/LONG/THUNK (src/rom.rs:345). So the FORMAT and CONVERT handlers
  become roots, and their path to dn_prinst fails the build at U4
  unless the table has an entry.
- The fix, built on T4's PRINT_EXPR/`<echo>` pattern:
  - FORMAT 0 and CONVERT on a native value whose str() or repr() meets
    an instance go through gen_opcall to `<strc>` (repr for CONVERT 2
    and 3). The op then runs again on the str (FRK_REDO2, OPL 2).
  - `format()` and `ascii()` get RS_CALL entries.
  - Table lines: ("repr", PL_.., op_format/op_convert/bi_format/bi_ascii).
- `!a` and `ascii()` on an instance need a kind that does work after the
  frame: `__repr__`'s str, then escaped. Call it FRK_CVA, plus a call
  kind for `ascii()`. Neither FRK_CVR nor FRK_STR escapes.
- U1-U4 meet the repr exit before U5 builds path 2, so the lint makes
  each of them carry a table line. Plan it as a temporary NOPL line with
  a temporary deviation line that U5 removes. Don't let it be found at
  U1's lint run.

Pins (CPython 3.13.15, P with `__repr__` returning 'P\xe9'):
- `f'{[P()]}'` gives `[P\xe9]`.
- `f'{P()!a}'`, `ascii(P())` and `'%a' % (P(),)` all give `P\\xe9`
  (escaped).
- `format([P()])` gives `str([P()])`.
- `f'{[P()]:>12}'` raises "unsupported format string passed to
  list.__format__". That one is native: no frame.

## #4 (lead) TabError: a deviation line now, the fix in T6a
The reviewer found that the lexer has no TabError. Mixed tabs and spaces
are accepted, and one case is silently wrong, where CPython 3.13 raises
`TabError: inconsistent use of tabs and spaces in indentation`. That
doesn't touch the all-tab prelude. It matters when people's own .py files
come off disks in T6.
In T5 U6: a deviation line plus a pin that shows the current behaviour.
The real fix goes in T6a's plan, with the importer that first reads user
files. T5-0's re-indent stands as planned.

## #5 (verifier, 2026-10-14) T5 plan (0efea9a): its citations checked against the running system
Every CPython claim in the plan holds on 3.13.15 (37 checked, scratchpad
t5claims.py). That covers all the quoted error messages; `'%s' % P()` is
`S`; `'abc' % G()` is `'abc'`; `format('ab','05')` is `'ab000'`;
`format(5,'010,')` is `'00,000,005'`; `format(True,'>5')` is `'    1'`; and
`'{:.2f}'.format(5)` is `'5.00'`.
The base is RED as the plan says (2ee2f8d's ROM): `'%5d' % 42` is a
TypeError; format is a NameError; str.format is an AttributeError; f'' is
a SyntaxError. Tabs indent correctly. `r''` and `'''` are SyntaxErrors
today.
The base ROM and boot match: $FC 53,647, $FD 40,955, $FE 52,710, boot 56.
Corrections (binding on the plan text before the unit that uses them):
1. **`RS_BIN` doesn't exist.** A binary op's restart record is
   `OP_BINARY+1` alone (vm.s:723). The table has one entry for it,
   `.word OP_BINARY+1, PL_BINOP` (dunders.s:1263), and the operator kind
   is picked later (dunders.s:1083-1154, `<binop>(a, b, k)`). So
   "RS_BIN+B_MOD → PL_PMOD" needs a mechanism. Either: (a) a distinct
   record value for str % (a new RS_* the lint knows); or (b) the
   existing sub-dispatch picking PL_PMOD when k is B_MOD and the left
   operand is a str. Say which in the plan, and make the lint see it.
2. **cp_compile_l has six call sites, not three:** repl.s:180, 211 and
   412; gens.s:954; pythia.s:183 and 347. A token decoder in T5-0 must
   cover each of them, or say why one never sees prelude/driver source.
3. Minor: the prelude's .byte source counts as 22,646 bytes with 8,820
   leading spaces (the plan says 22,746 and 8,844). The driver's is 5,733
   and 2,224. T5-0 re-measures anyway.
4. Minor: dn_ret is classes.s:2295 (T4's plan text said dunders.s).
Adjacent, not T5's: a block that mixes tabs and spaces runs on the IIgs.
CPython raises TabError there (scratchpad unseen/t5lex/mixed.py). It's
undocumented. The_prelude_is_indented_by_tabs keeps the prelude out of
it; a user program isn't.
My unseen T5 corpus (CPython .expected beside each, ASCII only) is in
scratchpad/unseen/t5/: pct_basic, pct_errors, fmt_basic, fmt_errors,
spec_int (40 specs x 4 values), spec_str, fstr, format_dunder, and eight
float-refusal files. I run it at every unit.

## #6 (reviewer, 2026-10-14) T5-0 (70ce68a): it holds; one precondition the budget carries into T6
- **What holds:**
  - The re-indent is safe. The lexer counts columns, every source
    line was a multiple of 4, and tracebacks hide prelude frames.
  - Leaving the decoder unbuilt is right while every bank has margin.
  - #3 is folded in as asked.
- **The precondition.** The budget's "new cold code in `$FD` from T6
  on" rests on the lint `the_compile_never_polls` (src/rom.rs). That
  lint roots *every* `$FD` routine, and it fails if any of them reaches
  vm_poll. Importer, `open()` or `iigs` code placed in `$FD` will fail
  it, or it will be weakened under deadline.
  - It isn't T5's to fix: T5's `$FD` additions are compiler code and
    prelude source.
  - Add one line to the budget's "`$FD` from T6 on" note: T6a's first
    unit re-keys `the_compile_never_polls` from "bank `$FD`" to the
    compiler's own files, listed (lexer.s, compiler.s,
    comprehensions.s, closures.s, seam_fd.s, and cp_fstring's file), in
    the same commit that first puts runtime code in `$FD`. Banks' `$FD`
    row changes in that commit too.
- **A small one.** `$FF`'s two spans total 8,538 bytes, and T6a's reader
  is budgeted at 8.5K. That leaves no margin, and the reader would have
  to be split across the bridge. T7's "in `$FF` if room" therefore
  means `$FD`, which the table already counts. No action in T5.
  T6a's plan says it.

## #7 (reviewer, 2026-10-14) The budget (70ce68a) for T6a/T6b: realistic in total, if three things hold
`$FD` is the bank that takes the slack: 31K free, with about 13K left
after T7, and the decoder's 6.7K in reserve. So an overshoot in one line
is absorbed only if code and messages can actually move to `$FD`. Three
things gate that. All are T6a's and none is T5's; the budget's notes
should carry them so T6a's plan starts from them.
1. **`the_compile_never_polls` gets re-keyed** to the compiler's own
   files before runtime code enters `$FD` (#6).
2. **Messages need a home in `$FD`.** By U6b's convention, error
   messages live in `$FC` (messages_fc.s, 172 of them). T6a's own
   messages also need a home: ImportError, ModuleNotFoundError, "cannot
   import name", FileNotFoundError, and the ProDOS ones. T6a's budget
   line gives `$FC` nothing, and `$FC` will be down to about 2K.
   `ts_raise_m` already takes its bank from `ts_mbank` (repl.s:489), so a
   `ts_raise_fd` and the bank lint's allowance for `e_*`/`ec_*` in `$FD`
   are small. Plan them in T6a's first unit.
3. **`$FF` has no margin.** The reader's 8.5K exactly fills two spans
   split by the bridge (8,538). Budget the reader in `$FD`, with `$FF`
   as overflow for its block-level layer, not the reverse.

The least certain lines:
- **T5's own `$FC` 7.5K.** About 35 new messages, roughly 1.5K by
  messages_fc.s's density, leave about 6K for `%`, the spec parser, the
  layout, `.format`'s fields, `<fsplit>`, FORMAT/CONVERT and six kinds.
  A 50% overshoot is plausible. It's harmless only because T6b can move
  wholly to `$FD`.
- **T6a's `$FE` 0.5K** covers module dicts in LOAD_GLOBAL and moving the
  name table to its own bank. Every `nm_*` absolute access that turns
  long grows by a byte. `$FE` is the only bank with a hard cap and hot
  code. T6a's plan should count those sites before the first unit.

Binding on T5 now: each unit's ROM trailer is compared with its plan
line. If `$FC` passes 10.5K (T5's 7.5K plus 3K), the unit stops and
says so, because T6b's `$FC` share is then gone and its plan must know.

## #8 (reviewer, 2026-10-14) U2 (6fde5e5): it holds; sharing for U3 on, and where T5 lands
U2 holds. % and the spec share one record and one layout (fm_int,
fm_pad, fm_digits' grouping), and fm_value is the single entry that U3
and U4 call. Errors come out in CPython's order. A builtin exception
formats as object's, through its str.

Sharing, measured against what's there. All of it is for U3 to do as it
writes, not a rework:
1. **One decimal reader.** There are two today: fm_num (%'s, over
   fm_s/fm_i) and fm_spec's local @num (over p1/Y). U3 needs a third for
   `{0}` and `[12]`. Make @num a public routine over (p1, Y), and have %'s
   and .format's field numbers call it. Do the same for the character
   reader, fm_getc versus @ch. That's about 100 bytes, and one place to
   get overflow right.
2. **Message templates through fm_raise.** The "X not allowed in/with
   {integer,string} format specifier" family is nine messages, about 590
   of the 1,195 bytes of ec_fmt*. Use one template with two new
   substitution codes, the subject and the kind. That saves about 300
   bytes. U3's 13 messages have the same shape ("expected '}' before end
   of string", "Single '{' ..."/"Single '}' ...",
   "cannot switch from manual ... to automatic ..." and the reverse), so
   write those as templates from the start.
3. **Rejected: running format.s with DBR = $03.** Its 160 `f:fm_*` long
   operands would save about 140 bytes. But it breaks Banks' "DBR = the
   code's own bank" and the veneers' contract, for one file. Not worth
   it.

Where T5 lands:
- U1 ran +6% over its line and U2 +35%. At that rate U3 (1.6K) and
  U5's $FC part (1.2K) land at about 3.4-3.8K, so T5 ends near 8.5-8.8K
  of $FC. That's over the 7.5K line but under #7's 10.5K stop.
- Sharing 1 and 2 recover about 0.4K, which is real but doesn't change
  the picture.
- The consequence goes to T6b, not T5: $FC ends T5 with about 4.8K
  free, so T6b's $FC 4K has under 1K of margin. T6b's plan should start
  in $FD, as #7 said.

## #9 (lead) #8 accepted
- U3 shares the decimal and character readers, and writes its messages as
  templates through fm_raise's substitutions. The existing "not allowed"
  family moves to templates in the same commit.
- DBR = $03 for format.s is rejected (the Banks contract).
- T5 may end near 8.5-8.8K of $FC. That's accepted. The 10.5K stop rule
  stands.
- T6b's plan starts in $FD; the budget note in the plan says so.

## #10 (reviewer, 2026-10-14) U3 (fa5c849): the "format" name mapping is per-site, and two sites are missed
**Root.** str.format sits in the name space as `<format>`, and each place
that turns a name into a method entry, or an entry into a name, maps it
by hand. U3 mapped three: mt_find, ty_attr and mu_name. pr_immediate and
mt_print_bound now go through mu_name. Two places still read
`mt_tab+1` + MT_FIRST themselves:
- **calls.s:855, fn_desc's @mname.** For `'x'.format(*1)` it would print
  `str.<format>() argument after * must be an iterable, not int`.
  CPython prints `str.format() argument after * must be an iterable, not int`.
- **methods.s:1280, mt_call's err_name.** This is the name in an
  unbound call's messages. For `str.format(1)` CPython says
  "descriptor 'format' for 'str' objects doesn't apply to a 'int'
  object". For `str.format()` it says "unbound method str.format()
  needs an argument". Both would say `<format>`.

**Fix.** Put the mapping in one place in each direction:
- `mt_jname` (an entry to its name id) is used by mu_name, fn_desc and
  mt_call.
- mt_find's head (a name id to its column) is shared with ty_attr.
- Add a rom.rs lint that `mt_tab+1` is read only inside mt_jname, so a
  sixth site can't miss it later.

**Second, smaller.** A field's `.attr` is interned (format.s around
1826), which adds a deviation line and makes the 1,024-slot name table
grow with format strings. getattr already avoids that: classes.s
ga_find uses nm_find, which never interns. For a native value, a name
nm_find doesn't know can't be an attribute anyway. So call nm_find; on
a miss raise the AttributeError with the field's text (instances are
U5's, in bytecode). The deviation line then goes.

## #11 (lead) U3b, after U4's commit or before it, whichever is the next boundary
#10 accepted:
- One routine per direction for the `<format>` placeholder (name to entry,
  entry to name), and a lint that only those routines read mt_tab+1.
  That fixes fn_desc (calls.s:855) and mt_call's err_name
  (methods.s:1280).
- A field's .attr is looked up with nm_find, as getattr does. Drop the
  interning and its deviation line.
- Pins: the verifier's three. If the verifier finds the wrong text doesn't
  show, say so in the commit, and it ships as hardening.

## #12 (verifier, 2026-10-14) U3 (fa5c849) verified; #10's three pins measured: two RED, one not
U3 is green in a clean export (ver-x39):
- fmt_native (22 lines: numbered, auto, keyword, chained index, nested
  specs, `{{ }}`, conversions, grouping), fmt_errors and fmt_errors2 (47
  errors, word for word) all match CPython, normal and torture.
- Instances in fields (`{0.x}`) are the loud SystemError until U5, as
  planned.
- Suites: lib, oracle 21, pythia 77.
- ROM: $FC 56,942 to 58,790 (+1,848; the plan said +1.6K). $FE +26.
- Bench: dict.get 174 to 175, the rest unchanged; boot 56.
  try_hard_classes is at 58,480.
#10/#11's pins, run at fa5c849 (scratchpad/unseen/t5n/, CPython .expected
beside each):
- **n6 RED:** `'x'.format(*1)` gives `str.<format>() argument after * must
  be an iterable, not int`; CPython has `str.format()`.
- **n7 NOT RED:** `str.format(1)` and `str.format()` already print
  CPython's messages ("descriptor 'format' for 'str' objects doesn't
  apply to a 'int' object", "unbound method str.format() needs an
  argument"). mt_call's err_name ships as hardening, per #11.
- **n8 RED:** 2,000 distinct `'{0.nNNN}'.format(1)`, each caught: at
  i=671, `MemoryError: too many names`. CPython raises 2,000
  AttributeErrors. The same loop through getattr() gives 2,000
  AttributeErrors on the IIgs. Use n8b.py as the pin: it prints the
  index where it stops.
- n1 and n2 match: getattr/hasattr of 'format', a bound `'a{}'.format`
  and its repr, `str.format`'s repr, `[].format`/`int.format`'s
  AttributeErrors, a class attribute or method named format, a dict key,
  and a global `format` shadowing the builtin, then deleted.

## #13 (reviewer, 2026-10-14) #10 settled by #12's measurements: two fixes before U3 counts as done
- **Not a defect: mt_call's err_name.** #12.7 matches CPython, so I was
  wrong about methods.s:1280. That site needs no change, but the single
  mt_jname plus its lint still stands as the guard.
- **Defect: fn_desc (#12.6).** `'x'.format(*1)` prints `str.<format>()`.
  Fix: fn_desc uses mu_name or mt_jname. Pin it in str_format_errors.py.
- **Defect, merge-blocking: interning a field's .attr (#12.8).** A
  program dies with `MemoryError: too many names` after 671 distinct
  field names, where getattr with the same names is fine. That is
  failure under ordinary use, so it can't be accepted with a deviation
  line. Fix: nm_find, never ts_intern. On a miss, raise AttributeError
  with the field's text. Remove the deviation line, and pin #12.8's
  2,000-name loop.

## #15 (reviewer, 2026-10-14) U4 (ab11789): the table lines are live; f''' is the wrong cut, and T6 needs triple quotes anyway
- **The table holds.** op_convert, op_format and bxv_ascii are roots
  under ("repr", "NOPL format"), next to op_binary, bxv_format and
  sxv_format (src/rom.rs:541). So the graph sees the $FE handlers
  through their jsl into format.s, and #3's gap is covered for
  containers. The verifier's deletion mutation (queued at #3) confirms
  it empirically.
  - What the lint can't see: an instance at the *top* of FORMAT or
    CONVERT leaves fm_value by `jml ts_frame_needed`, which is a cut,
    not an exit. U5's path-1 kinds are therefore held by
    format_dunder.py's pins, not by the lint. U5 should say so in its
    commit, and should turn the NOPL line into PL lines for the
    container case (gen_opcall/REDO2).
- **f''' and rf'': the real gap is upstream of f-strings.**
  - The lexer has no multi-line or raw strings at all. lx_strscan
  ends a literal at a newline. `"""doc"""` works only because it lexes as
  three adjacent literals, `""` `"doc"` `""`, joined.
  - T6's milestone, CPython's unmodified Lib/bisect.py, has
  multi-line `"""` docstrings: 5 of them, the module's first among them.
  T6 can't pass without triple-quoted strings.
  - Neither the T6 plan nor the deviations doc says so; only the f-string
  deviation names "none across lines".
  - Estimate (in $FD):
    - triple-quoted plain strings in lx_strscan, with the close on three
      quotes, newlines allowed and lx_line kept: about 100-150 bytes;
    - the r/R prefix: escapes not processed, and prefix detection
      including rf/fr: about 80-100 bytes;
    - then f''' and rf'' on top: lx_fstring's @c takes a newline when
      triple and a three-quote close; fstrings.s's text runs use the
      same raw flag; a field's expression on a later line advances
      lx_line for the line table. About 100-150 bytes.
  - Total about 300-400 bytes, of which about 250 is plain-string work
    that T6 must do anyway.
  - Recommendation: build triple-quoted and raw strings for *all*
    literals as one unit (U6, or T6a's first), with f''' and rf'' riding
    on it. Pins: bisect's docstring shape, a field spanning lines, and an
    error inside a field on line 2 of an f''' showing CPython's line.
    Don't lift f''' alone.

## #16 (lead) U5b, before U6: triple-quoted and raw strings, for every literal
#15 accepted. The lexer has no multi-line strings and no raw strings.
`"""doc"""` only works by accident, as three adjacent literals, so a
docstring that spans lines fails. T6's milestone (an unmodified bisect.py)
can't pass without them, so they're built in T5, in one unit, for all
literals:
- `'''…'''` and `"""…"""` spanning lines, with escapes inside;
- the `r`/`R` prefix, with the backslash rules as CPython 3.13 has them
  (including that a raw string can't end in an odd backslash);
- `f'''`, `rf''` and `fr''` riding on both. Their deviation line and the
  U4 pin go.
Budget is about 300-400 bytes of $FD. Pins: a multi-line docstring on a
def and on a class, `__doc__` if Threadsnake keeps it (otherwise say so),
`r'\d+\n'`, `len(r'\n')`, a raw string ending in a backslash
(SyntaxError), and a multi-line f'''…''' with fields on several lines.
U5's commit says plainly that path 1 at the top of FORMAT/CONVERT is held
by pins, not by the lint (#15.1).
Order: U3b, U5, U5b, U6, the close.

## #17 (lead) `(5).__class__` in U6
The implementer found that `__class__` on a builtin value is an
AttributeError. `x.__class__` and `self.__class__.__name__` are common in
repr code, which is T5's territory. In U6: `__class__` on every builtin
value gives its type cell, like type(x), with a pin. If it costs more than
about 200 bytes, it becomes a deviation line instead; say which.

## #18 (reviewer, 2026-10-14) U5 (87b694c): it holds, except one ordering defect in <pmod>
1. **<pmod>'s two passes.**
   - Each `__str__`/`__repr__` runs exactly once, in left-to-right
     order: pass 0 only collects (x, c), the comprehension calls them,
     and pass 1 prints strs[k] by position. The count of %s/%r/%a is
     fixed by the format string, and `<pmm>` can't be spelt outside the
     prelude, so pass 1 can't run past the list.
   - **The defect: native errors jump ahead of the dunders.** Pass 0
     runs the whole of fm_mod, so its TypeErrors (%d of a str, not all
     arguments converted, not enough arguments) are raised before any
     `__str__` runs. CPython raises them only when it reaches them.
     CPython 3.13:
     - `'%s %d' % (P(), 'x')`, where P's `__str__` raises
       ValueError('from str'), gives `ValueError from str`. U5 would
       give the TypeError.
     - `'%s' % (P(), 1)` also gives `ValueError from str`.
     - `'%s %d' % (Q(), 'x')`, where Q's `__str__` prints 'Q.str', prints
       `Q.str` and then gives the TypeError. U5 would skip the print.
   - **Fix (prelude only, about 60 bytes of $FD).** Pass 0 appends into
     a list that <pmod> owns, so a raise part-way leaves what came
     before it:
     ```
     def <pmod>(f, v):
         l = []
         try:
             <pmm>(0, f, v, l)
         except Exception:
             pass    # pass 1 raises it again, where CPython does
         return <pmm>(1, f, v, [... for x, c in l])
     ```
     Pass 1 replays the same walk. It consumes exactly len(l) strs and
     then raises the same error at the same point, so CPython's order
     holds for the tuple and one-value forms.
   - **Left as a deviation line.** In mapping mode, a `__str__` that
     mutates the dict being formatted: pass 1 looks every key up again.
     `'%(n)d %(x)s' % d`, with x's `__str__` setting d['n'] = 2, gives
     `1 m` in CPython, and pass 1 would give `2 m`. Pin it as the line's
     example.
2. **The state-block move holds.**
   - lexer.s:278 refuses a level at `cpx #LX_MAX_INDENT*2` before the
     store, so the stack's highest byte is lx_indents + 197. The assert
     reserves (99+1)*2 = 200 bytes, ending at $03A0C8, which is at or
     below ss_st ($03A0D0).
   - lx_indents has no other writer.
   - The moved words aren't initialised by a range clear: cl_epoch is
     set at boot (repl.s:55), cp_doclv at each compile's start, and ss_pc
     is a countdown any value starts. The assert is sufficient.
3. **U6 fits.** Its work is torture, budgets, docs and benchmarks, with
   no $FC code. U5b and the fix above are $FD. T5's $FC is 9,331 against
   the 10.5K stop. $FC itself is at 61,310, which leaves 4,226 for T6b.
   T6b's plan still starts in $FD (#7).

## #19 (lead) #18 accepted: U5c, next, before U5b
<pmod>'s error order (#18.1): pass 0 collects into a list <pmod> owns,
inside try/except Exception, and pass 1 re-raises at CPython's point.
Pins: `'%s %d' % (P(), 'x')` with a raising __str__ gives CPython's
exception, and a printing __str__ prints first. The case where a __str__
mutates the mapping gets a deviation line and a pin. Its own commit, then
U5b, U6, the close.

## #20 (verifier, 2026-10-14) #18's pins, measured at 87b694c: 1-3 RED, 4 the deviation, 5 holds
Run in a clean export (ver-x42), normal and torture alike, from
scratchpad/unseen/t5u5/o1-o6.py (CPython 3.13 .expected beside each):
- o1 `'%s %d' % (P(), 'x')`: gives TypeError (%d format ...); CPython
  gives `ValueError from str`. RED.
- o2 `'%s' % (P(), 1)`: gives TypeError (not all arguments converted);
  CPython gives `ValueError from str`. RED.
- o3 `'%s %d' % (Q(), 'x')`: the TypeError with no `Q.str` printed;
  CPython prints `Q.str` first. RED.
- o4 the mapping mutated by `__str__`: `2 m`; CPython gives `1 m`. Pin it
  as #18's deviation.
- o5 `__repr__` only: `R!` five ways (f'', format, .format, %s, str)
  matches.
- o6 (mine) str.format and f-strings keep CPython's order already:
  `'{} {:d}'.format(Q(), 'x')` prints Q.str then the ValueError, and a
  raising __str__ after a printing one prints once, then raises.
So only `%`'s path pre-checks types before running __str__.

## #21 (lead) U6 adds int.__format__, str.__format__ and object.__format__ as methods
The verifier found that they're missing. A user `__format__` that hands
off (`return int.__format__(self.n, spec)`, `super().__format__(spec)`,
`object.__format__(self, '')`) would fail. In U6: all three are reachable
as unbound and bound methods, the way U17b reached the exception cells'
methods, with pins against CPython. `%(k)s` through an instance mapping
stays the existing deviation.

## #22 (lead) Explain U5's hot-path bench shift in U6's commit
The verifier measured U5 moving the hot path: dict.get 175 to 178, append
187 to 190, split 164 to 165, lower().split() 213 to 215. That's under 2%
and within the rule, but formatting shouldn't touch those paths. In U6:
find the cause (a new gate on method dispatch, name layout as in T4's
class_basic, or the bank-$03 state move) by measuring with it reverted,
and write it in one line. If it's real work on the hot path, take it off
the hot path.

## #21 (reviewer, 2026-10-14) U5b (28df45c): it holds; the REPL's triple-quote continuation is one fix with the bracket one
- **U5b holds.**
  - The prefix and triple state is per token: lx_pfx is written at
    every literal's start, so lx_seek's re-lex can't inherit it.
  - Triples and raw strings are never joined by the lexer, and the
    compiler joins every kind.
  - The +846 is the docstring cleaning and the join, which my estimate
    left out.
  - One thing to check: CPython 3.13's cleandoc also strips the first
    line's leading whitespace (`"""   first` gives 'first...'), which the
    commit doesn't name. The verifier has it with tab and raw pins.
- **The REPL and a triple-quoted string: a deviation line now, and the
  fix belongs with the bracket line.**
  - The REPL decides continuation per line: rp_scan tracks a quote within
    the line, and rp_q is reset at every line (repl.s:142). The
    deviations doc already says it doesn't continue inside unclosed
    brackets (threadsnake-deviations.md:578).
  - An open `"""` has the same cause. There's a worse case inside a
    block: a blank line in a docstring ends the block early. So pasting
    a function with a multi-line docstring at `>>>` fails, and so does a
    Pythia agent typing one in Keyboard mode.
  - **The fix is one piece of work:** rp_scan carries cross-line state,
    a bracket depth and an open triple's quote (escapes and raw
    respected). At @end it continues while either is open, and a blank
    line inside a triple doesn't end the block.
    - Estimate: about 100-150 bytes in $FE (repl.s; $FE has about 8.4K of
      headroom).
    - Doing triples alone would leave the scanner half-stateful, and the
      bracket deviation would stay.
  - For T5: add the triple to the existing REPL bullet (no bytes). The
    bracket-and-triple scan is a small unit, U6 if the lead wants it,
    else the first REPL item after T5.

## #23 (lead) U5d, before U6: the REPL continues inside open brackets and triple quotes
#21's REPL finding is accepted, and it's built now, not left as a
deviation. Maddy types at >>> and Pythia's agent types into it, and pasting
a function that has a docstring or a multi-line call fails today.
- rp_scan keeps the bracket depth and the open-triple state across lines,
  and the prompt continues (`...`) while either is open.
- A blank line inside an open triple or open brackets doesn't end the
  block.
- The existing deviation line for unclosed brackets (deviations.md:578)
  goes.
- Pins: a def with a multi-line docstring that contains a blank line,
  typed at >>>; a call spread over three lines; a dict display spread over
  lines; a triple-quoted string assigned at the top level.
- Budget about 100-150 bytes of $FE; report the measured figure.
- Pythia: its exec/typing path goes through the same REPL. Check the
  agent tests still pass, and add one that types a multi-line def.
Order: U5d, U6, the close.

## #25 (reviewer, 2026-10-14) U5d (a0d3b61): no state crosses statements; one way a `...` can stick inside one
- **Every way out resets it.**
  - rp_dep, rp_tq and rp_skip are zeroed in exactly one place: ts_repl's
    head, beside `stz rp_len` and `stz rp_block` (repl.s:107-112). Every
    exit to the prompt jumps there:
    - errors (unwind.s:539, 552);
    - a KILL (py_atprompt is called there);
    - a pause ending (pause.s:2196, 2231);
    - run() and the program's end (repl.s:192, 223);
    - the card's attention mid-line, which drops the line and goes
      through ts_serve, then ts_repl.
  - rp_qn and rp_tr aren't reset there, but every triple entry writes
    both (@tri), so neither is read stale.
  - Pythia's EXEC never goes through GETLN or rp_scan.
  - So the statement's text and its scan state are always discarded
    together. Nothing more is needed for the paths the lead listed.
- **A `...` can stick inside one statement: an escaped quote in a
  one-line string.** rp_scan's in-string branch (@nt) ends the string at
  any matching quote, so `x = '\'('` ends the string at `\'`. The `(`
  then counts as open, and the REPL waits at `...` for a `)` that
  CPython never wanted. Before U5d, the same mis-scan only misread a
  trailing ':'. Now it holds the prompt.
  - Fix, about 10 bytes: in the in-string branch, a backslash sets
    rp_skip = 1. This applies in raw strings too: `r'\''` is one
    literal, because a backslash keeps the quote from closing even in
    raw.
  - Pin it with the existing REPL test: `x = '\'('`, then `print(x)`, gives
    `'(`, and `print("a\"(")` gives `a"(`.
- **No way out of a `...` but typing the closer.** GETLN drops every
  control key below $A0 except its own (bridge.s getlnh), so Ctrl-C at
  `...` does nothing. In CPython it discards the statement and prints
  KeyboardInterrupt. Before U5d, a blank line ended any block. Now an open
  bracket or triple waits for its closer.
  - Either a deviation line in the REPL section ("Ctrl-C at the prompt
    is ignored; close the bracket or quote"), or about 15 bytes in
    getlnh: $83 returns a cancel flag, and ts_repl prints
    `KeyboardInterrupt` and goes to its head.
  - My recommendation: the deviation line now, the getlnh change with
    the next bridge touch.

## #26 (lead) U6 takes both of #25's REPL items as fixes
1. A backslash inside a one-line string sets rp_skip, so `x = '\'('`
   doesn't leave a `...` waiting (the verifier's pin).
2. Ctrl-C at a `...` prompt throws the pending block away and gives a
   fresh `>>>`, as CPython does, in getlnh (about 15 bytes). Being stuck in
   `...` with no way out but guessing the closer is a trap for someone at
   the keyboard. No deviation line for either.
Pin both. The Ctrl-C pin types the key through the type-ahead queue.

## #27 (reviewer, 2026-10-14) #26's Ctrl-C fix: the shape it should take, before U6 builds it
getlnh has exactly one caller, br_atline (the REPL's prompt). input()
reads through BR_GETLN, which is getln1 with no history, so the fix
can't leak into input(). The existing attention path is the model:
getlnh sets a flag and ends the line, and ts_repl tests it right after
BR_GETLNP (repl.s:115, beside py_attreq).
- **Built like py_attreq.** On $83, getlnh sets a cancel flag and returns
  as if Return were pressed. The cancelled line isn't stored in the
  history ring. ts_repl sees the flag, prints `KeyboardInterrupt` on a
  line of its own as CPython 3.13's REPL does, and jumps to its head,
  which resets the text and #25's scan state together. Any card
  attention takes priority, because it already drops the line.
- **No latch left behind.** The Ctrl-C GETLN takes must not also be seen
  by vm_poll later. Pin: `(`, Return, Ctrl-C, then `print(1)` prints `1`
  with no KeyboardInterrupt.
- **Inside a Pythia session** (Keyboard mode, the type-ahead queue): a
  Ctrl-C at the prompt cancels the line and the session goes on. The
  hard stop is for running code (deviations.md, the Ctrl-C bullet). Say
  so in that bullet, and pin it beside
  `a_multi_line_def_typed_ahead_runs`: `(`, Return, Ctrl-C, `print(1)`,
  with the session still answering.
- **Pins for the plain REPL:** Ctrl-C at `>>>` with a half-typed line,
  at `...` inside a triple, and at `...` inside a block. Each prints
  KeyboardInterrupt and gives a fresh `>>>`, and nothing of the
  discarded statement runs.

## #28 (verifier, 2026-10-14) U5b (28df45c) and U5c (4fb8df8) verified; one raw f-string bug
Both are green in clean exports: lib 457, oracle 21 (normal and torture),
pythia 77, and the rest. U5c's #18 pins o1-o3 and counts.py match normal
and torture; o4 is the pinned deviation.
U5b, unseen (scratchpad/unseen/t5b/, CPython .expected beside each):
- These match normal and torture: triple.py (docstrings, escapes, line
  joins, `\` continuation inside a triple, empty triples, mixed adjacent
  kinds), 18 one-line raw cases (iso/r01-r21), fraw.py's multi-line
  f'''/rf''', and the reviewer's joins (#4: `'a' '''b<NL>c'''`,
  `'a' """x"y"""`, `'a' r'\d' f'{1}'`, two adjacent docstring triples).
- Line numbers after multi-line triples (the reviewer's #5): a scratch
  Pythia test pausing on each raise gives lines 8, 4 and 7, as CPython
  does, at module level, in a function, and after f"""/r""" triples.
- **RED, cleandoc:** the first line keeps its leading whitespace:
  `'   first\n\n    indented\nlast\n'` where CPython has
  `'first\n...'`. U6 claims this fix; I'll check it there.
- **RED, silent:** a raw f-string with `\\` just before its closing quote
  doesn't end there: `rf'{1}\\'`, `Rf'\\'` and `fr'a\\'` (iso/r15, r18,
  r20). The f-string scanner takes the second backslash as escaping the
  quote. In a line with more after it, it swallows on: `Rf'{x}\\', fR'..'`
  printed `42\\', fR ...`. Plain raw strings (`r'a\\'`, `r'\\'`) are
  right, so only the f-string scanner's raw mode has it. Pins: r15, r18 and
  r20, normal and torture.
- SyntaxError messages differ in text (`perhaps you escaped the end
  quote?`, `unterminated triple-quoted ...`), which the oracle compares by
  type only.

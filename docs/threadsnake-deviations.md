# Threadsnake: where it knowingly differs from CPython

Threadsnake (`rom/threadsnake/`, design: `docs/design/palimpsest-python.md`)
is checked against CPython 3.13 by `tests/threadsnake_oracle.rs`: every
`tests/threadsnake/*.py` must print what CPython prints. The differences
below are deliberate. Each is pinned by a test whose `# iigs:` lines give
the IIgs output; the oracle checks that it still differs from CPython and
that this file names it.

## Integers are 31 bits

Ints are tagged 32-bit cells holding -2^30 .. 2^30-1. A result outside
that raises `OverflowError: integer out of range (31 bits)`, and so does a
literal past 1073741823 (or -1073741824 after a minus). CPython's ints are
unbounded. Big integers are Tier 2. Shifts and powers past 31 bits
(`1 << 31`, `2 ** 31`) are the same OverflowError.

There are no floats yet (Tier 2): `2 ** -1`, a float in CPython, stops
with `ValueError: a negative exponent needs floats, which Threadsnake
does not have yet`.

An int is a value in its cell, not an object, so `id(n)` of an int is n
itself (CPython gives an address). It can equal the id of some other
object; ids of everything else are their addresses, unique while they
live.

For the same reason `is` on ints compares their values: `x = 1000; y =
x + 1 - 1; x is y` is True, where CPython's are two objects.

Pinned by `tests/threadsnake/overflow.py`, `tests/threadsnake/id_ints.py`,
`tests/threadsnake/is_ints.py`, `tests/threadsnake/shift_overflow.py`,
`tests/threadsnake/pow_overflow.py` and `tests/threadsnake/neg_power.py`.

## Memory is the IIgs's

The heap is the RAM above bank $04 (about 830 KB on a 1 MB machine).
Holding more than that raises `MemoryError`; CPython, with gigabytes, gets
further (in `memory.py`, to its recursion limit). A str is at most about
64 KB (one bank), so `"ab" * 40000` raises `MemoryError` too.

Each object is under 64 KB (one bank), so:
- a list holds at most 16,382 items;
- a dict or set holds at most 5,460 entries;
- `repr()` or `str()` builds one str, at most 64 KB: past that
  `MemoryError` (`repr([x, x, x])` with x a 30,000-character str;
  `str([123456789] * 16000)`). `print` writes out what fills its capture,
  so a print that long shows whole (T4 U9).
- a formatted str too (`'%99999d' % 1`, `format(1, '99999')`, an
  f-string's or `.format`'s field that wide).
One more item or character than that is `MemoryError`; CPython goes on.

The collector marks and sweeps but never moves an object, so free space
can end up in pieces. A list, dict or str needs one free piece its size,
and growing one past tens of KB after a lot of churn (many small objects
made and dropped) can raise `MemoryError` with hundreds of KB free in
smaller pieces. How soon depends on the heap's history. Build big
objects first, or keep containers small: `json` and `http` join each
container's items on their own rather than in one long list. Pinned by
`tests/threadsnake/heap_fragment_dev.py` (a list grown to ~6,000 items
after churn).

Pinned by `tests/threadsnake/memory.py`, `tests/threadsnake/strmax.py`,
`tests/threadsnake/list_16383.py`, `tests/threadsnake/dict_5461.py`,
`tests/threadsnake/repr_over_64k.py`, `tests/threadsnake/str_over_64k.py` and
`tests/threadsnake/try_memory.py` (a `MemoryError` caught) and
`tests/threadsnake/fmt_huge_dev.py`.

## Strings are bytes

A str holds bytes, and the IIgs's character set is ASCII. Source text
outside ASCII (which the IIgs keyboard cannot type) is taken byte by byte,
so `len("é")` is 2. A repr shows such bytes as `\xNN`. `chr(i)` makes
the one byte i, so it takes 0..255 and raises `ValueError: chr() arg not
in range(256)` above that, where CPython goes to 0x10FFFF.

`'%c' % i` takes the same range: past 255 (and to 0x10FFFF, where
CPython's `%c` goes) it is `OverflowError: %c arg not in range(256)`.

Pinned by `tests/threadsnake/unicode.py`, `tests/threadsnake/chr_bytes.py`
and `tests/threadsnake/percent_c_dev.py`.

## bytearray

`bytearray` (graphics U2) is CPython's, with these differences:

- A str is bytes here, so it is one wherever CPython wants bytes:
  `bytearray('hi')` takes its bytes with no encoding (CPython:
  `TypeError: string argument without an encoding`; an encoding, as in
  `bytearray('hi', 'ascii')`, is taken and not read), and a str is a run
  of bytes to `in`, to `+` and to slice assignment (CPython: TypeError).
- A slice never changes a bytearray's size (Maddy, 2026-10-18: a
  framebuffer never moves): assigning a different number of bytes to a
  slice is `ValueError: attempt to assign bytes of size 3 to slice of size
  2`, and deleting a non-empty slice is `ValueError` too (CPython resizes
  for both). `append`, `extend`, `pop`, `del b[i]`, `+=` and `*=` do
  change it, as CPython's.
- Methods: `append`, `extend`, `pop`, `clear` and `copy` only (no
  `insert`, `remove`, `find`, `hex`, `decode` ...: AttributeError).
- At most 65,516 bytes (one heap bank, as a str): past that,
  `MemoryError`.

Pinned by `tests/threadsnake/bytearray_str_dev.py`.

## iigs.ticks() counts the frames the VM sees

`iigs.ticks()` (no CPython counterpart) is the frame routine's count: a
frame is counted when the Mega II has latched a vertical blank since the
clock's last sample ($C046 bit 3; before accelerators U9, the beam
crossing line 192, read from $C02E, which stops a ZipGS accelerating),
and the VM samples it at every poll and in its long loops (graphics C5).
A builtin that runs longer than a frame without a sample
(`sorted(range(2000))`, ~138 frames) loses all but one of the frames it
spans, so over such work ticks() runs slow. A loop paced by `iigs.vbl()`
is counted exactly. A VBL-interrupt counter would close the gap; it is
not built.

A disk read (an `import` from disk, `open()`) samples it at its yields
and at every address field it searches for, so those frames count; its
frame work (mouse, events, voices) waits until the read is over
(accelerators U10, U11). Its seek and spin-up waits are cycle-counted
loops with no sample, and their frames are lost: across `import deck`
from the 140K disk, ticks() counts about 39% of the frames (746 of
1,913; before U9, 10%). Counting inside those waits would lengthen them
(+1.3% on that import), so it isn't done.

## iigs.events() owns the keyboard while it captures

`iigs.events(True)` (no CPython counterpart) takes every key once a
frame: the keyboard's ($C000, its strobe cleared) and the keys typed
ahead in KEYIN's queue (an agent's, with modifiers 0). Ctrl-C is never
taken. So while capturing, a program peeking $C000 sees no key, and
`iigs.show3200(..., frames=0)`, which waits "until a key", waits on:
events() has the key. Stop the capture around it (`iigs.events(False)`)
or give it frames. `>>>` ends the capture.

## input() reads a line of at most 253 characters

`input()` takes the line through the same editor as `>>>`, so a line past
253 characters raises `ValueError: input line too long (more than 253
characters)` once its Return has been read; CPython's has no limit. There
is no Ctrl-D, so `EOFError` comes only inside a Pythia agent's EXEC or EVAL,
which has no keyboard. Pinned by `tests/threadsnake_input.rs`: the oracle
has no stdin to compare with.

## Sets of strs, tuples and frozensets iterate in another order

Ints hash as CPython's (`hash(n) == n`, `hash(-1) == -2`), so a set of ints
iterates in CPython's order. Strs, tuples and frozensets hash by
CPython's rules (equal values hash equal) but not to its numbers, so
`hash((1, 2))` is another number and a set of them iterates in another
order (CPython's str order changes from run to run anyway). The corpus
prints such sets through `sorted()`. That includes the empty str:
CPython's `hash('')` is 0 in every process, and Threadsnake's isn't.

Pinned by `tests/threadsnake/set_order_tuples.py`,
`tests/threadsnake/hash_numbers.py` and
`tests/threadsnake/hash_empty_dev.py`.

## Containers nest a few hundred deep

`repr`, `==` and `hash` of containers recurse on the 65816's stack:
repr takes about 536 levels of nesting, `==` and `hash` about 383, then
`RecursionError` (CPython's message). CPython 3.13 handles 5,000 and
more. A self-containing list still prints `[...]`.

Pinned by `tests/threadsnake/nest_deep_repr.py` and
`tests/threadsnake/nest_deep_eq.py`.

## Sorting 64 or more items compares in another order

Below 64 items `list.sort()` and `sorted()` do what CPython 3.13 does
(`count_run`, then binary insertion), compare for compare. From 64 on
they merge runs of 1, 2, 4, ... where CPython's timsort finds natural
runs and gallops, so the result is the same but the comparisons are not:
an unorderable pair can be met in the other order (`'int' and 'str'`
for CPython's `'str' and 'int'`), and a class's `__lt__` is called in
another sequence and another number of times (the result is the same,
and as stable).

Pinned by `tests/threadsnake/sort_order_64.py` and
`tests/threadsnake/sort_calls_64_dev.py`.

## Objects print without their address

`print(f)` and `str(f)` give `<function f>` (a nested function or a
lambda: its `__qualname__`, `<function outer.<locals>.inner>`); CPython
adds ` at 0x...`, an address that differs from run to run anyway. The same
holds for every object CPython prints with an address: iterators
(`<list_iterator object>`), generators (`<generator object
outer.<locals>.g>`), bound methods of the builtin types (`<built-in
method append of list object>`), and the rest.

A code object (`compile()`'s) prints as `<code object>`, without the
name, address, file and line CPython gives it.

Pinned by `tests/threadsnake/funcrepr.py`,
`tests/threadsnake/qualname_repr.py`, `tests/threadsnake/methodrepr.py`,
`tests/threadsnake/coderepr.py`, `tests/threadsnake/gen_repr.py` and
`tests/threadsnake/genexp_repr.py`.

## exec() and eval() run in a module's globals

Since T6a, `exec()` and `eval()` run in the module whose dict is their
globals (by position or by keyword), or else in the caller's module, as
CPython does. What differs:
- A locals other than `None` or the globals dict itself stops with
  `TypeError: exec() and eval() take no locals but their globals in
  Threadsnake`, and so does `locals=` by keyword (as an unexpected
  keyword argument), where CPython runs the code with that mapping as
  its locals.
- A code object runs in the module it was compiled in (its globals are
  bound when it is compiled), so `exec(code, d)` with another `d` stops
  with `TypeError: a code object runs in the module it was compiled in,
  in Threadsnake`.
- `exec(s, d)` adds no `__builtins__` key to `d`.

Pinned by `tests/threadsnake/exec_dict_dev.py`.

Inside a function they use the function's module's globals, where
CPython uses the function's locals: `exec("q = 5")` in a function makes `q` a
global (CPython's `return q` after it is a NameError), and `eval("a + 1")`
there doesn't see the parameter `a` (a NameError where CPython gives the
sum). Seeing a function's locals waits for a later slice. Pinned by
`tests/threadsnake/exec_locals_1.py` and
`tests/threadsnake/exec_locals_2.py`.

## A generator's throw() takes one argument

`throw(e)` with an exception class or instance is CPython's; the two-
and three-argument forms (deprecated since 3.12) are a TypeError. Not
pinned by the oracle.

## breakpoint() pauses only for Pythia

`breakpoint()` pauses only for the Pythia agent (P6), in code its EXEC
or EVAL runs. Anywhere else it does nothing, as CPython's does with
`PYTHONBREAKPOINT=0`; CPython's default starts pdb. Pinned by
`breakpoint_without_pythia_does_nothing` (tests/threadsnake_pythia.rs).

## Consumers take all of a generator's items first

A native routine can't run a generator's frame, so a builtin or method
given one hands the work to a prelude function. `list()`, `tuple()`,
`set()`, `frozenset()`, `dict()`, `sorted()`, `sum()`, `min()`, `max()`,
`str.join()`, `list.extend()`, `dict.update()`, `dict.fromkeys()`, the
set methods and `*g` take all of its items first, then do their work on
them. CPython goes item by item, so an error part-way (an item `sum()`
can't add) comes before the rest are made: what the generator prints
on the way differs. The results are CPython's. `any()`, `all()`,
`in`, unpacking, `zip()` and `enumerate()` take items one at a time, as
CPython's do (stopping where CPython stops).

`zip()` and `enumerate()` over a generator are generators themselves
(`<class 'generator'>`), where CPython's are zip and enumerate objects;
so are `map()`, `filter()` and `iter(f, sentinel)` always (CPython's:
map, filter and callable_iterator objects). They are as lazy as
CPython's, and check their arguments when made, as CPython's do. Being
generators, they have `send()`, `throw()` and `close()`; CPython's
iterator objects have none of them (mailbox #48).
Being Python, they cost about ten times a plain loop: `map()` over
10,000 items takes 2,824 frames where a `for` loop doing the same work
takes 275 (mailbox #84).

Pinned by `tests/threadsnake/gen_drains.py`,
`tests/threadsnake/gen_zip_type.py`, `tests/threadsnake/map_type.py` and
`tests/threadsnake/map_throw.py`.

## No * or ** inside displays yet

`[*a, 2]`, `(*a, 2)`, `a = *b, 2`, `{*a}` and `{**d, k: v}` are a
`SyntaxError: invalid syntax`, where CPython unpacks them into the new
list, tuple, set or dict. Calls take `*a` and `**d`, and assignment
targets take `*rest`.

Pinned by `tests/threadsnake/star_display.py`.

## The @ operator comes in Tier 4

`@` is a decorator only. As an operator (matrix multiplication), it waits
for Tier 4's `__matmul__`, since no built-in type has it. Until then
`1 @ 2` is a `SyntaxError: invalid syntax` when compiled, where CPython
raises `TypeError: unsupported operand type(s) for @: 'int' and 'int'`
when it runs.

Pinned by `tests/threadsnake/matmul.py`.

## Formatting has no float types

There are no floats in Tier 1, so the float presentation types raise
`ValueError: Threadsnake has no floats: format code 'f'` (with the type
given) on an int, where CPython converts the int to a float: `e E f F g
G %` in a format spec (`format(5, '.2f')`, `'{:.2f}'.format(5)`, and
f-strings), and `%e %E %f %F %g %G` in `%`. CPython's own errors stay
CPython's: `format(5, '.2')` is still "Precision not allowed in integer
format specifier", and a str's `f` is still "Unknown format code".

Pinned by `tests/threadsnake/fmt_float_dev.py`.

## A builtin type's `__format__` is `format()`

`int.__format__`, `str.__format__` and every builtin type's (and a
builtin value's bound `__format__`) is the builtin `format()` itself,
which does the same work: `int.__format__(5, 'x')` is `'5'`. Its repr
is `<built-in function format>` where CPython's is `<method
'__format__' of 'int' objects>`, and a spec that isn't a str says
"format() argument 2 must be str" where CPython says "__format__()
argument must be str". Pinned by `tests/threadsnake/format_method_dev.py`.

## Error messages: the same line, minus CPython's extras

The last line of an error is CPython's, word for word, for every runtime
error the corpus exercises (`tests/threadsnake/errors_*.py`), except:

- CPython 3.13 ends a NameError with `. Did you mean: 'print'?` when a
  similar name exists. Threadsnake stops after `is not defined`. Pinned by
  `tests/threadsnake/errors_suggest.py`.
- Likewise CPython 3.13 ends "got an unexpected keyword argument 'colour'"
  with `. Did you mean 'color'?`; Threadsnake stops after the name.
  Pinned by `tests/threadsnake/errors_kw_suggest.py`.
- There are no tracebacks: the error line is all that is printed. That
  holds for chained errors too (one raised while another was handled, or
  `raise ... from`): CPython prints each with "During handling of the
  above exception, another exception occurred:" or "The above exception
  was the direct cause of the following exception:" between them;
  Threadsnake prints the last line alone. `__context__` and `__cause__`
  are set as CPython's. Pinned by `tests/threadsnake_oracle.rs`
  `a_chained_error_prints_one_line` (the oracle compares only the last
  line).

## A paused comprehension's variable is hidden from Pythia

A list, set or dict comprehension runs inline in its function (PEP 709),
its variable a hidden local. When Pythia pauses inside one (P6), FRAMES
doesn't list that variable and an EVAL or EXEC in the frame doesn't see
it (CPython 3.13's `frame.f_locals` shows it). The function's own locals
are seen as usual. Pinned by `tests/threadsnake_pythia.rs`
`a_comprehensions_variable_is_hidden_in_a_paused_frame`.

## Line numbers are per statement

A frame's line (what Pythia's FRAMES and PAUSED show, and an exception's
traceback records) is the line its statement starts on. Inside a
statement spanning lines, CPython reports the line of the part running:
a call on line 4 of a list display begun on line 2 is line 4 there, line
2 here. Pinned by `tests/threadsnake_oracle.rs`
`a_frame_line_is_its_statements_first`.

## An exception's __traceback__ is None; a SyntaxError's str() is its message

An exception's traceback is kept (the frames it went through, for
Pythia's pauses), but there is no traceback type for programs yet:
`e.__traceback__` reads None, and a `with`'s `__exit__` is given None
as its third argument (U16). A SyntaxError's `str()` (and its `args`)
is the message alone; CPython adds the file and line,
`'(' was never closed (<string>, line 1)`. Pinned by
`tests/threadsnake/exc_internals.py`.

## A with's items in brackets are a SyntaxError

`with (A() as a, B() as b):`, the bracketed form of several items (3.10
on), is `SyntaxError: invalid syntax`. The items without the brackets
work, and so does a bracketed expression (`with (A()) as a:`). Pinned by
`tests/threadsnake/with_paren_dev.py`.

## SyntaxError: raised where CPython raises it, message may differ

Threadsnake compiles the whole program before running any of it, as
CPython does, so a syntax error prints nothing else. Its message matches
CPython's for the common cases (`expected ':'`, `'(' was never closed`,
`unmatched ')'`, `unterminated string literal (detected at line N)`,
leading zeros, `'return' outside function`, ...) but not all of them:
assignment to a non-name, for one, is `cannot assign to expression`
where CPython names what it is and suggests `==`. So the oracle compares
a final SyntaxError line by its type only (`tests/threadsnake_oracle.rs`,
`same_output`); IndentationError and every other line are compared
exactly. Example: `tests/threadsnake/errors_assign.py`.

## Expressions nest as deep as the native stack allows

The compiler recurses on the 65816's stack ($0900-$1FFF). A chain of
unary operators compiles up to about 880 deep (887 minus signs in front
of a call is the last that works; `tests/threadsnake/gc_deep_compile.py`);
deeper stops with `RecursionError: maximum recursion depth exceeded
during compilation`. CPython's parser goes further. Brackets stop at 200
open at once, as CPython's do (`SyntaxError: too many nested
parentheses`).

At most 32 targets chain in one assignment (`a = b = ... = 1`); a 33rd
is `SyntaxError: too many chained assignment targets (more than 32)`.

Pinned by `tests/threadsnake/deep_unary.py` and `tests/threadsnake/targets_33.py`.

## A function's code is limited

One function may refer to names about 1000 times (the compiler's table of
name references holds 1024 until the function ends) and the bytecode of
all units being compiled must fit 48 KB, and their constants 4,096
(ints and None, True, False are shared; each str literal is one); past
that, `MemoryError: the program is too big to compile`. A module's top
level has no name-reference limit. A display (list, tuple, set or dict)
may be as long as those allow: big ones build in chunks of 16 items, as
CPython's do, and a big set of simple constants folds into one constant
as CPython's does (its order then is CPython's). An expression may hold at most 252 values on a frame's stack at once
(its depth is one byte). Calls never come near it (past 30 arguments a
call collects them in a list, as CPython's CALL_FUNCTION_EX), but a
chain of 300 `**`, which groups right to left, does: `SyntaxError: an
expression needs more than 252 stack cells (Threadsnake's limit)`,
before any of the program runs.

A function has at most 255 locals (its parameters included), uses at
most 127 free variables, and has at most 127 variables its inner
functions use; functions nest at most 52 deep (the compiler keeps each
enclosing unit). One more is a SyntaxError that names the limit, before
any of the program runs: `SyntaxError: a function has more than 255
local variables (Threadsnake's limit)`, `... uses more than 127 free
variables ...`, `... has more than 127 variables its inner functions
use ...`, `SyntaxError: functions nest more than 52 deep (Threadsnake's
limit)`.

Pinned by `tests/threadsnake/toobig.py`, `tests/threadsnake/consts_4097.py`,
`tests/threadsnake/stack_cells_pow.py`, `tests/threadsnake/locals_256.py`,
`tests/threadsnake/free_128.py`, `tests/threadsnake/cells_128.py` and
`tests/threadsnake/nest_53.py`.

## 384 KB or more

Threadsnake keeps its tables in banks $02-$04 and its heap from bank $05,
so it needs 384 KB. A smaller machine (a stock 256 KB ROM 01, `--ram 256`)
prints `THREADSNAKE NEEDS 384K` and stays at Palimpsest's `*` monitor,
which works as before. Pinned by `src/rom.rs`
`a_machine_too_small_for_threadsnake_boots_to_the_monitor` and
`y_on_a_256k_machine_refuses_and_stays_at_the_monitor`.

## At most 16,384 names, or 64 KB of their text

Every distinct identifier a session has seen (variables, functions,
parameters, attribute names, in programs and at the REPL) takes a slot
in the name table. Names are never forgotten until the machine restarts.
About 360 are taken at boot: the keywords, the builtins, the names of
the methods, attributes and keyword arguments the builtin types know,
the prelude's, and the exception classes and their attributes.

The table holds 16,384 names, or 64 KB of their text (each name's
characters and a length byte), whichever fills first; at the usual
length the text fills first, at about 7,000. The next new name stops
with `MemoryError: too many names`. CPython has no such limit. (Until T6a
the table held 1,024.)

Pinned by `tests/threadsnake/names_full_dev.py`.

## A name is at most 255 characters

A name's length is a byte in the name table (T6a), so making a name of
more than 255 characters stops with `MemoryError: name too long (more
than 255 characters)`. That covers an identifier in source, `setattr`,
and a `**kwargs` key. CPython has no such limit. A str of any length is
still a key of a dict, `globals()`'s included, and `getattr` and
`hasattr` look a longer one up without making it a name. Pinned by
`tests/threadsnake/names_256_dev.py` (and `names_255.py`, the most that
fits).

## open() reads and writes text, and its file object is a small one

`open(path, mode='r')` (T6a) reads a file from the disk in slot 6 (ProDOS,
through the folder's name map: docs/threadsnake-disks.md), whole, as
text. Its bytes are a str's characters (Threadsnake's strs are bytes),
and CR LF and a lone CR become LF, as CPython's universal newlines do.
`open(path, 'w')` and `open(path, 'a')` (T7b U8; `'wt'`, `'at'` too) write
text. `'w'` replaces the file (or makes it), `'a'` appends to it (or makes
it), and each `'\n'` goes on the disk as CR, ProDOS's text. A new file is
type TXT. What differs from CPython:
- Other modes (`'x'`, `'+'`, `'b'`) stop with `ValueError: Threadsnake's
  open() reads, writes and appends text: mode 'w+'`, before the path is
  looked at. Pinned by `tests/threadsnake/open_mode_dev.py`.
- **One file is open for writing at a time** (mailbox #18, #44). A
  second `open(..., 'w')` or `'a'` while the first file object is still
  reachable is `OSError: only one file may be open for writing`, and the
  first is unaffected. That includes `f = open(b, 'w')` while `f` still
  holds the first: the name is rebound only after the open. A first one
  that nothing reaches any more is closed (saved) first, as CPython's
  refcount closes it: `open(a, 'w').write(s)` twice works. It is found
  by a collection at the second open, at a read's open, and at the end
  of each `>>>` line. Reading stays unlimited. Pinned by
  `tests/threadsnake/libs/open_two_writers_dev` and
  `tests/threadsnake/libs/open_dropped`.
- A file written is on the disk when it is closed or flushed, when the
  program run() ran ends (its normal end, an uncaught exception, an
  uncaught Ctrl-C), as CPython's exit closes files. A file opened at
  `>>>` stays open across statements until it is closed. A reset, and
  Pythia's KILL (as `os._exit`), abandon an open file. KILL finishes the
  block in flight (both sectors on a 5.25") and writes nothing after it;
  a reset writes nothing after it either. So the file on the disk is as it was before it was opened for
  writing (a copy is written, then swapped in), and the blocks it had
  taken are lost until the disk is checked. That holds between block
  writes. A reset while the drive is writing can destroy the block being written, including a directory block, which can make every file in that directory unreachable. This is true of ProDOS on real hardware too. Don't reset while a disk is being written. Pinned by
  `tests/threadsnake/libs/open_unclosed` and src/rom.rs's U8 pins.
- **A new file appears at its first flush or close, whole** (mailbox #55),
  not at its `open(..., 'w')`: a power cut before then leaves no file,
  never an empty or partial one. Reading its name before then is
  `FileNotFoundError`, where CPython shows an empty file. Pinned by
  `tests/threadsnake/libs/open_created_unread_dev`.
- `read` on a file open for writing is `OSError: not readable`, and
  `write` on one open for reading `OSError: not writable`, where CPython
  raises `io.UnsupportedOperation` (an `OSError` too).
- A directory is `OSError: [Errno 21] Is a directory: 'd'`, where CPython
  raises its subclass `IsADirectoryError`; a file without ProDOS's write
  access bit is `OSError: [Errno 13] Permission denied`, where CPython
  raises `PermissionError`. Pinned by `tests/threadsnake/libs/open_dir_dev`.
- A write-protected disk is `OSError: [Errno 30] Read-only file system`;
  a full disk (or a folder or name map that can hold no more) `OSError:
  [Errno 28] No space left on device`. An append to a file on a disk
  with fewer than three blocks free can be refused so even when the
  bytes would fit, because what the disk's entry reaches is copied
  before it changes (mailbox #21).
- A write path's `/NAME` that names both a volume and a folder in the
  root, or a volume no drive holds now, is `OSError: a write's '/NAME'
  names a volume and a folder, or a volume no drive holds now`. Reads
  take the volume, or the folder, as before.
- A disk changed while a file is open for writing is `OSError: the disk
  was changed while a file was open for writing`, and nothing is
  written to the new one. A 3.5" disk is caught at the next block. A
  5.25" disk (a Disk II can't sense the change) is caught at the next
  block the writer is handed (`write` passes 512 bytes at a time, and
  each is checked), so a swap can reach at most the block in flight on
  the new disk. A swap that lands inside a block's own write or read
  says the same, not `[Errno 5]`: an error of the disk is put to the
  identity check (T7b U12, audit A3). A volume header that can't be read
  then counts as another disk, so a real fault that also takes out block
  2 is reported as a changed disk. ProDOS has the same exposure
  (mailbox #24).
- A reset between the two sectors of a 5.25" block can leave a
  directory block half new, and so an entry pointing at the wrong block,
  which a later 'w' over that file would free (T7b audit A4, unverified;
  Open).
- 'w' over a file whose blocks are cross-linked into another file or
  folder (a disk already damaged, which a disk check reports) frees the
  shared block at the swap, and the other owner loses it. ProDOS 8's
  DESTROY does the same (T7b audit A2).
- A file name in a folder without a name map (one made by hand) must be
  one ProDOS can spell by default: any other is `OSError: [Errno 22]
  Invalid argument`, and no map is made (mailbox #18).
- `save(name, source=None)` (T7b U9; not CPython's) writes `source`, a
  str, or else the program buffer, the source `run()` compiles (and
  `run(source)` puts in it), to the module `NAME.py`, through `open(..., 'w')`,
  so everything above applies to it. `name` is a module name (`'demo'`,
  in the root) or a path (`'/VOL/sub/demo'`); `.py` is added when it isn't
  there, and the last part must be an identifier (else `ValueError:
  save() takes a module name`). An empty buffer is `ValueError: nothing
  to save`, with nothing written. Pinned by the oracle file's U9 pins.
- A file of more than 64 KB (a str's most) is `MemoryError` to read.
- No disk in the drive is `FileNotFoundError` to read, as a missing file
  is, and `OSError: [Errno 19] no disk in drive: 'x.txt'` to write (or to
  `save()`): there is nothing to write to. A read that fails after its
  retries is `OSError: [Errno 5] Input/output error`. Pinned by
  `a_write_with_no_disk_in_the_drive_says_so` (tests/threadsnake_oracle.rs).
- The file object is a class of the prelude's, `TextIOWrapper`: `read`,
  `readline`, `readlines`, iteration by lines, `write`, `flush`, `close`,
  `closed`, `name`, `mode`, and `with`. Its repr and `type(f)` are
  CPython's (`_io.TextIOWrapper`); its exceptions have no `errno`,
  `strerror` or `filename`; `encoding=`, `newline=` and the rest of
  CPython's arguments aren't taken.

## Modules: their files are the disk's

`import NAME` (T6a) reads `NAME.py` from the disk in slot 6, through each
directory's name map (docs/threadsnake-disks.md); `sys.path` starts as
`['/']`, the disk's root. It is CPython's import, by the same rules
(sys.modules first, the module there before its code runs and out again
if the code raises, `from m import *` by `__all__` or by `_`). What
differs:
- A module's `__file__` is its path on the disk (`'/greet.py'`), so its
  repr (`<module 'greet' from '/greet.py'>`) and ImportError's text
  (`cannot import name 'x' from 'greet' (/greet.py)`) name that, where
  CPython names the host's file. Pinned by
  `tests/threadsnake/libs/import_dev`.
- Relative imports (`from . import x`) are a SyntaxError: `relative
  imports aren't in Threadsnake`. Pinned by
  `tests/threadsnake/relimport_dev.py`.
- A folder without `__init__.py` isn't a package: importing it, or
  anything in it, is ModuleNotFoundError, where CPython makes it a
  namespace package. Pinned by `tests/threadsnake/libs/nspkg_dev`.
- **Volumes (T7a).** `'/VOL/...'` reaches another mounted disk by its
  ProDOS volume name (docs/threadsnake-disks.md, "Volumes"), and
  `sys.path` gains `'/NAME'` for each other online volume at the first
  `import` from disk. CPython has no volumes. What follows from the
  rules:
  - `sys.path` is `['/']` until the first disk lookup (an `import` from
    disk or an `open()`), which reads the volumes; then it gains
    `'/NAME'` for each other online volume. CPython sets `sys.path` at
    startup. Reading the volumes then would make `import sys` spin
    drives (lead #39). Pinned by
    `sys_path_gains_the_volumes_at_the_first_disk_lookup`
    (tests/threadsnake_oracle.rs).
  - A package in the root whose name an online volume shares (folder
    `pkg`, volume `PKG`): `import pkg` loads the root's, but its
    `__path__` is `['/pkg']`, which names the volume, so `import
    pkg.mod` loads the volume's `mod`. Pinned by
    `a_root_package_named_like_a_volume_imports_its_submodule_from_the_volume`
    (tests/threadsnake_oracle.rs).
  - Of two online volumes with one name, only the first (in drive order)
    is reachable by name.
  - Slot 6 drive 2 isn't read.
- `sys`, `math` and `string` are built in, Python source in the ROM
  compiled on their first import. `sys` has `modules`, `path` (`['/']`,
  the disk's root) and `version` (`'3.13 (Threadsnake)'`), and nothing
  else yet. `math` has the integer functions (`gcd`, `lcm`, `isqrt`,
  `factorial`, `comb`, `perm`, `prod`), not the float ones or `pi` (no
  floats yet). `string` has the constants and `capwords`, not
  `Formatter` or `Template`. All three print as `(built-in)`, and their
  `__doc__` is None. Pinned by
  `tests/threadsnake/modules_builtin_dev.py`.
- `sys` and `math` are found before `sys.path`, so a `math.py` on the
  disk doesn't shadow `math`. On CPython builds that keep math in
  `lib-dynload` (the oracle's), it does. `string` comes after
  `sys.path`, as CPython's does. Pinned by
  `tests/threadsnake/libs/math_shadow_dev`.
- `os` is built in, found before `sys.path` as `sys` is, with `sep`
  (`'/'`) and `listdir(path='/', /)` only. `listdir` takes its path by
  position; `None` and `'.'` are the root. It lists the folder's names in
  the folder's order, as `open()` and `import` take them: in a folder
  with a name map, the map's Python names (the map's own `PYNAMES` file
  isn't listed); in one without, the ProDOS names, in upper case. A file
  is `OSError: [Errno 20] Not a directory`, where CPython raises its
  subclass `NotADirectoryError`; no disk in any drive is `OSError:
  [Errno 19] no disk in drive`, as a write's. `help(os.listdir)` names
  module `os`, where CPython names `posix`. Pinned by
  tests/threadsnake_os.rs.
- `from m import *` reads `__all__` natively, by index as 3.13 does: a
  list, tuple, str or range, and CPython's TypeError for anything else.
  An instance whose class has its own `__getitem__` is a TypeError too,
  where CPython indexes it. Pinned by
  `tests/threadsnake/libs/star_getitem_dev`.
- A module has `__name__` and `__file__` (and a package `__path__`), not
  `__spec__`, `__loader__`, `__package__` or `__builtins__`; there is no
  `importlib`, and no `.pyc` is written.

## A REPL line is at most 253 characters

Palimpsest's GETLN holds 254 characters and ends a line there by itself.
A longer typed line (or one the Pythia agent types) is thrown away whole,
through its Return, with `SyntaxError: line too long (more than 253
characters)`; none of it runs. CPython's REPL takes any length. Programs
given to `run()` have no line limit. Pinned by `src/rom.rs`
`an_overlong_repl_line_is_rejected_whole`.

## A comprehension in a class body sees the class's names

A comprehension is compiled inline in the unit around it (T1), and in a
class body (T4) that unit's names are its namespace's: so `x` in
`[x for _ in range(2)]` inside `class A:` is `A`'s `x` if it has one.
CPython 3.13 gives a class-level comprehension a scope of its own past
its first iterable, where the class's names aren't seen (the global
`x`, or a NameError). Pinned by `tests/threadsnake/class_comp_scope.py`.

## A class's `__bases__` can't be assigned

CPython lets a program assign a class a new non-empty tuple of bases and
rebuilds its MRO. Threadsnake refuses with `TypeError: Threadsnake can't
change a class's __bases__` (a tuple that isn't one, or an empty one,
gets CPython's own TypeError). Pinned by
`tests/threadsnake/class_set_bases.py`.

## A class has at most 63 bases

`cl_c3` keeps a head per base in a fixed table (`C3_MAX`). More bases is
`TypeError: a class has at most 63 bases in Threadsnake`. CPython has no
such limit. Not pinned by the oracle (a test would need 64 classes).

## A few attributes T4 doesn't build

An exception's `with_traceback()` (its `__traceback__` is None anyway),
and a builtin type's `__mro__` and `__bases__` (`int.__mro__`,
`list.__bases__`: a builtin type has `__name__` alone) are
AttributeErrors. A class's own `__mro__` and `__bases__` work, builtin
bases in them included. Pinned by `tests/threadsnake/exc_missing_dev.py`.

## A builtin type can't be a base

`class L(list)`, and the same for `dict`, `str`, `int`, `tuple`, `set`,
`frozenset`, `enumerate`, `zip`, `reversed`, `type`, `staticmethod`,
`classmethod`, `property` and `super`, is `TypeError: Threadsnake can't
subclass the builtin type 'list'` (as is `type('L', (list,), {})`, and
such a builtin among several bases). CPython makes these classes. A
subclass's dunders would have to reach every native path of its type
(#6 Q1). The types CPython won't subclass either (`bool`, `range`,
`slice`, `NoneType`, the iterators ...) are refused in its words, `type
'bool' is not an acceptable base type`. `object` and the exception
classes are bases as in CPython (U15). Pinned by
`tests/threadsnake/builtin_base_dev.py`.

## A class whose base isn't a class: a different message

`class S(1): pass` and `type('X', (1,), {})` are TypeErrors in both, but
CPython's words come from looking for a metaclass ("metaclass conflict:
..." or "int() takes at most 2 arguments"), and Threadsnake, which has
no metaclasses, says `TypeError: bases must be classes`. Wording only;
not pinned by the oracle.

## super() takes no arguments or two

`super()` and `super(C, x)` work as CPython's. `super(C)` alone (an
unbound super object, used through descriptors) is `TypeError: super()
takes no arguments or two in Threadsnake`. Not pinned by the oracle.

## A property's functions are Python functions

`property(fget, fset, fdel, doc)`, by position or by keyword, works, and
so do `@property` and its `setter`, `getter` and `deleter`. A property's
functions must be Python functions (a builtin as a getter is a
TypeError). Not pinned by the oracle.

## A class's `__dict__` is a snapshot

`C.__dict__` and `vars(C)` give a new dict holding the class's namespace
as it is then. CPython's is a live, read-only `mappingproxy`: in
Threadsnake writing to it changes nothing in the class, a later class
attribute doesn't show in it, and `type(C.__dict__)` is `dict`. Reads
and `in` work as CPython's (its keys besides the class body's differ:
CPython adds `__dict__`, `__weakref__` and others). `vars()` with no
argument (the locals) is `TypeError: vars() needs an argument in
Threadsnake`, and `vars()` of anything but a class or an instance is
CPython's "must have __dict__ attribute" TypeError. Pinned by
`tests/threadsnake/class_dict_snapshot.py`.

## dir(), help(), locals() and `__builtins__`

`dir()` lists the names a program made; it can't list the dunders
CPython's own objects carry (`__class__`, `__init__`, `__eq__` ... on
every object, `__builtins__` and `__spec__` in a module). Names without a
leading underscore are CPython's: a module's, an instance's and its
classes' (along `__mro__`), and the methods of list, dict, set,
frozenset and tuple. A str's and an int's are the methods and attributes
Threadsnake has, fewer than CPython's (no `casefold`, no `bit_length`).
`locals()` is CPython 3.13's: the module's dict at the top level, a new
dict of the bound locals in a function. `__builtins__` is a module named
`builtins` holding every builtin, `True`, `False`, `None` and the
exception classes, as CPython's; but changing it changes no lookup
(the builtins are a rule on the name, not this dict). `help(x)` prints
two lines, not pydoc's page: CPython's first line (`Help on function f
in module __main__:`), then the call's shape, its defaults by `repr()`
and the docstring's first line after ` -- `; a keyword-only parameter's
default isn't shown. A builtin's second line is its signature and one
line on what it does, from a table in ROM (`len(obj, /) -- the number of
items in a container`, `palette(n, i, rgb) -- set palette n's colour i to
$0RGB (0-$FFF)`): CPython's inspect style, or its docstring's for a
builtin with two forms (`range(stop), range(start, stop[, step])`), with
Threadsnake's own parameters (`print` has no `file=`); a builtin class's
(`help(str)`, `help(5)`) is the same line. An iigs function's first line
names module `iigs`, as CPython's would for a module's function.
`help()` alone prints one line and starts no interactive help. Pinned
by `tests/threadsnake/intro_help_dev.py` (and, matching CPython,
`tests/threadsnake/intro_dir.py`, `tests/threadsnake/libs/intro_module`).

## A dunder is a Python function

An operator meeting an instance runs the dunder its class has (`__add__`,
`__radd__`, `__iadd__`, `__neg__` ...) when that is a Python function (a
`def` or a lambda), as CPython does. Anything else there (a builtin such
as `__add__ = len`, a staticmethod, a bound method) is `TypeError: a
dunder must be a Python function in Threadsnake`; CPython runs it through
the descriptor protocol. Pinned by `tests/threadsnake/dunder_func_dev.py`.

## A builtin type's dunders aren't its methods

`d.__setitem__(k, v)`, `d.__getitem__(k)`, `(1).__add__(2)` and the like
call a builtin type's dunder as a method in CPython. Threadsnake's
builtin types have no such attributes: `AttributeError: 'dict' object has
no attribute '__setitem__'`. The operators themselves (`d[k] = v`, `1 +
2`) and a class's own dunders work (#37). Pinned by
`tests/threadsnake/builtin_dunder_dev.py`.

## An exception's text prints an instance natively

An exception's text never runs a frame (#5.3, #7.2). An instance among
its args prints there as `<__main__.P object at 0x...>`, whatever
`__str__` or `__repr__` its class has. That covers `str(e)`, `print(e)`,
an uncaught exception's line, a pause's RESULT and a KeyError's key.
CPython runs them. Pinned by `tests/threadsnake/exc_text_inst_dev.py`.

## An exception of a class's own runs only some of its class

`class E(ValueError)` and the like work as CPython's (U15): `except`,
`isinstance`, `issubclass`, `__mro__`, `args`, `super().__init__(...)`,
attributes set on it, its methods, `raise E` (its `__init__` runs), and
every dunder an instance's class can have. What differs:

- An uncaught one's line, and a Pythia pause's message, print its args
  as BaseException's `str()` does, never its class's `__str__` (#5.3:
  no frame runs mid-unwind). CPython runs it.
- An exception's own fields (`args`, `__context__`, `__cause__`,
  `__traceback__`, `__suppress_context__`) can't be set or deleted:
  `AttributeError: Threadsnake can't set or delete an exception's
  'args'`. Any other attribute (`value` too) goes in its dict, as
  CPython's.
- A generator's `throw(E)`, and Pythia's `raise N E`, E a class with an
  `__init__` of its own, is `TypeError: Threadsnake takes C() here, not
  C, when C has an __init__ of its own`; `throw(E())` works (a native
  call can't run that `__init__`; `raise E` in a program does).

Bases CPython refuses for their layouts (`class E(OSError, StopIteration)`)
are accepted. Pinned by `tests/threadsnake/exc_class_dev.py`.

## A sort that raises leaves the list as it was

`list.sort()` sorts a copy and writes it back at the end (which is what
lets T4 run it again in bytecode when an instance's `__lt__` must run),
so a `__lt__` that raises part-way leaves the list unchanged. CPython
sorts in place and leaves it partly sorted, which Python's documentation
allows ("likely be left in a partially modified state", #52). And
`min()`, `max()` and `sum()` given a native iterator take all of it
first (as `sorted()` does in CPython, #51.1), so an `__lt__` that changes
the dict being iterated doesn't stop them with CPython's "changed size
during iteration". Only an iterator over a list, tuple, dict, set or view
(or their reversed forms) is taken first; over an `enumerate()` or
`zip()` whose items' `__lt__` or `__add__` must run, they are
`SystemError: a Python frame is needed ...` (a range's or a str's never
holds an instance, and stays native). Pinned by `tests/threadsnake/sort_raise_dev.py`.

## print over 65,516 characters isn't restartable from there

`print` builds what it prints in the capture first, so an instance whose
`__str__` or `__repr__` must run sends the whole call to bytecode before
anything shows (U9). When the capture fills (65,516 characters), what is
in it is written out, and from there an instance that needs a frame is
`SystemError: a Python frame is needed outside a restartable operation`.
CPython prints it all. Pinned by
`print_writes_out_a_full_capture_then_cant_restart` in
`tests/threadsnake_oracle.rs`.

## Dunders native code can't call yet (the dispatch table's NOPL lines)

Native work that meets an instance either sends its operation to
bytecode, where the dunder runs (U12: `==`, `<` and the rest, `in`,
`list.index`, `.count`, `.remove` over containers holding instances; U13:
`sorted()`, `list.sort()`, `min()`, `max()`, `sum()`; U14: `hash()`, and
a dict's and a set's operations, displays and comprehensions), or is
listed in
`src/rom.rs` `every_path_to_an_instance_exit_is_in_the_dispatch_table`
under one of these lines. CPython calls the dunder in every case.

- (NOPL hash) A dict's view in a set operator (`d.keys() & s`,
  `d.items() | s`, `d.keys() == s` ...) with an instance whose class has
  `__hash__`, `type(name, bases, ns)` whose `ns` holds one where a name's
  hash meets it (`__module__`'s, say), a class body whose namespace holds
  one (`locals()[obj] = ...`: the namespace is copied into the class, as
  CPython's `type.__new__` copies it), and `isdisjoint()`/`issuperset()` given an iterator of
  them (they may stop part-way, so the call can't be taken again): the
  SystemError. Every other way a dict or set
  takes such a key runs its `__hash__` and `__eq__` as CPython's (U14).
- (NOPL method call) A list's `sort()`, `index()`, `count()`, `remove()`
  and a dict's or set's methods meet an instance's dunder in bytecode
  when called as `x.m(...)` or `list.m(x, ...)`: the prelude takes that
  call again. Through a bound method object (`f = l.sort; f()`) or with
  `**opts` they are the SystemError (#51.2). Pinned by
  `tests/threadsnake/method_call_dev.py`.
- (NOPL argument truth) The truth of a keyword argument that is an
  instance whose class has `__bool__` or `__len__` (`zip()`'s `strict=`,
  `str.splitlines()`'s `keepends`, `iigs.shr()`'s `clear`, `iigs.play()`'s
  `loop`, `iigs.events()`'s `on`, `iigs.rect()`'s `xor`, through
  the box arguments `line()` and `fill()` share with it): the SystemError, loud rather than a
  wrong answer. (A sort's `reverse=` runs in bytecode, U13.)
- (NOPL result truth) A dunder's answer taken as a truth, when it is such
  an instance: `__contains__`'s for `in`, `__eq__`'s for a `!=` made
  from it, and `__exit__`'s for an exception in a `with` (U16): the
  SystemError.
- (NOPL format) `str % args` whose mapping is an instance with
  `__getitem__`, when the format looks a key up in it (`'%(k)s' % G()`;
  `'abc' % G()` is fine), or a dict there whose key that collides is an
  instance: the SystemError. And when a value's `__str__` changes the
  mapping it came from, the key looked up after it sees the change
  (`<pmod>`'s second pass looks every key up again): `'%(n)d %(x)s' % d`,
  x's `__str__` setting `d['n'] = 2`, gives `2 m` where CPython gives
  `1 m`. Pinned by `tests/threadsnake/percent_mutate_dev.py`. Every other way
  `%`, `str.format`, f-strings, `format()` and `ascii()` meet an
  instance runs its code as CPython's (T5 U5). Pinned by
  `tests/threadsnake/percent_inst_dev.py`.

Pinned by `tests/threadsnake/nopl_hash_dev.py` and
`tests/threadsnake/nopl_truth_dev.py`.

## setattr() interns the name it's given

`setattr` makes the str it's given a name (as the compiler does for
`x.name = v`), so each distinct attribute name a program sets at run time
takes a place among the names ("At most 16,384 names" above).
`getattr`, `hasattr` and `delattr` only look the name up (#28.4). A
str no program has spelled is still found as a key in an instance's own
dict (read or deleted there, not interned) or a class's namespace (one
`type(name, bases, dict)` put there: interned when first met), as in
CPython (#35). An empty name is an
AttributeError for all four. CPython has no such table. Not pinned by the
oracle (a test would need a thousand names).

## The iigs module (T6b)

`iigs` is the machine's own module, with no CPython counterpart: under
CPython `import iigs` is ModuleNotFoundError. Threadsnake finds it
before `sys.path`, as it does `sys` and `math`, so a disk's IIGS.PY
never shadows it. Pinned by `tests/threadsnake/iigs_import_dev.py`;
the calls themselves are pinned in `src/rom.rs` (`iigs_*`, against the
running machine) and listed in Pythia's reference.

- Its calls are builtins (`<built-in function plot>`), so a call costs
  no Python frame. `dir()` doesn't exist in Threadsnake: `vars(iigs)`
  lists them.
- `line`, `rect`, `fill` and `hline` take coordinates in
  range(-4096, 4096). Past that is ValueError, never a wrap (the 16-bit
  Bresenham, mailbox #20). `plot`, `pixel` and `hplot` take any int:
  off the screen is ignored, or `pixel`'s ValueError.
- A colour past 3 is refused (ValueError) when any on-screen line in a
  call's y range is a 640 line, whatever x is. `plot(-5, 5, 7)` with
  line 5 in 640 raises, as `fill(-100, 0, -50, 10, 7)` does. A call
  whose rows are all off the screen draws nothing and raises nothing
  (mailbox #25).
- `shr()`'s `clear` with an instance whose class has `__bool__` is the
  (NOPL argument truth) SystemError above.
- `shr(clear=False)` shows what is already in `$E1`. Right after boot
  that is black, since palette 0 is all zeros, so draw-then-show needs
  the palettes set first (mailbox #5, V2). The default 320 palette is
  QuickDraw II's standard one; 640's is black, blue, orange, white in
  each column group.
- The mouse is a super hi-res pointer (mailbox #3). In HGR and text,
  `mouse()` gives the last SHR position and the live button. Nothing
  reads the mouse until `import iigs`; after that, vm_poll drains it
  once a frame.
- Pitches are ints in hundredths of a Hz (44000 is A4, 2750 A0), for
  `tone()`, `note()` and tracks: Threadsnake has no floats, and whole
  hertz can't say A0 (mailbox #55). The range is 2,000-1,000,000; 0 is
  a rest for `note()`.
- `tone()` blocks until the note ends. Ctrl-C, KILL or any error halts
  its oscillator, caught or not. A reset mid-note is a cold reboot:
  the note sounds on for about half a second, until the boot chime
  takes the oscillator over (mailbox #5, V1).
- The voices (`note`, `play`) keep time in frames counted by the
  machine itself: while vm_poll runs, inside iigs's long calls, at
  `>>>`, in a debugger pause's wait, through a collection (on any heap's
  shape, #81), and while a list grows past its capacity (`append`, a
  comprehension: #88). Other natives that run long without polling
  hold the current note and slip the tracks by that time: `'x' * n`
  (about 3 frames per 1,000 characters), `[v] * n` (about 1.3 frames per
  1,000 items), `sorted()` on a big list, an import's compile, and
  Palimpsest's own I/O. A note's deadline still ends it as soon as
  ticking resumes, so no note sticks (mailbox #37, #47).
- While `play()` copies a track (about a frame per 40 notes, measured),
  the voices already playing pause and lose that time; the new track is
  timed from the call, so tracks started one after another stay
  together, a collection inside the copy included (mailbox #76, #79). A
  track holds at most 4,096 notes. Reaching `>>>` ends every `play()`
  track; a `note()` plays on to its deadline (mailbox #40).
- `stop()` and `playing()` take `v=` as `play()` does; `v=None`, or no
  argument, means every voice (#79).
- `wavetable(name, samples)`: a built-in wave's name (sine, square,
  saw, triangle) is ValueError; reusing a custom name replaces its
  samples, and voices using it hear the change at once; at most 8 custom
  waves (mailbox #42).
- Uncaught errors, Ctrl-C, KILL, `monitor()` and a reset silence every
  voice; a caught error, KeyboardInterrupt included, doesn't (#38).
- Once the voices are in use, `print('\a')` rings Threadsnake's own bell
  (440 Hz for 12 frames on oscillator 0) so the music plays through it;
  before that it is Palimpsest's (#61). A program that pokes the sound
  GLU ($C03C-$C03F) while voices play can have its address register
  moved by their tick between two of its writes.
- While voices play, a collection takes about 9% longer, for its ticks
  (measured at U6c on 12,000 live objects: +8.9% for 2-tuples, +9.2%
  for 1-tuples; #81). Once nothing sounds, it costs nothing (#77).
- An uncaught error, Ctrl-C, KILL or a reset turns text back on before
  its line prints, so an error is never invisible. A caught one, a
  program that ends normally and an agent's EXEC that raises all leave
  the picture up (mailbox #3, Seam 3).
- `show3200(pixels, palettes, frames=0)` (graphics U9) has no CPython
  counterpart. It writes its generated code to bank $01's
  $6000-$A00F (its state from $A000) and leaves it there, so anything a program poked into
  that range is lost (poke() allows bank $01). It also changes the
  SCBs: line L names palette 15 - L mod 16. After it returns, the
  picture stays on screen with the last 16 palettes it wrote, so the
  colours are right only for lines 184-199. A key ends it and is
  taken; Ctrl-C raises KeyboardInterrupt.

## socket and ssl (the modem)

`socket` and `ssl` are pure-Python packages on the library disk (beside
`deck`, volume DECK in 3.5" drive 2), not ROM. They drive the machine's
modem (Honeycrisp's, on the SCC's channel A) with Hayes AT commands
through one native, `iigs.serial(data, n, ticks)`; the modem dials, and
for `ssl` does the TLS handshake itself (Threadsnake can't in useful
time). Off unless the machine's modem is on: then `OSError [Errno 19]`.

- `recv` returns a `str` (strs are bytes here; there is no `bytes`), at
  most 256 bytes a call; `sendall` and `send` take a str or a bytearray.
  Code meant for both writes `bytearray('...', 'ascii')` and compares
  bytearrays.
- Timeouts are whole seconds (there are no floats).
- One connection at a time (one modem). A second open socket's
  `connect` is `OSError [Errno 16]`; a call no live socket owns (a
  program ended holding it) is hung up by the next `connect`, and
  `socket.hangup()` frees the line by hand.
- `ConnectionRefusedError` is `socket.ConnectionRefusedError` (an
  `OSError`); it isn't a builtin here. `socket.timeout` is
  `TimeoutError`. An error's text carries `[Errno N]`, but it has no
  `errno` attribute.
- `ssl.wrap_socket` returns the same socket, upgraded in place (no
  `SSLSocket` type); `ssl.SSLCertVerificationError` is an `SSLError`
  only (CPython's is also a `ValueError`). `CERT_NONE` is per
  connection and the machine logs it.
- Only `AF_INET`, `SOCK_STREAM`, dialling out: no `bind`, `listen`,
  `accept`, UDP, `makefile`, or name lookups (`connect` takes a name).

Pinned by `tests/threadsnake_socket.rs`, which also runs one program on
CPython (real sockets) and on the machine against the same echo server.

## json and http (fetch mode)

`json` and `http` are pure-Python packages on the library disk (U9). `http`
makes each request as one fetch-mode call (`ATDT https://host`), so a
program runs the same on the desktop (the modem's own client) and on the
web (the page's `fetch`).

- `json.loads` turns `\uXXXX` escapes (surrogate pairs too) into UTF-8
  bytes, since strs are bytes here; `json.dumps` writes non-ASCII bytes as
  they are (CPython escapes them by default). A number with a fraction or
  an exponent loads as its text, a str (there are no floats). `dumps` takes
  only the object: no `indent`, `sort_keys` or `separators`.
- `http` is not `requests` or `urllib`: `get`, `post`, `request`, a
  `Response` (`status`, `reason`, `headers` with lower-case names,
  `content`, `text`, `json()`, `ok`, `url`) and a `Session`. `text` is the
  body's UTF-8 for the ASCII text screen: ‘ ’ “ ” – — … no-break space
  and • become ' " - ... space and *, and each other non-ASCII character
  is `?`; `content` keeps the bytes. `http.ascii(s)` applies the same
  rule to one string. It runs in the interpreter at about a second a
  kilobyte, so a program that prints from a big JSON body uses `json()`
  and converts only what it prints (the Bluesky demo does). A response
  is at most 65,000 bytes, its head included (a str's most here; past
  that, `HTTPError`), though the modem itself passes up to 1 MB.
- `http.Secret` (repr `<secret>`) and `http.Session` have reprs that hide what they hold,
  and `http.getpass(prompt)` (CPython's `getpass.getpass`, in `http`)
  reads a line from the keyboard without echoing it and returns a `Secret`,
  not a str. An attached agent is shown the screen and every global's repr,
  so neither shows it a password or a token (mailbox #L11). Its code can
  still use or reveal one if it chooses to; that is Pythia's full-control
  posture, and the card says so.

Pinned by `tests/threadsnake_http.rs`, which also runs one `json` program
on CPython and on the machine.

## Not pinned by the oracle (the REPL, not the language)

- The REPL continues with `...` after a line ending in `:` (until an
  empty line), and while brackets or a triple-quoted string are open
  (a blank line inside them doesn't end it: T5 U5d).
- Output goes to the 40-column screen; long lines wrap.
- Ctrl-C at the prompt (`>>>` or `...`) throws the statement being
  typed away and prints `KeyboardInterrupt`, as CPython's REPL does; in
  a Pythia session's Keyboard mode too, and the session goes on (T5
  U6b). A KILL while the agent's keys are in the statement at the prompt
  does the same (T5 U6d, Maddy's #30). The hard stop below is for
  running code.
- Ctrl-C stops a running program (`KeyboardInterrupt`) from the keyboard,
  or from the type-ahead queue only when it is at the queue's head: if
  the Pythia agent has typed ahead, its Ctrl-C waits until the keys before
  it are consumed (which a program that never reads keys does not do).
  Outside a Pythia session an `except` clause catches it, as CPython's
  does. While a session runs (`pythia().agent()`, `ask()`, `serve()`,
  or an F6 session), Ctrl-C is a hard stop: no `except` clause catches
  it (a `finally` still runs) and the session ends at `>>>`, because the
  session is torn down there (mailbox #65, #67). KILL is a hard stop
  everywhere. Pinned by `tests/threadsnake_pythia.rs`
  `ctrl_c_in_a_session_is_hard_and_outside_one_catchable`.
- A running program takes a Ctrl-C where a backward jump lands (every
  loop has one) or at a Python call, as CPython 3.12 takes it at
  JUMP_BACKWARD and at a function's start; a forward jump never takes
  one. The traceback's line is the landing instruction's. An except
  clause's way out, after it has given its exception state back, is never
  where one arrives, so an outer handler's exception stays its own (T7b
  U10a-0, mailbox #63; `src/rom.rs`
  `ctrl_c_at_an_except_clauses_exit_keeps_the_outer_handlers_state`),
  and a try's `finally` still runs when one comes as its body ends
  (U10a-0b, #68-#71: `a_ctrl_c_as_a_try_body_ends_still_runs_its_finally`).
  A `with`'s `__exit__` is a Python call, so a Ctrl-C pending as its body
  ends is taken as `__exit__` is called, before its body runs, as
  CPython's is at `__exit__`'s start.

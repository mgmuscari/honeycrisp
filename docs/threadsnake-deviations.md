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
unbounded. Big integers are Tier 2.

An int is a value in its cell, not an object, so `id(n)` of an int is n
itself (CPython gives an address). It can equal the id of some other
object; ids of everything else are their addresses, unique while they
live.

Pinned by `tests/threadsnake/overflow.py` and `tests/threadsnake/id_ints.py`.

## Memory is the IIgs's

The heap is the RAM above bank $04 (about 830 KB on a 1 MB machine).
Holding more than that raises `MemoryError`; CPython, with gigabytes, gets
further (in `memory.py`, to its recursion limit). A str is at most about
64 KB (one bank), so `"ab" * 40000` raises `MemoryError` too.

Pinned by `tests/threadsnake/memory.py` and `tests/threadsnake/strmax.py`.

## Strings are bytes

A str holds bytes, and the IIgs's character set is ASCII. Source text
outside ASCII (which the IIgs keyboard cannot type) is taken byte by byte,
so `len("é")` is 2. A repr shows such bytes as `\xNN`. `chr(i)` makes
the one byte i, so it takes 0..255 and raises `ValueError: chr() arg not
in range(256)` above that, where CPython goes to 0x10FFFF.

Pinned by `tests/threadsnake/unicode.py` and `tests/threadsnake/chr_bytes.py`.

## Objects print without their address

`print(f)` and `str(f)` give `<function f>`; CPython adds
` at 0x...`, an address that differs from run to run anyway. The same
holds for every object CPython prints with an address: iterators
(`<list_iterator object>`), bound methods of the builtin types
(`<built-in method append of list object>`), and the rest.

Pinned by `tests/threadsnake/funcrepr.py` and
`tests/threadsnake/methodrepr.py`.

## Keyword arguments to Python functions come in Tier 2

Builtins and methods take the keyword arguments they document in T1
(`print(sep=, end=)`, `list.sort(reverse=)`, ...). A function written
in Python takes none yet: `f(a=1)` stops with `TypeError: f() got
keyword arguments, which Threadsnake does not support yet`, where
CPython calls it. Tier 2 (T2) brings defaults and keyword arguments.

Pinned by `tests/threadsnake/kwargs_function.py`.

## list.sort(key=...) shows the list during its key calls

CPython empties the list while `list.sort(key=f)` calls `f`, so `f` sees
`len(xs) == 0`; Threadsnake's prelude keys a snapshot and leaves the
list as it was until the sorted items are written back. A key that
changes the list still ends in `ValueError: list modified during sort`
(an emptied list, which CPython would not see as changed, counts too).
T3's try/finally lets the prelude detach the items as CPython does.

Pinned by `tests/threadsnake/sort_key_sees_list.py`.

## Error messages: the same line, minus CPython's extras

The last line of an error is CPython's, word for word, for every runtime
error the corpus exercises (`tests/threadsnake/errors_*.py`), except:

- CPython 3.13 ends a NameError with `. Did you mean: 'print'?` when a
  similar name exists. Threadsnake stops after `is not defined`. Pinned by
  `tests/threadsnake/errors_suggest.py`.
- There are no tracebacks: the error line is all that is printed.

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

Pinned by `tests/threadsnake/deep_unary.py`.

## A function's code is limited

One function may refer to names about 1000 times (the compiler's table of
name references holds 1024 until the function ends) and the bytecode of
all units being compiled must fit 48 KB; past that, `MemoryError: the
program is too big to compile`. A module's top level has no name-reference
limit.

Pinned by `tests/threadsnake/toobig.py`.

## 384 KB or more

Threadsnake keeps its tables in banks $02-$04 and its heap from bank $05,
so it needs 384 KB. A smaller machine (a stock 256 KB ROM 01, `--ram 256`)
prints `THREADSNAKE NEEDS 384K` and stays at Palimpsest's `*` monitor,
which works as before. Pinned by `src/rom.rs`
`a_machine_too_small_for_threadsnake_boots_to_the_monitor` and
`y_on_a_256k_machine_refuses_and_stays_at_the_monitor`.

## No closures yet

A function defined inside another may read globals, builtins and its own
locals, but not a local of the function around it: that needs a closure
(Tier 1). The compiler stops with `SyntaxError: closures are not
supported yet ('x' is a local of an enclosing function)` rather than
quietly reading a global of the same name. CPython runs these programs.

Pinned by `tests/threadsnake/closure.py`, `tests/threadsnake/closure_late.py`
(the local is assigned after the nested `def`),
`tests/threadsnake/closure_deep.py` (two levels down) and
`tests/threadsnake/closure_recursive.py`: a nested function that calls
itself by name reads its own name from the enclosing function, so it is
rejected too. Workaround: define the helper at top level.
`tests/threadsnake/nested.py` shows what keeps working.

## At most 1024 names

Every distinct identifier a session has seen (variables, functions,
parameters, in programs and at the REPL) takes a slot in a table of 1024,
42 of them keywords and builtins; names are never forgotten until the
machine restarts. The next new name stops compilation with
`MemoryError: too many names`. CPython has no such limit. (Tier 1 will
size this table for libraries; the bytecode operand already allows
65536.)

Pinned by `tests/threadsnake/names_full.py`.

## A REPL line is at most 253 characters

Palimpsest's GETLN holds 254 characters and ends a line there by itself.
A longer typed line (or one the Pythia agent types) is thrown away whole,
through its Return, with `SyntaxError: line too long (more than 253
characters)`; none of it runs. CPython's REPL takes any length. Programs
given to `run()` have no line limit. Pinned by `src/rom.rs`
`an_overlong_repl_line_is_rejected_whole`.

## Not pinned by the oracle (the REPL, not the language)

- The REPL continues with `...` after a line ending in `:` (until an
  empty line), but not inside unclosed brackets; there, the end of the
  input is `SyntaxError: '(' was never closed`.
- Output goes to the 40-column screen; long lines wrap.
- Ctrl-C stops a running program (`KeyboardInterrupt`) from the keyboard,
  or from the type-ahead queue only when it is at the queue's head: if
  the Pythia agent has typed ahead, its Ctrl-C waits until the keys before
  it are consumed (which a program that never reads keys does not do).

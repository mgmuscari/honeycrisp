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
- a repr or str() is built whole, at most one 64 KB str: past that
  `MemoryError`, with nothing of it printed (`print([x, x, x])` with x a
  30,000-character str; `str([123456789] * 16000)`).
One more item or character than that is `MemoryError`; CPython goes on.

Pinned by `tests/threadsnake/memory.py`, `tests/threadsnake/strmax.py`,
`tests/threadsnake/list_16383.py`, `tests/threadsnake/dict_5461.py`,
`tests/threadsnake/repr_over_64k.py` and `tests/threadsnake/str_over_64k.py`.

## Strings are bytes

A str holds bytes, and the IIgs's character set is ASCII. Source text
outside ASCII (which the IIgs keyboard cannot type) is taken byte by byte,
so `len("é")` is 2. A repr shows such bytes as `\xNN`. `chr(i)` makes
the one byte i, so it takes 0..255 and raises `ValueError: chr() arg not
in range(256)` above that, where CPython goes to 0x10FFFF.

Pinned by `tests/threadsnake/unicode.py` and `tests/threadsnake/chr_bytes.py`.

## Sets of strs, tuples and frozensets iterate in another order

Ints hash as CPython's (`hash(n) == n`, `hash(-1) == -2`), so a set of ints
iterates in CPython's order. Strs, tuples and frozensets hash by
CPython's rules (equal values hash equal) but not to its numbers, so
`hash((1, 2))` is another number and a set of them iterates in another
order (CPython's str order changes from run to run anyway). The corpus
prints such sets through `sorted()`.

Pinned by `tests/threadsnake/set_order_tuples.py` and
`tests/threadsnake/hash_numbers.py`.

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
for CPython's `'str' and 'int'`), and T4's `__lt__` would be called in
another sequence.

Pinned by `tests/threadsnake/sort_order_64.py`.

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

## iter(callable, sentinel) comes in Tier 2

`iter(f, sentinel)` calls `f` once per item, which needs a call from
bytecode for each (Tier 2's generators and the prelude's tail calls
carry that). Until then it stops with `TypeError: iter(callable,
sentinel) comes in Threadsnake Tier 2`. One-argument `iter()` and
`next()` are CPython's.

Pinned by `tests/threadsnake/iter_sentinel.py`.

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
as CPython's does (its order then is CPython's). A call takes at most 252
arguments (`SyntaxError: a call has more than 252 arguments`) until
Tier 2's `*args`.

An expression may hold at most 252 values on a frame's stack at once
(its depth is one byte): each pending argument of a call takes one, and
so does each callee. So a call inside another call stops sooner (at 250
arguments in `max(0, max(0, 1, ..., 249))`), and so does a chain of 300
`**`, which groups right to left: `SyntaxError: an expression needs more
than 252 stack cells (Threadsnake's limit)`, before any of the program
runs.

Pinned by `tests/threadsnake/toobig.py`, `tests/threadsnake/consts_4097.py`,
`tests/threadsnake/args_253.py`, `tests/threadsnake/stack_cells.py` and
`tests/threadsnake/stack_cells_pow.py`.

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
parameters, in programs and at the REPL) takes a slot in a table of 1024;
names are never forgotten until the machine restarts. 160 are taken at
boot: the keywords, the builtins, the names of the methods, attributes
and keyword arguments the builtin types know, and the prelude's. The next new name stops compilation with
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

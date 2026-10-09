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

Pinned by `tests/threadsnake/overflow.py`.

## Memory is the IIgs's

The heap is the RAM above bank $04 (about 830 KB on a 1 MB machine).
Holding more than that raises `MemoryError`; CPython, with gigabytes, gets
further (in `memory.py`, to its recursion limit). A str is at most about
64 KB (one bank), so `"ab" * 40000` raises `MemoryError` too.

Pinned by `tests/threadsnake/memory.py` and `tests/threadsnake/strmax.py`.

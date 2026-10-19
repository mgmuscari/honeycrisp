# Threadsnake: a Python for Palimpsest

**Status:** DRAFT · **Weight:** design · **Test command:** `cargo test --release --lib rom && cargo test --release --test threadsnake_oracle`

## Situation

Palimpsest (`rom/palimpsest.s`, 1449 lines) is the homebrew boot ROM: a
machine-language monitor at a `*` prompt, Apple II entry points at their
customary addresses (COUT `$FDED`, RDKEY `$FD0C`, GETLN `$FD6A`, …), demos of
the clock, the DOC and super hi-res, and a slot 6 disk boot. It has no
language. A machine with Applesoft boots to `]`; Palimpsest boots to a
monitor.

What exists to build on:
- **Bank `$FE` of the ROM is empty:** 64 KB, holding only a signature
  (`palimpsest.s:96-101`). Applesoft is about 10 KB.
- **The assembler** (`src/asm.rs`) is ca65-flavoured and handles 65816 code:
  `rep`/`sep`, `.a8/.a16/.i8/.i16`, long addressing, `jsl`/`rtl`, `mvn`/`mvp`,
  `.macro`, `.if`, `.res`, `.align`. It has **no `.include`**: `rom::image()`
  (`src/rom.rs:20`) assembles one `include_str!` source.
- **Palimpsest runs in 6502 emulation mode** (`reset` does `sec; xce`). Its
  I/O routines (`cout1`, `keyin`, `getln`) assume 8-bit registers and a stack
  in page 1.
- **Keyboard input goes through `keyin`**, which drains the type-ahead queue
  (`KEYQ_*`, `src/rom.rs:14-17`) first. That queue is how the Pythia agent
  types, so anything that reads keys through `keyin` can be driven by the
  agent.
- **Test harness:** `src/rom.rs` boots the ROM, types lines (`type_line`) and
  reads the 40-column text screen (`screen`). The SCC records bytes written to
  it (`Channel::tx`, `src/scc.rs:29`).
- CPython 3.13 is on the host.

Maddy's direction (2026-10-09): **Threadsnake**, a Python-flavoured language, written in 65816
assembly in ROM, booting to `>>>` as an Applesoft replacement, with machine
builtins (`peek`, `poke`, hi-res graphics, keys, paddles, sound). The long-term
goal is small pure-Python 3 libraries loading from a 3.5" ProDOS disk (Tier 1:
classes, exceptions, dicts, modules). This document covers **slice 1**: the
smallest working language, built first so its duration can be measured and
used to estimate the rest.

## Proposal

### Shape

```
typed line ──► lexer ──► compiler ──► bytecode ──► VM ──► COUT (screen)
 (keyin/getln)  (INDENT/   (single pass,            (stack machine,    └► SCC port B (tests)
                 DEDENT)    Pratt expressions)        frames in heap)
```

Everything runs on the IIgs in 65816 **native mode**, from ROM bank `$FE`.
The compiler runs on the machine (needed for `>>>` anyway). A host-side
compiler for libraries comes in Tier 1, not here.

### Files

- `rom/threadsnake/*.s`: `bridge.s` (mode switch, I/O), `lexer.s`, `compiler.s`,
  `vm.s`, `objects.s` (ints, strings, names), `gc.s`, `builtins.s`, `repl.s`.
  Each starts with `.org` in bank `$FE` (or a fixed slot after the previous one).
- `src/rom.rs`: `SOURCE` becomes the concatenation of `rom/palimpsest.s` and
  the `rom/threadsnake/*.s` files in a fixed order (`concat!(include_str!(…), …)`).
  No `.include` directive needed.
- `tests/threadsnake/*.py`: the oracle corpus, one feature per file, each a small
  program that prints.
- `tests/threadsnake_oracle.rs`: for each `.py`, run CPython, run the emulated IIgs,
  compare. Skips (prints why) when `python3` is missing.
- `docs/threadsnake-deviations.md`: every place the language knowingly differs
  from CPython, each with the test that pins it.

### Memory map (bank 0 unless stated)

| Range | Use |
|---|---|
| `$0000-$00FF` | Palimpsest's zero page (unchanged) |
| `$0100-$01FF` | emulation-mode stack: used only inside the bridge |
| `$0200-$02FF` | `inbuf` (GETLN, unchanged) |
| `$0400-$07FF` | text page 1 |
| `$0800-$08FF` | the VM's direct page (its registers) |
| `$0900-$1FFF` | the VM's native-mode hardware stack (grows down from `$1FFF`) |
| `$2000-$5FFF` | hi-res pages 1 and 2, untouched (for `hgr` later) |
| `$6000-$6FFF` | the REPL's line history (`rh_*`), the disk reader's state and its block buffer `PD_BUF` (`bridge.s`) |
| `$7000-$90FF` | the disk reader's track buffer (`track.s`, trackread): one track of one drive, valid only inside a disk session |
| `$9100-$910A` | its state (`tc_*`, `tf_*`); nothing else writes `$7000-$910A` (pinned: `bank_00_7000_to_910a_is_written_by_nothing_but_the_disk_reader`) |
| `$910B-$91FF` | free |
| `$9200-$9403` | blit's key tables (`bl_keep`, `bl_vk`) and their tag: they last from call to call, so not in bank `$03`'s graphics region, which the 3.5" driver's sector buffers share (`src/ram_map.rs` lints the whole map) |
| `$9404-$BFFF` | free |
| bank `$02` | the program buffer `run()` compiles (zero-terminated source) |
| bank `$03` | names, globals, compiler tables, the REPL's source, GC worklist |
| bank `$04` | bytecode and constants being compiled |
| bank `$05`… top of RAM | heap: objects, frames, code |

The top of RAM comes from Palimpsest's existing `ramsize` routine, which
now puts back each byte it probes. Threadsnake therefore needs 384 KB;
below that it prints `THREADSNAKE NEEDS 384K` and stays at the monitor.

### The bridge (`bridge.s`)

Native code calls Palimpsest's I/O through long-call stubs placed in bank
`$FF` at addresses visible in bank 0. Each stub:
1. saves native `S`, `D`, `DBR` and the flags
2. loads `S` with a page-1 address and switches to emulation mode
   (`sec; xce`)
3. calls `cout`, `rdkey` or `getln`
4. switches back (`clc; xce`), restores everything, and returns with `rtl`

**Invariant: the VM never recurses on the hardware stack for Python calls.**
Python frames live in the heap. The 5.75 KB native stack is only for the
compiler's recursion (expression nesting) and the VM's own short call chains;
both check depth and raise an error before overflowing.

### Values

32-bit cells, the low bits as tags (MicroPython's "representation A"):

| Low bits | Meaning |
|---|---|
| `…1` | small int: 31-bit signed, value = cell >> 1 |
| `…10` | interned name (an index into the name table) |
| `…00` | pointer to a heap object (24-bit address, 4-byte aligned), or one of the immediates `None`, `True`, `False`, encoded as fixed small addresses that are never real objects |

Heap objects start with a header: a type byte, a GC mark byte, and a 16-bit
size. Slice 1 has two heap types, **str** and **function**, plus the
frame and code objects the VM needs.

Integer overflow past 31 bits raises `OverflowError` in slice 1. CPython has
unbounded ints; big integers are Tier 2. This is the first entry in
`threadsnake-deviations.md`.

### Bytecode

A stack machine with one-byte opcodes and 8- or 16-bit inline operands:
constants, names, jumps, calls, binary and compare operations, `RETURN`,
`PRINT_EXPR` (the REPL echo). The first byte of every code object is a
**format version** (in the heap object it follows the 4-byte GC
header, at offset 4: the code object's own first byte). It costs nothing now and protects the bytecode files that
Tier 1 will put on disks.

### Compiler

A single-pass compiler: the lexer produces tokens including `INDENT`/`DEDENT`,
and the compiler emits bytecode as it parses, with no syntax tree. Statements
are parsed by recursive descent, expressions by precedence climbing (Pratt).
Scoping follows CPython: a name assigned anywhere in a function is a local
(stored in a frame slot), otherwise a global (a lookup in the globals table).
One pass can't know that at a name's first use (`print(x); x = 1` must raise
UnboundLocalError), so inside a function every load and store is emitted as
a global op with a 16-bit operand and recorded in a fixup list; when the
function body ends, the ones naming a local are patched to LOAD_FAST /
STORE_FAST (slot). Locals start unbound, and reading one raises
UnboundLocalError with CPython's message. `global` keeps a name global.
A nested function's names that stay global are passed up to the enclosing
function's fixups; one that turns out to be an enclosing local is a compile
error ("closures are not supported yet") rather than a silent global read.
Module and REPL top level are all global.

### Slice 1 language

- integer literals; `+ - * // %`, unary `-`, comparisons (`== != < <= > >=`),
  parentheses
- `None`, `True`, `False`; `and`, `or`, `not`; truthiness
- strings: `'…'` and `"…"` with `\n \t \\ \' \"`; `+`, `*` by an int, `==`/`!=`
- names, assignment, augmented assignment (`+=` etc.)
- `if`/`elif`/`else`, `while`, `break`, `continue`, `pass`
- `def` with positional parameters, `return`, recursion
- builtins: `print(*args)` (space-separated, newline), `len`, `str`, `peek`,
  `poke` (24-bit address, byte value)
- errors: the run stops and prints the line CPython puts last, e.g.
  `NameError: name 'x' is not defined`, `ZeroDivisionError: integer division
  or modulo by zero` (for `//`; `%` says `integer modulo by zero`, as
  CPython 3.13 does)
- a REPL: `>>>`, `...` while a block is open (an empty line ends it), and the
  `repr` of expression statements echoed, as CPython does
- `run()`: runs the program held in the program buffer. Today only tests fill
  it, by writing into memory; a future editor and `load` will too.

Also in slice 1, by later rulings: chained comparisons (`a < b < c`),
`while … else`, all of CPython's string escapes and adjacent-literal
joining, Ctrl-C (KeyboardInterrupt, from the keyboard or the type-ahead
queue). The oracle compares a SyntaxError by type only; its message may
differ (`docs/threadsnake-deviations.md`).

Not in slice 1: `for`/`range`, lists, dicts, tuples, floats, classes,
`try`/`except`, `import`, keyword arguments, string methods, `input`.
`for … in range()` is slice 2's first unit.

### Output to the serial port

The language writes every output character to the screen through COUT, and
also to SCC channel B when a flag in the direct page is set. Tests set the
flag and read `scc.b.tx`, which gives unlimited, exact output, lowercase
included, with no 40×24 screen to scroll away. On a real machine the same flag
sends output to a printer or terminal — once the SCC is set up:
slice 1 polls RR0's transmit-empty bit before each byte but never
programs the SCC (baud rate, clocks), which the emulator does not need
and a real machine does.

### The oracle

`tests/threadsnake_oracle.rs`, for each `tests/threadsnake/NAME.py`:
1. Run `python3 NAME.py`. Keep stdout, plus the last line of stderr if it
   failed (the exception line).
2. Boot Palimpsest, write the source into the program buffer, set the serial
   flag, type `run()`, and run frames until the `>>>` prompt returns or a
   frame budget runs out.
3. Require the serial bytes to equal (1). On a mismatch, show both outputs
   and the first differing line.

A deviation test names its expected IIgs output in a `# iigs:` comment, and
`threadsnake-deviations.md` links to it.

### Boot

Palimpsest boots to `>>>` after the banner. `monitor()` (and the existing
`$FF69` entry) goes to the `*` monitor; the monitor gains a `Y` command to
return to the REPL. Existing monitor tests enter the monitor through
`monitor()` first.

### Units of work (slice 1; each a RED test, then GREEN, then a commit)

| # | Unit | RED test |
|---|---|---|
| S1 | multi-file ROM; bridge; serial copy; `run()` stub that prints a fixed string; oracle harness | `tests/threadsnake/hello.py` (`print("hello")`) fails: no `run()` |
| S2 | lexer, compiler, VM for integer expressions and `print` | `arith.py`: precedence, `//` and `%` with negative operands (Python floors), comparisons |
| S3 | names, assignment, `if`/`elif`/`else`, `while`, `break`, `continue`, booleans, `None`, `and`/`or`/`not` | `control.py`: a counting loop, FizzBuzz without strings in conditions, short-circuit |
| S4 | strings: literals, escapes, `+`, `*`, `len`, `str`, `==` | `strings.py` |
| S5 | `def`, `return`, locals, recursion, deep recursion stopping with an error | `functions.py`: factorial, Fibonacci; `recursion.py` |
| S6 | mark-sweep GC, `MemoryError` | `gc_stress.py`: builds and drops 100,000 strings, needing many collections |
| S7 | errors (the CPython last line), the REPL with `...` and echo, booting to `>>>` | `errors_*.py`; REPL tests in `rom.rs` typing lines and reading the screen |
| S8 | `peek`, `poke` | `rom.rs`: `poke(0x0400, 0xC1)` puts `A` at the screen's top-left; `peek(0xFE0000)` reads the ROM signature |

**Measurement.** Each unit's commit records how long it took, from its RED
test to green. The slice's review records the total, the ROM bytes used, and
which bug kinds cost the most time. That is the basis for estimating slice 2
and Tier 1.

## Consequences

- **The monitor and every Apple II entry point keep working.** The
  customary addresses, the disk boot, the SHR demo and the clock all stay;
  only the boot target changes (to `>>>`, with `monitor()` to reach `*`).
- **Keyboard input still goes through `keyin`.** Then the Pythia agent's
  type-ahead queue reaches the REPL, and the agent can write Python on this
  machine.
- **Every routine states its register widths.** The comment above each
  routine says its M and X widths on entry and exit, and `.a16`/`.i16` match.
  Wrong-width bugs are the known hazard on the 65816; this is the defence the
  reviewer checks.
- **Python calls never use the hardware stack;** frames are heap objects. The
  native stack overflowing is an error, never a crash.
- **Divergence from CPython is always written down.** If the oracle and the
  IIgs disagree, either it's a bug or it's an entry in
  `threadsnake-deviations.md` with a pinning test. Never a silently adjusted
  expectation.
- **ROM budget:** slice 1 should take well under half of bank `$FE` (32 KB).
  If it takes more, Tier 1 won't fit, and that changes the plan (see Open).
- **One-way door, later:** the bytecode format becomes a public interface
  once bytecode files ship on disks (Tier 1). The version byte is there from
  day one so that's survivable.
- **Interrupts:** the VM runs with interrupts off, as Palimpsest's monitor
  does. If they ever go on, the native-mode IRQ vector (`native_irq`) needs a
  real handler first.

## Verification

1. **Build:** `cargo test --release --lib rom` passes, including
   `assembles_with_vectors_in_place` (entry points and vectors unchanged).
2. **Oracle:** `cargo test --release --test threadsnake_oracle` passes, with every
   `tests/threadsnake/*.py` matching CPython byte for byte, apart from documented
   deviations. The verifier also adds three programs of their own per unit that
   the implementer hasn't seen, and runs them through the oracle.
3. **REPL:** typing `1+2` shows `3`; `x = 5` shows nothing; a two-line `def`
   with `...` then an empty line works; an error prints the exception line
   and returns to `>>>`.
4. **Agent path:** text queued through the type-ahead queue
   (`KEYQ_*`) reaches the REPL (the same test pattern as
   `keyin_drains_the_type_ahead_queue_without_the_keyboard_strobe`).
5. **Memory:** `gc_stress.py` finishes; free heap after the run is within 5%
   of free heap before it.
6. **Limits:** a recursion 10,000 deep stops with an error line and the REPL
   still works afterwards; so does a stack-deep expression (200 nested
   parentheses).
7. **Speed** (measured, not asserted): how many frames a `while` loop to
   10,000 takes, and how long `>>>` takes to answer `1+2`. Both recorded in the
   review.
8. **ROM size:** bytes used in bank `$FE`, recorded per unit.

**What would show the proposal wrong:**
- Wrong-width or bridge bugs dominate the slice's time. Then the next step is
  emulator support (an M/X-width checker on routine entry in a debug build)
  before any more language.
- Slice 1 takes more than 32 KB. Then the language can't all live in ROM, and
  a disk-loaded design comes first.
- Speed is unusable (`1+2` takes over a second to answer). Then the compiler or
  VM design needs rethinking before it grows.

## Open

- **Booting to `>>>` rather than `*`.** Decided here as the point of an
  Applesoft replacement; reversible.
- **40 or 80 columns.** Slice 1 uses Palimpsest's 40-column COUT; Python's
  long lines want 80. A small, separate unit, soon.
- **Out of scope for slice 1:** everything in the "Not in slice 1" list,
  graphics builtins (`hgr`, `hplot`, `shr`, `tone`), a program editor, disk I/O
  and ProDOS, the host-side bytecode compiler and disk-image builder.

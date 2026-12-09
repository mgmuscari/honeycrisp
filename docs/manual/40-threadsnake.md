# Threadsnake

The Python in Palimpsest: the `>>>` prompt, the language as it is, where it differs from CPython, and what is slow.

---

## Threadsnake {#contents}

Threadsnake is a Python 3 written in 65816 assembly and kept in [Palimpsest](30-palimpsest), Honeycrisp's own ROM. It compiles and runs your code on the IIgs itself, at about 2.8 MHz.

It follows CPython 3.13 closely: the same syntax, the same error lines, the same results. Where it differs, it differs on purpose, and these cards say how.

### Using it
- [Getting to >>>](#start), [the prompt](#prompt), [keys](#keys), [blocks](#blocks)
- [Programs: run() and save()](#programs), [stopping one](#ctrl-c), [errors](#errors), [help() and dir()](#help)

### The language
- [Numbers](#numbers), [strings](#strings), [formatting](#formatting), [lists](#lists), [tuples](#tuples), [dicts](#dicts), [sets](#sets), [bytearray](#bytearray)
- [Control flow](#control), [iterating](#iterating), [comprehensions](#comprehensions), [functions](#functions), [closures](#closures), [generators](#generators)
- [Classes](#classes), [exceptions](#exceptions), [with](#with), [modules](#modules), [files](#files), [builtins](#builtins)

### Differences and limits
- [What's different](#differences), [speed](#speed)

### Next steps
- [Drawing on super hi-res](50-iigs#drawing), [the mouse](50-iigs#mouse)
- [Your first deck window](60-deck#first-window)

---

## Getting to >>> {#start}

Turn the machine on with the Palimpsest ROM. After the banner and the chime, Threadsnake starts by itself, in about a second:

```text
  APPLE IIGS  (SCHEMATIC EMULATION)
  PALIMPSEST ROM 1.0 -- HOMEBREW
RAM:   1152K
ADB:   FIRMWARE $05
CLOCK: 2026-11-18 19:58:20
monitor() GOES TO THE * MONITOR
>>>
```

Threadsnake needs 512 KB of RAM. On a smaller machine it prints `THREADSNAKE NEEDS 512K` and leaves you at the `*` monitor.

`monitor()` takes you to [Palimpsest's monitor](30-palimpsest). Its `Y` command brings you back to `>>>` with your variables as you left them.

Next: [the prompt](#prompt)

---

## The prompt {#prompt}

Type a statement and press Return. An expression's value is printed, as in CPython's REPL; `None` is not.

```python
6 * 7
name = 'IIgs'
name.lower()
```

```text
42
'iigs'
```

Output goes to the 40-column text screen, and long lines wrap.

Each line you type is compiled and run on its own. Names you make stay until `run()` clears them or the machine restarts.

Next: [keys](#keys)

---

## Editing keys {#keys}

The prompt is a simple line editor:

| Key | Does |
|---|---|
| Delete, Backspace or Left Arrow | erases the last character |
| Up Arrow | recalls the line before (the last 10 are kept) |
| Down Arrow | the line after; past the newest, an empty line |
| Return | runs the line |
| Ctrl-C | throws the line away and prints `KeyboardInterrupt` |

There is no cursor movement inside a line: to fix the middle, erase back to it. A recalled line is edited the same way.

A line holds at most 253 characters. A longer one is thrown away whole with `SyntaxError: line too long (more than 253 characters)`; none of it runs. Programs given to `run()` have no line limit.

Next: [blocks](#blocks)

---

## Blocks and continuation lines {#blocks}

A line ending in `:` (or starting with `@`) opens a block. The prompt becomes `...` until you type an empty line, which ends the block and runs it.

```python
for i in range(3):
    print(i, i * i)

```

```text
0 0
1 1
2 4
```

While a bracket or a triple-quoted string is open, lines go on with `...` too, and an empty line inside them doesn't end anything:

```python
colours = ['red',
           'green']
len(colours)
```

```text
2
```

Next: [programs](#programs)

---

## Programs: run() and save() {#programs}

A program longer than a few lines lives in the **program buffer**. `run(src)` puts the str `src` in the buffer, clears your globals, and runs it. `run()` with no argument runs the buffer again.

```python
prog = '''
def hello(who):
    print('Hello,', who)

hello('world')
'''
run(prog)
```

```text
Hello, world
```

With a ProDOS disk in the drive, `save('hello')` writes the buffer to the disk as `hello.py`, and `import hello` runs it later. `save('hello', src)` saves a str instead. See [modules](#modules) and [files](#files).

> Note: `run()` clears every global, `prog` included. Keep a program's source in a file on disk if you want it back.

Next: draw something with [the iigs module](50-iigs#drawing), or carry on with the language: [stopping a program](#ctrl-c)

---

## Stopping a program {#ctrl-c}

Press **Ctrl-C** to stop a running program. It stops with `KeyboardInterrupt` and you are back at `>>>`.

The program notices Ctrl-C at the top of each loop and at each function call, so any loop can be stopped. A `try` with `except KeyboardInterrupt` catches it, as in CPython, and `finally` clauses run on the way out.

A disk read stops between blocks; a sound from `iigs.tone()` is cut off.

Inside a [Pythia](80-pythia) session Ctrl-C is a hard stop: no `except` catches it, and the session ends at `>>>`.

Next: [errors](#errors)

---

## Errors {#errors}

An error prints one line, the last line of CPython's traceback, word for word:

```python
[1, 2][5]
'a' + 1
```

```text
IndexError: list index out of range
TypeError: can only concatenate str (not "int") to str
```

There is no traceback above it: no file, no line, no chain of "During handling of the above exception". `__context__` and `__cause__` are still set if you catch the error.

CPython's hints are left off: a NameError stops after `is not defined`, with no `Did you mean`.

A syntax error stops the whole statement or program before any of it runs. Its message is CPython's for the common cases, but not always word for word.

Next: [help() and dir()](#help)

---

## help() and dir() {#help}

`help(x)` prints two lines: what `x` is, then its signature and one line on what it does.

```python
help(len)
```

```text
Help on built-in function len in module builtins:
len(obj, /) -- the number of items in a container
```

For your own function it shows the parameters, their defaults, and the first line of the docstring. `help()` alone prints one line; there is no interactive help.

`dir()` lists the names you have made; `dir(x)` lists an object's attributes and methods:

```python
dir([])
```

```text
['append', 'clear', 'copy', 'count', 'extend', 'index', 'insert', 'pop', 'remove', 'reverse', 'sort']
```

`dir()` doesn't show the dunders CPython's objects carry (`__class__`, `__init__` ...).

Next: [numbers](#numbers)

---

## Numbers {#numbers}

Threadsnake has one kind of number: the **int**, 31 bits wide, from -1073741824 to 1073741823. A result outside that range is an error, never a wrap:

```python
1073741823
x = 1073741823
x + 1
```

```text
1073741823
OverflowError: integer out of range (31 bits)
```

The same goes for `2 ** 31`, `1 << 31`, and a literal past the limit.

There are **no floats** yet. `1.5` is a SyntaxError, `/` (true division) is a SyntaxError, and `2 ** -1` raises `ValueError: a negative exponent needs floats`. Use `//` and `%`.

`bool` is an int, as in CPython: `True + 1` is 2.

Next: [numbers, part 2](#numbers-2)

---

## Numbers, part 2 {#numbers-2}

The integer operators all work: `+ - * // % **`, the bitwise `& | ^ ~ << >>`, and the comparisons, chained or not. `//` and `%` round toward minus infinity, as CPython's do.

```python
-7 // 2, -7 % 3, 5 & 3, ~5, -16 >> 2
int('ff', 16), hex(255), bin(5), oct(8)
0xFF, 0o17, 0b101, 1_000_000
```

```text
(-4, 2, 1, -6, -4)
(255, '0xff', '0b101', '0o10')
(255, 15, 5, 1000000)
```

Not there: `divmod()`, `pow()` and `round()`; use `//`, `%` and `**`. For more, `import math`: see [math](#stdlib).

`id(n)` of an int is `n` itself, and `is` compares two ints by value. Use `==` anyway.

Next: [strings](#strings)

---

## Strings {#strings}

A str is a run of **bytes**, and the IIgs's character set is ASCII. Quotes, escapes, raw strings and triple quotes work as in CPython; so do indexing, slicing, `+`, `*` and `in`.

```python
s = 'Hello, IIgs'
s[0], s[-4:], s[::-1]
s.upper(), s.split(', '), 'g' in s
```

```text
('H', 'IIgs', 'sgII ,olleH')
('HELLO, IIGS', ['Hello', 'IIgs'], True)
```

Because a str is bytes:
- `chr(i)` takes 0 to 255, and `ord()` gives the byte.
- A non-ASCII character in source counts as its bytes: `len('é')` is 2.
- There is no `bytes` type and no `b'...'` literal; strs and [bytearray](#bytearray) do that job. There is no `encode()` or `decode()`.

A str holds at most about 64 KB.

Next: [string methods](#string-methods)

---

## String methods {#string-methods}

These are the str methods Threadsnake has:

`capitalize center count endswith find format index isalnum isalpha isdigit islower isspace isupper join ljust lower lstrip partition replace rfind rindex rjust rpartition rsplit rstrip split splitlines startswith strip title upper zfill`

```python
'a,b,,c'.split(','), ' x '.strip(), '-'.join(['a', 'b'])
'abc'.center(9, '*'), '7'.zfill(3), 'one two'.title()
```

```text
(['a', 'b', '', 'c'], 'x', 'a-b')
('***abc***', '007', 'One Two')
```

Missing, among others: `casefold`, `swapcase`, `removeprefix`, `removesuffix`, `translate`, `expandtabs`, `isnumeric`, `encode`. The `string` module has the usual constants and `capwords()`: see [modules built in](#stdlib).

Next: [formatting](#formatting)

---

## Formatting {#formatting}

f-strings, `str.format()`, `format()` and `%` all work, with CPython's format specs for ints and strs: width, fill, alignment, sign, `,`, `0`, and the types `d x X o b c s`.

```python
n = 255
f'{n:>6}|{n:x}|{n:08b}|{n:,}'
f'{n=}'
'{:^7}|{:+d}'.format('mid', 5)
'%5s|%-4d|%c' % ('hi', 7, 65)
```

```text
'   255|ff|11111111|255'
'n=255'
'  mid  |+5'
'   hi|7   |A'
```

The float types (`e E f F g G %`) raise `ValueError: Threadsnake has no floats: format code 'f'`, even on an int. A formatted result is at most about 64 KB.

Next: [lists](#lists)

---

## Lists {#lists}

Lists are CPython's: indexing, slicing, slice assignment, `del`, `+`, `*`, `in`, and the methods `append clear copy count extend index insert pop remove reverse sort`.

```python
x = [3, 1, 2]
x.sort()
x.append(9)
x[1:3] = ['a']
x, x[::-1], len(x)
```

```text
([1, 'a', 9], [9, 'a', 1], 3)
```

`sort()` and `sorted()` take `key=` and `reverse=`, and are stable.

A list holds at most 16,382 items (an object must fit in 64 KB). One more is `MemoryError`.

Next: [tuples](#tuples)

---

## Tuples and unpacking {#tuples}

Tuples work as in CPython, with `count` and `index`. Unpacking works in assignments, `for` loops and calls, including a starred target:

```python
a, *rest = [1, 2, 3]
a, rest
first, (x, y) = 'p', (4, 5)
first, x + y
```

```text
(1, [2, 3])
('p', 9)
```

Calls take `*args` and `**kwargs` too. What doesn't work is a star **inside a display**: `[*a, 4]`, `(*a, 4)`, `{*a}` and `{**d, 'k': 1}` are a SyntaxError. Build the result another way:

```python
a = [2, 3]
a + [4]
d = {'a': 1}
e = dict(d); e['k'] = 1; e
```

```text
[2, 3, 4]
{'a': 1, 'k': 1}
```

Next: [dicts](#dicts)

---

## Dicts {#dicts}

Dicts keep insertion order and have CPython's methods: `clear copy fromkeys get items keys pop popitem setdefault update values`, plus `|` and `|=`.

```python
d = dict(a=1, b=2)
d['c'] = 3
d.get('z', 0), list(d.items())[-1]
d | {'z': 26}
{k: v * 10 for k, v in d.items()}
```

```text
(0, ('c', 3))
{'a': 1, 'b': 2, 'c': 3, 'z': 26}
{'a': 10, 'b': 20, 'c': 30}
```

A dict holds at most 5,460 entries. Keys are hashed by CPython's rules: anything hashable works, your own classes' `__hash__` and `__eq__` included.

Next: [sets](#sets)

---

## Sets {#sets}

`set` and `frozenset` have CPython's operators and methods.

```python
s = {1, 2, 3}
s & {2, 3, 4}, s | {9}, s - {1}, s ^ {1, 5}
s.issubset(range(10)), frozenset([1, 2]) == {1, 2}
```

```text
({2, 3}, {1, 2, 3, 9}, {2, 3}, {2, 3, 5})
(True, True)
```

A set of ints iterates in CPython's order. A set of strs or tuples iterates in another order than CPython's (whose own str order changes from run to run); use `sorted()` when the order matters.

A set holds at most 5,460 items.

Next: [bytearray](#bytearray)

---

## bytearray {#bytearray}

A `bytearray` is a mutable run of bytes, the way to hold screen data, samples, or anything binary. Its methods are `append`, `extend`, `pop`, `clear` and `copy`.

```python
b = bytearray(4)
b[0] = 255
b[2:4] = 'hi'
b, b[2], len(b)
bytearray([65, 66]), bytearray('ok')
```

```text
(bytearray(b'\xff\x00hi'), 104, 4)
(bytearray(b'AB'), bytearray(b'ok'))
```

Differences from CPython:
- A str counts as bytes: `bytearray('hi')` needs no encoding, and a str can go in a slice, after `in`, or after `+`.
- Assigning to a slice never changes the size. A slice of 2 takes exactly 2 bytes; anything else is `ValueError`. `append`, `extend`, `pop`, `del b[i]` and `+=` do change it.
- At most 65,516 bytes.

The [iigs module](50-iigs) takes bytearrays for pixels and memory.

Next: [control flow](#control)

---

## Control flow {#control}

`if`/`elif`/`else`, `while`, `for`, `break`, `continue`, `pass`, and the `else` of a loop work as in CPython, and so does `x if c else y`.

```python
for n in range(2, 12):
    for d in range(2, n):
        if n % d == 0:
            break
    else:
        print(n, end=' ')

```

```text
2 3 5 7 11
```

Not there yet:
- `match` / `case`: a SyntaxError. Use `if`/`elif`.
- The walrus `:=`: a SyntaxError. Assign on a line of its own.
- `async` and `await`.

`global` and `nonlocal` work. `del` works on names, items, slices and attributes.

Next: [iterating](#iterating)

---

## Iterating {#iterating}

`range`, `enumerate`, `zip`, `reversed`, `sorted`, `map`, `filter`, `iter` and `next` work as in CPython, as do `sum`, `min`, `max`, `any` and `all`.

```python
list(enumerate('ab', 1)), list(zip('ab', [1, 2]))
sorted(['bb', 'a', 'ccc'], key=len, reverse=True)
min([4, 2, 8]), sum([1, 2, 3], 10), any([0, 1])
```

```text
([(1, 'a'), (2, 'b')], [('a', 1), ('b', 2)])
['ccc', 'bb', 'a']
(2, 16, True)
```

`map()`, `filter()`, and `zip()` or `enumerate()` over a generator are generators here (their type prints as `generator`). They are as lazy as CPython's, but about ten times slower than writing the loop out: prefer a `for` loop or a comprehension.

Your own iterators work: a class with `__iter__` and `__next__` that raises `StopIteration`.

Next: [comprehensions](#comprehensions)

---

## Comprehensions {#comprehensions}

List, dict and set comprehensions and generator expressions work, with several `for`s and `if`s:

```python
[x * x for x in range(5)]
{x % 3 for x in range(9)}
[(i, j) for i in range(2) for j in range(2) if i != j]
sum(x for x in range(10))
```

```text
[0, 1, 4, 9, 16]
{0, 1, 2}
[(0, 1), (1, 0)]
45
```

One difference: inside a `class` body, a comprehension sees the class's own names. CPython hides them after the first `for`.

Next: [functions](#functions)

---

## Functions {#functions}

`def` takes positional and keyword parameters, defaults, `*args`, keyword-only parameters, `**kwargs`, and the `/` marker. Decorators and docstrings work.

```python
def f(a, b=2, *args, c, **kw):
    return a, b, args, c, kw

f(1, c=3, z=4)
f(1, 2, 3, c=0)
```

```text
(1, 2, (), 3, {'z': 4})
(1, 2, (3,), 0, {})
```

Recursion goes 1,000 calls deep, then `RecursionError`, as in CPython.

A function's object prints as `<function f>`, without CPython's address.

Limits you are unlikely to meet: 255 local variables per function, functions nested 52 deep. Past those the program won't compile and the SyntaxError says which limit.

Next: [lambdas and closures](#closures)

---

## Lambdas and closures {#closures}

`lambda` works anywhere an expression does. Inner functions see their outer function's variables, and `nonlocal` lets them change one:

```python
def counter():
    n = 0
    def inc():
        nonlocal n
        n += 1
        return n
    return inc

c = counter()
c(), c(), c()
sorted(['b', 'A', 'c'], key=lambda s: s.lower())
```

```text
(1, 2, 3)
['A', 'b', 'c']
```

Next: [generators](#generators)

---

## Generators {#generators}

A function with `yield` is a generator. `yield from`, `send()`, `throw()` and `close()` work.

```python
def countdown(n):
    while n > 0:
        yield n
        n -= 1

list(countdown(3))
def echo():
    while True:
        got = yield
        print('got', got)

g = echo(); next(g); g.send('hi')
```

```text
[3, 2, 1]
got hi
```

`throw()` takes one argument, an exception class or instance; the old two- and three-argument forms are a TypeError.

`list()`, `sorted()`, `sum()`, `min()`, `max()`, `str.join()` and the like take **all** of a generator's items before they start work. The result is CPython's, but if the generator prints as it goes, the order of output can differ. `for`, `in`, `any()`, `all()` and unpacking take items one at a time.

Next: [classes](#classes)

---

## Classes {#classes}

Classes work as in CPython: `__init__`, class and instance attributes, methods, `@staticmethod`, `@classmethod`, `@property` with its setter and deleter.

```python
class Point:
    def __init__(self, x, y):
        self.x, self.y = x, y
    def __repr__(self):
        return f'Point({self.x}, {self.y})'
    def __add__(self, o):
        return Point(self.x + o.x, self.y + o.y)
    @property
    def size(self):
        return abs(self.x) + abs(self.y)

p = Point(1, 2) + Point(1, 1)
p, p.size
```

```text
(Point(2, 3), 5)
```

Next: [inheritance](#inheritance)

---

## Inheritance {#inheritance}

Single and multiple inheritance work, with CPython's method order (C3), `super()`, `isinstance()` and `issubclass()`.

```python
class Animal:
    def __init__(self, name):
        self.name = name
    def speak(self):
        return self.name + ' makes a sound'

class Dog(Animal):
    def speak(self):
        return super().speak() + ': woof'

Dog('Rex').speak(), isinstance(Dog('x'), Animal)
```

```text
('Rex makes a sound: woof', True)
```

A built-in type can't be a base: `class L(list)` is `TypeError: Threadsnake can't subclass the builtin type 'list'`. Keep a list in an attribute instead. Exception classes and `object` are bases as usual.

`super()` takes no arguments or two.

Next: [special methods](#dunders)

---

## Special methods {#dunders}

Operators, `len()`, indexing, `in`, calls, iteration, `str()`, `repr()`, `hash()` and comparisons run your class's dunders, as in CPython:

```python
class Bag:
    def __init__(self, *items):
        self.items = list(items)
    def __len__(self):
        return len(self.items)
    def __getitem__(self, i):
        return self.items[i]
    def __contains__(self, x):
        return x in self.items
    def __str__(self):
        return 'Bag of ' + str(len(self))

b = Bag(1, 2, 3)
len(b), b[0], 2 in b, str(b)
```

```text
(3, 1, True, 'Bag of 3')
```

A dunder must be a Python function (a `def` or a `lambda`). `__add__ = len` or a staticmethod there is a TypeError.

A built-in type's dunders aren't methods you can call: `(1).__add__(2)` and `d.__getitem__(k)` are AttributeErrors. Use the operator.

Next: [exceptions](#exceptions)

---

## Exceptions {#exceptions}

`try`, `except` (with a tuple of classes, with `as`), `else`, `finally`, `raise`, `raise ... from`, and `assert` work as in CPython.

```python
def safe_div(a, b):
    try:
        return a // b
    except ZeroDivisionError as e:
        print('caught:', e)
        return 0
    finally:
        print('done')

safe_div(7, 0)
```

```text
caught: integer division or modulo by zero
done
0
```

Define your own by subclassing `Exception` (or any built-in exception). Its `__init__` and methods run, and `except` finds it.

Next: [exceptions, part 2](#exceptions-2)

---

## Exceptions, part 2 {#exceptions-2}

The built-in exception classes: `BaseException Exception ArithmeticError AssertionError AttributeError EOFError FileNotFoundError GeneratorExit ImportError IndentationError IndexError KeyError KeyboardInterrupt LookupError MemoryError ModuleNotFoundError NameError NotImplementedError OSError OverflowError RecursionError RuntimeError StopIteration SyntaxError SystemError TabError TimeoutError TypeError UnboundLocalError ValueError ZeroDivisionError`

OSError's subclasses (`PermissionError`, `IsADirectoryError` ...) aren't there; those errors are plain `OSError` with CPython's `[Errno N]` text.

When an exception is printed, its text comes from its `args`, never from your class's `__str__` or `__repr__`:

```python
class Oops(Exception):
    def __str__(self):
        return 'custom text'

raise Oops('the args')
```

```text
Oops: the args
```

`str(e)` and `print(e)` give `the args` too. To show your own text, pass it as the argument. An exception's `__traceback__` is `None`, and its `args` can't be reassigned.

Next: [with](#with)

---

## with {#with}

`with` runs `__enter__` and `__exit__`, and an `__exit__` that returns true swallows the error. Files are context managers.

```python
class Noisy:
    def __enter__(self):
        print('in')
        return 7
    def __exit__(self, kind, value, tb):
        print('out', kind)
        return True

with Noisy() as v:
    print(v)
    1 // 0

```

```text
in
7
out <class 'ZeroDivisionError'>
```

`__exit__`'s third argument is always `None`. Several items go on one line, `with A() as a, B() as b:`, but not inside brackets: `with (A() as a, B() as b):` is a SyntaxError.

Next: [modules](#modules)

---

## Modules and import {#modules}

`import NAME` reads `NAME.py` from the disk and runs it, once; `from m import x`, `import m as n`, `from m import *` and packages (a folder with `__init__.py`) work as in CPython.

Given a disk holding `greet.py`:

```python
import greet
greet.hello('IIgs'), greet
```

```text
('Hello, IIgs', <module 'greet' from '/greet.py'>)
```

`sys.path` starts as `['/']`, the root of the first disk. Each other disk in a drive is added as `'/NAME'`, its volume name, the first time you import from disk. Paths, drives, and how a disk's names map to Python's are in [Files and disks](50-iigs).

Not there: relative imports (`from . import x` is a SyntaxError), folders without `__init__.py` as packages, `importlib`, `.pyc` files. A module is compiled on the IIgs each time it's imported in a session.

Next: [built-in modules](#stdlib)

---

## Built-in modules {#stdlib}

Four modules are in the ROM and need no disk. A `.py` of the same name on the disk doesn't hide `sys`, `math` or `os`.

- `sys`: `modules`, `path`, `version`. Nothing else.
- `math`: the integer functions `gcd`, `lcm`, `isqrt`, `factorial`, `comb`, `perm`, `prod`. No floats, so no `pi` or `sqrt`.
- `string`: `ascii_letters`, `digits`, `punctuation` and the other constants, and `capwords()`.
- `os`: `sep` and `listdir(path)`, the names in a folder on the disk.

```python
import math, sys
math.gcd(12, 18), math.factorial(10), math.isqrt(99)
sys.version
```

```text
(6, 3628800, 9)
'3.13 (Threadsnake)'
```

The machine's own module, `iigs` (graphics, sound, input), has [its own stack](50-iigs). `deck`, `socket`, `json` and `http` come on the library disk: see [deck](60-deck) and [Networking](70-network).

Next: [files](#files)

---

## Files: reading {#files}

`open(path)` reads a text file from the disk. A path starts at the disk's root: `'notes.txt'` and `'/notes.txt'` are the same file. The file object reads with `read()`, `readline()`, `readlines()` and `for line in f`, and works with `with`.

Given a disk holding `notes.txt`:

```python
with open('notes.txt') as f:
    for line in f:
        print(line.rstrip())

```

```text
line one
line two
```

A file is read whole, so it can be at most 64 KB. Line ends (CR, LF or CR LF) all come back as `'\n'`.

A missing file, or no disk in the drive, is `FileNotFoundError`.

Next: [writing files](#files-2)

---

## Files: writing {#files-2}

`open(path, 'w')` writes a file (replacing one that's there) and `open(path, 'a')` appends. Only text: modes with `b`, `+` or `x` are a ValueError.

```python
with open('out.txt', 'w') as f:
    f.write('saved\n')

open('out.txt').read()
```

```text
6
'saved\n'
```

(The `6` is `write()`'s count, printed because a statement at `>>>` shows its value, even inside a block.)

- **One file is open for writing at a time.** A second is `OSError: only one file may be open for writing`. Close the first, or use `with`.
- The file appears on the disk, whole, when it is closed or flushed. A program that ends closes its files.
- Don't reset while the drive is writing.

Disks, volumes and errors like a full disk: [Files and disks](50-iigs).

Next: [builtins](#builtins)

---

## Builtins {#builtins}

These are all the built-in functions and types:

`abs all any ascii bin bool breakpoint bytearray callable chr classmethod compile delattr dict dir enumerate eval exec filter format frozenset getattr globals hasattr hash help hex id input int isinstance issubclass iter len list locals map max min monitor next object oct open ord peek poke print property pythia range repr reversed run save set setattr slice sorted staticmethod str sum super tuple type vars zip`

Threadsnake's own: `run()` and `save()` ([programs](#programs)), `monitor()` ([Palimpsest](30-palimpsest)), `peek(addr)` and `poke(addr, b)` (memory: see [the iigs module](50-iigs)), and `pythia()` ([Pythia](80-pythia)).

CPython builtins that **aren't** here: `float`, `complex`, `bytes`, `memoryview`, `divmod`, `pow`, `round`, `aiter`, `anext`. For keys and the mouse, see [the iigs module](50-iigs).

`print` takes `sep`, `end` and `flush`, but no `file=`.

`input(prompt='')` writes the prompt, reads a line and returns it without its Return. Delete edits as you type, and up and down recall lines from `>>>`; the answer itself isn't kept. Ctrl-C is a `KeyboardInterrupt`. A line past 253 characters is a `ValueError`. There is no Ctrl-D, so `EOFError` comes only inside an agent's exec or eval, which has no keyboard; a program an agent is [driving](80-pythia#driving) reads what it types. For a single key, or to keep a program moving while it waits, see [the iigs module](50-iigs).

Next: [exec and eval](#exec)

---

## exec, eval and compile {#exec}

`exec(src)`, `eval(src)` and `compile(src, name, mode)` work, in your module's globals or a dict you give:

```python
exec('z = 6 * 7')
z, eval('z + 1')
g = {}
exec('a = 1', g)
g['a']
```

```text
(42, 43)
1
```

Differences:
- Inside a function, `exec` and `eval` see the module's globals, not the function's locals.
- A `locals` argument (other than the globals dict itself) is a TypeError.
- A code object runs only in the module it was compiled in.

Next: [what's different](#differences)

---

## What's different from CPython {#differences}

Most Python you know runs as it is. The differences, grouped:

- [Not in Threadsnake yet](#missing): floats, `/`, big ints, `match`, `:=` ...
- [Memory](#memory): about 830 KB, 64 KB an object
- [Limits on code](#code-limits): names, locals, line length
- [Classes](#class-diffs): built-in bases, `__dict__`, `vars()`
- [Printing objects](#printing): no addresses, set order
- [Files](#file-diffs) and [imports](#import-diffs)

Each card says what happens and what to do instead.

Next: [not in Threadsnake yet](#missing)

---

## Not in Threadsnake yet {#missing}

| Missing | What happens | Instead |
|---|---|---|
| floats | `1.5` is a SyntaxError | ints, scaled (cents, not dollars) |
| `/` | SyntaxError | `//` and `%` |
| ints past 31 bits | `OverflowError` | split the number |
| `match` | SyntaxError | `if` / `elif` |
| `:=` | SyntaxError | assign first |
| `[*a, x]`, `{**d}` | SyntaxError | `a + [x]`, `dict(d)` |
| `@` as an operator | SyntaxError | a method |
| `bytes`, `b'..'` | SyntaxError | str, bytearray |
| `async`, `await` | SyntaxError | generators |

Also missing: relative imports, `importlib`, most of the standard library (only [these modules](#stdlib) are built in), `divmod`, `pow` and `round`.

Next: [memory](#memory)

---

## Memory {#memory}

Your objects share the RAM above the first 320 KB: about 830 KB on a 1 MB machine, more with more RAM. Holding more is `MemoryError`, which you can catch.

Each object fits in one 64 KB bank, so:
- a str or bytearray is at most about 64 KB;
- a list holds at most 16,382 items;
- a dict or set at most 5,460;
- `repr()`, `str()` or a format result is at most 64 KB.

Unused objects are collected, but never moved. After a lot of churn (many small objects made and dropped), growing one big list or str past tens of KB can fail with `MemoryError` even with free memory left in smaller pieces. Build big objects first, or keep containers small.

Containers nest a few hundred deep: `repr()` of a list nested about 536 deep, or `==` about 383 deep, is `RecursionError`.

Next: [limits on code](#code-limits)

---

## Limits on code {#code-limits}

- A line typed at `>>>`: 253 characters. `run()` has no line limit.
- A function: 255 local variables (parameters included), 127 variables shared with inner functions; functions nest 52 deep.
- One expression: 252 values on the stack at once (a chain of 300 `**` hits it).
- One compile: about 48 KB of bytecode and 4,096 constants: `MemoryError: the program is too big to compile`. Split a big program into modules.
- Names: every distinct name a session has seen (variables, attributes, keys passed as `**kwargs`) stays in a table until the machine restarts. About 7,000 fit; then `MemoryError: too many names`. A name is at most 255 characters.
- A class: at most 63 bases.
- Line numbers are per statement: a statement over several lines reports its first line.

Each limit is a clear error before anything runs, or at the moment it is hit.

Next: [classes](#class-diffs)

---

## Classes: differences {#class-diffs}

- Built-in types (`list`, `dict`, `str`, `int` ...) can't be subclassed. Wrap one in an attribute.
- A dunder must be a `def` or a `lambda`.
- A built-in type's dunders aren't callable methods: write `a + b`, not `a.__add__(b)`, for ints and lists.
- `C.__dict__` and `vars(C)` are a copy, taken when you ask; writing to it changes nothing. `vars()` needs an argument.
- A class's `__bases__` can't be reassigned.
- `int.__mro__` and `list.__bases__` don't exist; your own classes' do.
- An exception's text is built from its `args`, never by its class's `__str__` (see [exceptions, part 2](#exceptions-2)).
- `property`'s getter, setter and deleter must be Python functions.
- There are no metaclasses.

Next: [printing objects](#printing)

---

## Printing objects {#printing}

Objects that CPython prints with an address print without one:

```python
def f(): pass

f, iter([1])
```

```text
(<function f>, <list_iterator object>)
```

Sets of strs and tuples iterate in a different order than CPython's; use `sorted()` for output you compare. `hash()` of a str or tuple is a different number than CPython's, though equal values still hash equal.

`sorted()` of 64 or more items gives CPython's result, but may call your `__lt__` in a different order and a different number of times.

A `sort()` whose `__lt__` raises leaves the list as it was; CPython leaves it partly sorted.

Next: [files](#file-diffs)

---

## Files: differences {#file-diffs}

- Text only: `'r'`, `'w'`, `'a'` (and `'wt'`, `'at'`). No binary, no `'+'`, no `'x'`.
- One file open for writing at a time; reading has no limit.
- A new file shows up at its first flush or close, whole. Until then reading it is `FileNotFoundError`.
- A file is at most 64 KB.
- Errors are plain `OSError`: `[Errno 21] Is a directory`, `[Errno 13] Permission denied`, `[Errno 28] No space left on device`, `[Errno 30] Read-only file system`. They have no `errno` attribute.
- `open()` takes only a path and a mode: no `encoding=` or `newline=`.
- A new file is ProDOS type TXT, its lines ending in CR, so ProDOS 8 and GS/OS read it.

The disk side (names, folders, volumes, what a reset does mid-write) is in [Files and disks](50-iigs).

Next: [imports](#import-diffs)

---

## Imports: differences {#import-diffs}

- Modules are `.py` files on ProDOS disks. A module's `__file__` is its disk path, such as `'/greet.py'`.
- `sys.path` is `['/']` until the first import from disk or `open()`, which adds each other disk in a drive as `'/NAME'`.
- No relative imports, no namespace packages (a folder needs `__init__.py`), no `importlib`, no `.pyc`.
- A module has `__name__` and `__file__` (a package also `__path__`), not `__spec__` or `__loader__`.
- `sys`, `math` and `os` are found before `sys.path`, so a disk can't replace them. `string` comes after, as in CPython.
- There is no `builtins` module to import; `__builtins__` is there, but changing it changes no lookup.

Next: [speed](#speed)

---

## Speed {#speed}

The IIgs runs at 2.8 MHz, and Threadsnake is an interpreter on it. Rough times on a stock machine (60 frames = 1 second):

| Work | Time |
|---|---|
| empty `for` loop, 10,000 times | 2.3 s |
| `t += i`, 10,000 times | 4.7 s |
| a function call, 10,000 times | 11 s |
| a method call, 10,000 times | 15 s |
| `L.append(i)`, 10,000 times | 10.5 s |
| `d[i] = i`, 5,000 times | 6 s |
| `sorted()` of 2,000 ints | 2.3 s |
| the same with `key=lambda` | 8 s |
| `map()` over 10,000 items | 43 s |
| first `import` from a 5.25" disk | about 5 s |

Next: [speed tips](#speed-tips)

---

## Speed tips {#speed-tips}

- **Calls cost.** A function call costs about four times a loop pass. In the innermost loop, write the work out rather than calling a helper.
- **Write the loop.** `map()` and `filter()` cost about ten times a plain `for` loop doing the same work.
- **Prefer built-ins over Python loops.** `sorted()`, `sum()`, `min()`, `max()`, `str.join()` and the `iigs` drawing calls run as machine code.
- **Don't grow a str in a loop.** `s += 'x'` copies `s` each time; collect pieces in a list and `''.join()` them once.
- **Disks are slow.** A 5.25" disk reads about 3 blocks (1.5 KB) a second; a 3.5" or a hard disk is faster. Import what you need once, at the start.
- **Accelerate the machine.** An accelerator card speeds Threadsnake up with everything else: see [The Machine](20-machine).

Back to [contents](#contents)

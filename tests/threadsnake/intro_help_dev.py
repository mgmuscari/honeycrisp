# help(x) prints two lines, not pydoc's page: CPython's first line, then
# the call's shape and the docstring's first line (a builtin's: its
# signature and what it does, from ROM); help() alone prints one line.
# dir() of a str or an int lists the methods and attributes Threadsnake
# has, which are fewer.
# (docs/threadsnake-deviations.md)
# iigs: Help on function area in module __main__:
# iigs: area(w, h=1, *rest, scale, **opts) -- The area of a w by h box.
# iigs: Help on function bare in module __main__:
# iigs: bare(a, /, b)
# iigs: Help on class Box in module __main__:
# iigs: Box(w, d=2) -- A box.
# iigs: Help on class Plain in module __main__:
# iigs: Plain()
# iigs: Help on method grow in module __main__:
# iigs: grow(by) -- Grow it.
# iigs: Help on built-in function len in module builtins:
# iigs: len(obj, /) -- the number of items in a container
# iigs: Help on built-in function print in module builtins:
# iigs: print(*args, sep=' ', end='\n', flush=False) -- print the values' str()s, sep between them, then end
# iigs: Help on built-in module math:
# iigs: Help on Box in module __main__ object:
# iigs: Box(w, d=2) -- A box.
# iigs: Help on int object:
# iigs: int(x=0), int(x, base=10) -- x as an int (31 bits); a str x read in base
# iigs: Help on class str in module builtins:
# iigs: str(object='') -- object as a str (its __str__), or ''
# iigs: Type help(object) for help about object, dir(object) for its names.
# iigs: ['capitalize', 'center', 'count', 'endswith', 'find', 'format', 'index', 'isalnum', 'isalpha', 'isdigit', 'islower', 'isspace', 'isupper', 'join', 'ljust', 'lower', 'lstrip', 'partition', 'replace', 'rfind', 'rindex', 'rjust', 'rpartition', 'rsplit', 'rstrip', 'split', 'splitlines', 'startswith', 'strip', 'title', 'upper', 'zfill']
# iigs: ['denominator', 'imag', 'numerator', 'real']
import math
def area(w, h=1, *rest, scale, **opts):
    "The area of a w by h box.\n\nMore."
    return w * h
def bare(a, /, b):
    pass
class Box:
    "A box."
    def __init__(self, w, d=2):
        self.w = w
    def grow(self, by):
        "Grow it."
class Plain:
    pass
b = Box(1)
help(area)
help(bare)
help(Box)
help(Plain)
help(b.grow)
help(len)
help(print)
help(math)
help(b)
help(5)
help(str)
import sys
if 'Threadsnake' in sys.version:
    help()
print([n for n in dir('') if not n.startswith('_')])
print([n for n in dir(0) if not n.startswith('_')])

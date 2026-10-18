# dir() of a module: its names, sorted, as CPython's (a built-in module's
# hidden helpers left out).
import shapes
import math
print([n for n in dir(shapes) if not n.startswith("_")])
print([n for n in dir() if not n.startswith("_")])
print('gcd' in dir(math), [n for n in dir(math) if n.startswith('<')])
print(sorted(vars(shapes)) == [n for n in dir(shapes)] or [n for n in dir(shapes) if n not in vars(shapes)])

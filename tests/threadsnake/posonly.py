# Positional-only parameters (before a lone /), as CPython 3.8+.
def f(a, /, b):
    return a + b
print(f(1, b=2))
def g(a, b, /, **kw):
    return a, b, kw
print(g(1, 2, a=3))
def k(a, b=2, /, c=3):
    return a, b, c
print(k(1), k(1, 5, c=7))
print((lambda x, /, y=1: (x, y))(4, y=2))

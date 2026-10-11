# bind toomany kwonly: CPython's TypeError text
def f(a, b=2, *, c, d=4): pass
f(1, 2, 3, c=1)

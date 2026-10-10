# kw repeated star: CPython's TypeError text
def g(*a, **k): pass
g(*[1], x=1, x=2)

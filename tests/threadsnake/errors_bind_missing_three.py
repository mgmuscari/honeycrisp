# bind missing three: CPython's TypeError text
def g(a, b, c=1, *, d): pass
g(d=1)

# Unpacking a generator with too few items: CPython's ValueError.
def g():
    yield 1

a, b, c = g()

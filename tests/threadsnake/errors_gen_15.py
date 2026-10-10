# sum over a generator with a bad item: CPython's TypeError.
def g():
    yield 1
    yield "a"

print(sum(g()))

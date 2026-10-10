# join over a generator with a non-str: CPython's TypeError (join takes
# all the items first, as CPython's does).
def g():
    yield "a"
    yield 1

print("-".join(g()))

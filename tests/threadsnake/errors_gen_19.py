# A generator that delegates to itself without end: RecursionError.
def g():
    yield from g()

print("before")
next(g())

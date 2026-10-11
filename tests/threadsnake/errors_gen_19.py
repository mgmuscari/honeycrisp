# A generator that delegates to itself without end: RecursionError.
# Its traceback has 1,000 entries (U3: RecursionError unwinds like any
# other), each a collection under torture: 88,000 frames there.
# frames: 5000
def g():
    yield from g()

print("before")
next(g())

# A generator that delegates to itself without end: RecursionError.
# Its traceback has 1,000 entries (U3: RecursionError unwinds like any
# other), each a collection under torture: 88,000 frames there at T3,
# 99,708 by T4 U6d and 100,028 at U11 (each of 3,014 collections marking
# 1,000 generator frames, a little dearer with every unit's roots): the
# budget was at its edge, so 5,500.
# frames: 5500
def g():
    yield from g()

print("before")
next(g())

# The StopIteration's value prints as str().
def g():
    return "abc"
    yield

next(g())

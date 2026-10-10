# A return value travels in the StopIteration.
def g():
    yield 1
    return 5

it = g()
print(next(it))
next(it)

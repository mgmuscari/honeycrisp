# send() to a finished generator: StopIteration.
def g():
    yield 1

it = g()
next(it)
print("before")
it.send(None)
next(it)

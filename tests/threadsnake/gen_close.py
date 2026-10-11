# close() and throw() raise into the generator: they come with exceptions (T3).
# iigs: TypeError: generator.close() comes with exceptions (Threadsnake Tier 3)
def g():
    yield 1

it = g()
next(it)
it.close()
print("closed")

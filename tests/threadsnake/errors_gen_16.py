# min of two generators compares them: CPython's TypeError.
def g():
    yield 1

print(min(g(), g()))

# Sending a value to a just-started generator: CPython's TypeError.
def g():
    yield 1

print("before")
g().send(5)

# An error inside a generator stops the program from there (#7 T2-a).
def g():
    yield 1
    1 // 0

x = g()
print(next(x))
next(x)

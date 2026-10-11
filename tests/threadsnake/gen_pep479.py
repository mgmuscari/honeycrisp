# A StopIteration raised inside a generator becomes RuntimeError
# (PEP 479), with it as the cause.
def g():
    yield 1
    next(iter([]))
    yield 2

it = g()
print(next(it))
try:
    next(it)
except RuntimeError as e:
    print(e, type(e.__cause__).__name__)
print(next(it, "done"))

def h():
    raise StopIteration(3)
    yield
try:
    list(h())
except RuntimeError as e:
    print("list:", e)

def ok():
    for x in iter([1, 2]):
        yield x
    return
print(list(ok()))
print(list(x for x in map(int, "12")))

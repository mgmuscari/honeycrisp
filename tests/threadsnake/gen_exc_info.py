# A generator keeps the exception it handles to itself across a yield
# (CPython's exc_info): the resumer's own is back while it is suspended.
def g():
    try:
        raise KeyError("in g")
    except KeyError:
        yield 1
        raise

it = g()
next(it)
try:
    raise
except RuntimeError as e:
    print("outer:", e)
try:
    next(it)
except KeyError as e:
    print("g re-raised", e)

def h():
    yield 1
    try:
        1 // 0
    except ZeroDivisionError as e:
        print(type(e.__context__).__name__)
    yield 2

x = h()
next(x)
try:
    raise ValueError
except ValueError:
    next(x)
    try:
        raise
    except ValueError:
        print("still ValueError")

def k():
    try:
        raise IndexError
    except IndexError:
        yield "handling"
        yield "still"
    yield "done"

y = k()
print(next(y))
try:
    raise TypeError
except TypeError:
    print(next(y))
    try:
        raise
    except TypeError:
        print("TypeError back")
print(next(y))

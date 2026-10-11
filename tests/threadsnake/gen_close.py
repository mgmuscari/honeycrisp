# close() raises GeneratorExit inside the generator (T3 U3): its finally
# runs; one that yields again is a RuntimeError; one that returns gives
# close() its value (3.13); a new or finished one just closes.
def g():
    try:
        yield 1
        yield 2
    finally:
        print("finally")

it = g()
print(next(it))
print(it.close())
print(next(it, "done"))
it.close()
print(g().close())

def stubborn():
    try:
        yield 1
    except GeneratorExit:
        print("ignoring")
    yield 2

s = stubborn()
next(s)
try:
    s.close()
except RuntimeError as e:
    print("RuntimeError:", e)

def ret():
    try:
        yield 1
    except GeneratorExit:
        return 42

r = ret()
next(r)
print(r.close())

def caught():
    try:
        yield 1
    except Exception:
        print("not GeneratorExit")
    finally:
        print("cleanup")

c = caught()
next(c)
c.close()
print("closed")

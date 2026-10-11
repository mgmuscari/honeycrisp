# throw() raises the exception where the generator stopped (T3 U3).
def g():
    while True:
        try:
            x = yield
            print("got", x)
        except ValueError as e:
            print("caught", e)
            yield "after"

it = g()
next(it)
it.send(1)
print(it.throw(ValueError("bad")))
print(next(it))
print(it.throw(ValueError))
try:
    it.throw(KeyError("k"))
except KeyError as e:
    print("out:", repr(e))
print(next(it, "finished"))
try:
    it.throw(IndexError)
except IndexError:
    print("finished: raised here")

def h():
    yield 1
new = h()
try:
    new.throw(TypeError("early"))
except TypeError as e:
    print("unstarted:", e)
print(next(new, "closed"))

def ret():
    try:
        yield 1
    except ValueError:
        return 5
r = ret()
next(r)
try:
    r.throw(ValueError)
except StopIteration as e:
    print("stop", e.value)

def deleg():
    try:
        yield from g()
    except KeyError:
        print("deleg caught")
        yield "d"
d = deleg()
next(d)
print(d.throw(ValueError("inner")))
print(d.throw(KeyError))
try:
    it.throw(5)
except TypeError as e:
    print(e)

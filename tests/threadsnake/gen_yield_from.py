# yield from: delegates to an iterable or a generator; sends pass through;
# its value is what the delegate returned.
def inner():
    x = yield 1
    print("inner got", x)
    yield 2
    return "inner done"

def outer():
    r = yield from inner()
    print("outer got", r)
    yield from [10, 20]
    yield from range(3)
    r2 = yield from ()
    print("empty gave", r2)
    return "outer done"

g = outer()
print(next(g))
print(g.send("hello"))
for v in g:
    print(v)

def flatten(t):
    for x in t:
        if isinstance(x, list):
            yield from flatten(x)
        else:
            yield x

print([v for v in flatten([1, [2, [3, [4]], 5]])])

def chain(*its):
    for it in its:
        yield from it

print([v for v in chain("ab", (1, 2), {"k": 0})])

def deleg():
    v = yield from outer()
    yield v

print([v for v in deleg()])

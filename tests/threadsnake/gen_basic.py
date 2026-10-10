# Generator functions: a call makes a generator; for and next() resume its
# frame where it yielded; a return (or the end) finishes it.
def count(n):
    i = 0
    while i < n:
        yield i
        i += 1

for x in count(3):
    print(x)

g = count(2)
print(next(g), next(g), next(g, "done"), next(g, "still done"))

def g2():
    yield 1
    return 5
    yield 2

for v in g2():
    print("g2", v)

def empty():
    return
    yield

print(next(empty(), "empty"))
print([x * x for x in count(5)])
print(sum([x for x in count(4)]), type(count(1)))

def pairs():
    yield 1, 2
    yield (3, 4)

for a, b in pairs():
    print(a + b)

def defaults(a, b=10, *rest, k=100, **kw):
    yield a + b
    yield len(rest)
    yield k + len(kw)

print([v for v in defaults(1)], [v for v in defaults(1, 2, 3, 4, k=0, z=1)])

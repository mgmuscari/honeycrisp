# Generators close over their scope, nest, and recurse.
def counter():
    n = 0
    def gen():
        nonlocal n
        while n < 3:
            n += 1
            yield n
    return gen

for v in counter()():
    print(v)

def tree(t):
    if isinstance(t, list):
        for sub in t:
            for leaf in tree(sub):
                yield leaf
    else:
        yield t

print([x for x in tree([1, [2, [3, 4]], [[5]], 6])])

def outer():
    xs = []
    def inner(k):
        for i in range(k):
            xs.append(i)
            yield len(xs)
    return inner, xs

f, xs = outer()
print([v for v in f(3)], xs)

def fib():
    a, b = 0, 1
    while True:
        yield a
        a, b = b, a + b

out = []
for v in fib():
    if v > 100:
        break
    out.append(v)
print(out)

def lazy():
    print("started")
    yield 1
    print("resumed")
    yield 2
    print("ending")

g = lazy()
print("made")
print(next(g))
print(next(g))
print(next(g, "end"))

# Every native consumer gives CPython's result over a generator (mailbox
# #71 C6): it hands the work to the prelude, never steps a frame natively.
def g(n=4):
    for i in range(n):
        yield i

print(list(g()), tuple(g()), sorted(g(), reverse=True))
print(sum(g()), sum(g(), 10), min(g()), max(g()), max(g(), key=lambda x: -x))
print(min(g(0), default="none"), any(g()), all(g()), any(g(0)), all(g(0)))
print(sorted(set(g())), sorted(frozenset(g())))
print(dict(zip(g(), g())))
def strs():
    yield "x"
    yield "y"
print("-".join(strs()), "".join(strs()))
l = [9]
l.extend(g(2))
l += g(2)
print(l)
s = {9}
s.update(g(3))
print(sorted(s), sorted(s.union(g(5))), sorted(s.intersection(g(2))))
print(s.issubset(g(10)), s.isdisjoint(g(2)), sorted({1, 2}.difference(g(2))))
d = {"a": 1}
d.update(zip(strs(), g()))
print(d, dict.fromkeys(strs(), 0))
a, b, c = g(3)
print(a, b, c)
first, *rest = g()
print(first, rest)
print(2 in g(), 7 in g(), 2 not in g(), 7 not in g())
print(*g(3))
print(list(enumerate(g(3))), list(enumerate(strs(), 1)))
print(list(zip(g(), strs())), list(zip(strs(), [1, 2, 3])))
print(list(zip(g(2), g(3), g(4))), list(zip()))
for x, y in zip(range(3), g()):
    print(x, y)
print(dict(enumerate(strs())))
def f(*args, **kw):
    return args, kw
print(f(*g(2)), f(0, *g(1)))

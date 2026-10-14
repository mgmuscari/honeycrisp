# T4 U11: __len__ and truth (__bool__, else __len__), __getitem__,
# __setitem__, __delitem__ and __call__; truth inside native loops.
class Box:
    def __init__(self, *xs):
        self.xs = list(xs)
    def __len__(self):
        return len(self.xs)
    def __getitem__(self, i):
        return self.xs[i]
    def __setitem__(self, i, v):
        self.xs[i] = v
    def __delitem__(self, i):
        del self.xs[i]
    def __call__(self, *a, **k):
        return ('called', a, sorted(k.items()))
b = Box(1, 2, 3)
print(len(b), b[0], b[-1], b[1:], bool(b), bool(Box()), not b, not Box())
b[0] = 10
del b[1]
print(b.xs, b(4, 5, z=6), b())
if b:
    print('b is true')
if not Box():
    print('empty is false')
print([len(x) for x in [Box(), Box(1), Box()] if x], Box(1) and 'and', Box() or 'or', (Box(1) or 'no').xs)
while Box():
    print('never')
class T:
    def __init__(self, v):
        self.v = v
    def __bool__(self):
        print('bool', self.v)
        return self.v
t1, t0 = T(True), T(False)
print(bool(t1), bool(t0), not t1, t0 or 'x', t1 and 'y', any([t0, t1]), all([t1, t0]))
print([x.v for x in filter(None, [t0, t1, t0])])
class Plain:
    pass
print(bool(Plain()), not Plain())
def t(f):
    try:
        print(f())
    except (TypeError, ValueError, IndexError, KeyError) as e:
        print(type(e).__name__, e)
class BadB:
    def __bool__(self):
        return 1
class BadL:
    def __len__(self):
        return -1
class StrL:
    def __len__(self):
        return 'x'
t(lambda: bool(BadB()))
t(lambda: not BadB())
t(lambda: len(BadL()))
t(lambda: bool(BadL()))
t(lambda: len(StrL()))
t(lambda: Plain()[0])
t(lambda: len(Plain()))
t(lambda: Plain()(1))
t(lambda: b[99])
def setp():
    p = Plain()
    p[0] = 1
t(setp)
def delp():
    p = Plain()
    del p[0]
t(delp)
# #10: a raise at a dunder's return is looked up at the op
try:
    if BadB():
        pass
    try:
        pass
    except TypeError:
        print('inner')
except TypeError:
    print('outer')
class D:
    def __init__(self):
        self.d = {}
    def __getitem__(self, k):
        return self.d[k]
    def __setitem__(self, k, v):
        self.d[k] = v
d = D()
d['a'] = 1
d['b'] = d['a'] + 1
d['a'] += 5
print(d.d, d['b'])
t(lambda: d['zz'])
class Adder:
    def __init__(self, n):
        self.n = n
    def __call__(self, x):
        return x + self.n
add3 = Adder(3)
print(add3(4), list(map(add3, [1, 2])), sorted([3, 1, 2], key=Adder(0)))
# the old sequence protocol: __getitem__ alone makes it iterable
class Seq:
    def __getitem__(self, i):
        if i >= 3:
            raise IndexError(i)
        return i * 10
print(list(Seq()), [x for x in Seq()], 20 in Seq(), 25 in Seq(), sum(Seq()))
for x in Seq():
    print(x, end=' ')
print()
it = iter(Seq())
print(next(it), next(it), next(it), next(it, 'end'))
# reversed(): __reversed__, else __len__ with __getitem__ (#45.2)
class RevMe:
    def __reversed__(self):
        return iter(['z', 'y'])
print(list(reversed(Box(1, 2, 3))), list(reversed(RevMe())), [x for x in reversed(Box('a', 'b'))])
t(lambda: reversed(Seq()))
t(lambda: reversed(Plain()))

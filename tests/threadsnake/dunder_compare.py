# T4 U8: rich comparisons at the opcode (CPython's do_richcompare order:
# a subclass's reflected method first; then a's; then b's reflected one,
# the same type included), the defaults (== is identity, != inverts a
# class's __eq__), and in / not in through __contains__.
class P:
    def __init__(self, v):
        self.v = v
    def __eq__(self, o):
        return isinstance(o, P) and self.v == o.v
    def __lt__(self, o):
        if isinstance(o, P):
            return self.v < o.v
        if isinstance(o, int):
            return self.v < o
        return NotImplemented
    def __le__(self, o):
        return self.v <= (o.v if isinstance(o, P) else o)
p1, p2, p1b = P(1), P(2), P(1)
print(p1 == p1b, p1 == p2, p1 != p1b, p1 != p2, p1 < p2, p2 < p1, p1 <= p1b)
print(p1 > p2, p2 > p1, p1 >= p2, p2 >= p1, p1 < 5, 5 > p1)
print(p1 == 1, 1 == p1, p1 != 1, None == p1)
def t(f):
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)
t(lambda: 0 < p1)
t(lambda: p1 < 'x')
t(lambda: 'x' > p1)
t(lambda: p1 > 'x')
class Q:
    pass
q = Q()
print(q == q, q != q, q == Q(), q != Q(), q == 1, 1 != q)
t(lambda: q < q)
t(lambda: q >= 1)
t(lambda: 2 <= q)
# the same class: the reflected method is tried too
class G:
    def __lt__(self, o):
        print('G.lt')
        return NotImplemented
    def __gt__(self, o):
        print('G.gt')
        return 'gt wins'
print(G() < G())
# a subclass's reflected method first (no override check for comparisons)
class Base:
    def __eq__(self, o):
        return 'Base.eq'
    def __lt__(self, o):
        return 'Base.lt'
    def __gt__(self, o):
        return 'Base.gt'
class Sub(Base):
    pass
class Sub2(Base):
    def __gt__(self, o):
        return 'Sub2.gt'
print(Base() == Sub(), Base() < Sub(), Base() < Sub2(), Sub2() < Base(), Sub() == Base())
# != falls back on __eq__, inverted, unless the class has its own __ne__
class E:
    def __eq__(self, o):
        print('E.eq')
        return 'yes' if isinstance(o, E) else NotImplemented
class N(E):
    def __ne__(self, o):
        return 'N.ne'
print(E() != E(), E() != 1, N() != E(), E() != N())
# #36.2: every dunder declines: each runs once, then the native answer
class D:
    def __eq__(self, o):
        print('eq')
        return NotImplemented
    def __add__(self, o):
        print('add')
        return NotImplemented
d = D()
print(D() == D())
print(d == d)
t(lambda: D() + 1)
# in / not in: __contains__, its result made a bool
class Box:
    def __init__(self, *items):
        self.items = items
    def __contains__(self, x):
        print('contains', x)
        return 1 if x in self.items else ''
bx = Box(1, 2)
print(1 in bx, 3 in bx, 1 not in bx, 3 not in bx)
t(lambda: 1 in Q())
t(lambda: 1 not in Q())
print(q in [1, q], 2 not in [q])
# a comparison added to a class after its instances exist
class L:
    pass
l1, l2 = L(), L()
t(lambda: l1 < l2)
L.__lt__ = lambda s, o: 'late lt'
print(l1 < l2, l2 > l1)

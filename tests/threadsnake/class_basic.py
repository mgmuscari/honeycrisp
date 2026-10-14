# T4: the class statement (U2), its namespace and class objects.
class C:
    x = 1
    y = x + 1
    total = 0
    for i in range(4):
        total += i
    del i
    if y > 1:
        big = True
    else:
        big = False
    def f(a):
        return a * 2
print(C.x, C.y, C.total, C.big)
print(C.f(21))
print(C.__name__, C.__qualname__, C.__module__)
print(C)
print(repr(C), str(C))
print(type(C))
print(type(C) is type, isinstance(C, type))
print(C.f.__qualname__)
C.z = 5
print(C.z)
del C.z
try:
    C.z
except AttributeError as e:
    print(e)
try:
    del C.nope
except AttributeError as e:
    print(e)
try:
    C.i
except AttributeError as e:
    print(e)

class D(C):
    y = 10
print(D.x, D.y, D.f(4), D.total)
print(D.__bases__, C.__bases__)
C.x = 100
print(D.x)

x = 'global'
class E:
    v = x
    x = 'class'
    w = x
    def g():
        return x
print(E.v, E.w, E.g())

def outer(n):
    class L:
        size = n
        def get():
            return n
    return L
L = outer(7)
print(L, L.__qualname__, L.size, L.get())
print(L.get.__qualname__)

class N:
    class Inner:
        k = 3
    def m():
        pass
print(N.Inner, N.Inner.k, N.Inner.__qualname__, N.m.__qualname__)

class P(object):
    pass
print(P, P.__bases__, object)

def nested():
    count = 0
    class K:
        nonlocal_seen = count
    return K.nonlocal_seen
print(nested())

class R:
    n = 3
    sq = [i * i for i in range(n)]
print(R.sq)

# T4 U3: instances, methods, __init__.
class P:
    count = 0
    def __init__(self, x, y=0):
        self.x = x
        self.y = y
        P.count += 1
    def norm1(self):
        return abs(self.x) + abs(self.y)
    def move(self, dx, dy=0):
        self.x += dx
        self.y += dy
        return self
p = P(3, -4)
print(p.x, p.y, p.norm1(), P.count)
p.move(1).move(1, dy=1)
print(p.x, p.y)
q = P(1)
print(q.y, P.count, q.count)
q.count = 10
print(q.count, P.count, p.count)
m = p.norm1
print(m(), m.__name__, m.__self__ is p, m.__func__ is P.norm1)
print(type(p) is P, type(p).__name__, p.__class__ is P)
print(P.norm1(q))
try:
    p.z
except AttributeError as e:
    print(e)
try:
    del p.z
except AttributeError as e:
    print(e)
p.z = 5
del p.z
print(p.__dict__)
class E:
    pass
e = E()
print(e.__dict__, type(e).__name__)
try:
    E(1)
except TypeError as e2:
    print(e2)
class R:
    def __init__(self):
        return 1
try:
    R()
except TypeError as e3:
    print(e3)
try:
    P()
except TypeError as e4:
    print(e4)
try:
    p.move()
except TypeError as e5:
    print(e5)
o = object()
print(type(o), o.__class__)
try:
    o.x = 1
except AttributeError as e6:
    print(e6)
class Q(P):
    def norm1(self):
        return 100
print(Q(1, 1).norm1(), Q(2).x)
def make(n):
    return [P(i) for i in range(n)]
print([v.x for v in make(4)])
print(len(make(40)))
def chain(n):
    t = None
    for i in range(n):
        t = Node(i, t)
    return t
class Node:
    def __init__(self, v, nxt):
        self.v = v
        self.nxt = nxt
    def total(self):
        s = 0
        n = self
        while n is not None:
            s += n.v
            n = n.nxt
        return s
print(chain(100).total())
class Deep:
    def __init__(self, n):
        self.kid = Deep(n - 1) if n else None
d = Deep(60)
print(d.kid.kid is not None)

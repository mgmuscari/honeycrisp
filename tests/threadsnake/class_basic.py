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

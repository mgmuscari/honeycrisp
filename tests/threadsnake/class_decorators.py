# T4 U6: staticmethod, classmethod and property (getter, setter, deleter),
# class decorators; getattr/hasattr/setattr/delattr through a property.
class C:
    count = 0
    def __init__(self, x):
        self._x = x
        C.count += 1
    @staticmethod
    def twice(n):
        return n * 2
    @classmethod
    def make(cls, x):
        return cls(x)
    @classmethod
    def how_many(cls):
        return cls.__name__ + ':' + str(cls.count)
    @property
    def x(self):
        "the x"
        return self._x
    @x.setter
    def x(self, v):
        if v < 0:
            raise ValueError('negative')
        self._x = v
    @x.deleter
    def x(self):
        print('deleting')
        del self._x
c = C(3)
print(C.twice(4), c.twice(5), C.make(7).x, c.make(8).x, C.how_many(), c.how_many())
print(c.x)
c.x = 10
print(c.x, c._x)
try:
    c.x = -1
except ValueError as e:
    print('ValueError', e)
del c.x
print(hasattr(c, '_x'))
try:
    c.x
except AttributeError as e:
    print('AttributeError', e)
print(type(C.__dict__['x']).__name__ if False else 'p', C.x.__doc__, C.x.fget.__name__, C.x.fset is not None)
class D(C):
    @classmethod
    def how_many(cls):
        return 'D says ' + super().how_many()
print(D.make(1).x, D.how_many(), type(D.make(2)).__name__)
class RO:
    @property
    def v(self):
        return 5
r = RO()
try:
    r.v = 1
except AttributeError as e:
    print('AttributeError', e)
try:
    del r.v
except AttributeError as e:
    print('AttributeError', e)
r.__dict__['v'] = 99
print(r.v)
class Lazy:
    def __init__(self):
        self.calls = 0
    @property
    def boom(self):
        self.calls += 1
        raise ValueError('boom')
    @property
    def gone(self):
        self.calls += 1
        raise AttributeError('gone')
z = Lazy()
for t in [lambda: hasattr(z, 'boom'), lambda: getattr(z, 'boom', 'd'), lambda: getattr(z, 'boom'),
          lambda: hasattr(z, 'gone'), lambda: getattr(z, 'gone', 'd'), lambda: getattr(z, 'nope', 'd')]:
    try:
        print(t())
    except ValueError as e:
        print('ValueError', e)
print(z.calls)
setattr(c, 'x', 42)
print(getattr(c, 'x'), c._x)
delattr(c, 'x')
print(hasattr(c, '_x'))
def register(cls):
    cls.tag = 'registered'
    return cls
def twice(cls):
    cls.n = getattr(cls, 'n', 0) + 2
    return cls
@register
@twice
class K:
    pass
print(K.tag, K.n, K.__name__)
sm = staticmethod(len)
cm = classmethod(lambda cls: cls.__name__)
class W:
    f = sm
    g = cm
print(W.f('abc'), W().f('ab'), W.g(), W().g())
class A:
    def m(*args):
        return super().__repr__
try:
    A().m()
except RuntimeError as e:
    print('RuntimeError', e)
class P:
    def m(self):
        return 'P'
class Q(P):
    def m(self):
        f = lambda: self
        return 'Q' + super().m() + str(f() is self)
print(Q().m())
print(hasattr(c, 'never_a_name_anywhere'), getattr(c, 'never_a_name_anywhere_2', 0))
class Late:
    pass
late = Late()
late.p = 'own'
print(late.p)
Late.p = property(lambda self: 'property wins')
print(late.p)
del Late.p
print(late.p)
class Sub(Late):
    pass
s2 = Sub()
s2.q = 'mine'
setattr(Late, 'q', property(lambda self: 'base property'))
print(s2.q)
delattr(Late, 'q')
print(s2.q)
# property() by keyword (#29.2)
class PK:
    def __init__(self):
        self._v = 1
    def g(self):
        return self._v
    def s(self, v):
        self._v = v
    x = property(g, s, doc='d')
    y = property(fget=g)
    z = property(doc='only', fset=s, fget=g)
pk = PK()
pk.x = 5
print(pk.x, PK.x.__doc__, pk.y, PK.y.fset, PK.z.__doc__)
pk.z = 9
print(pk.z, PK.z.fset is PK.s, PK.z.fdel)
for bad in [lambda: property(x=1), lambda: property(1, fget=2), lambda: property(1, 2, fset=3),
            lambda: property(1, 2, 3, 4, 5), lambda: property(1, 2, 3, 4, fdel=5)]:
    try:
        bad()
    except TypeError as e:
        print('TypeError', e)
# a class attribute written in a loop beside a property; then the property
# replaced by a plain value, and a plain value by a property (#29.1)
class Cnt:
    n = 0
    @property
    def p(self):
        return 'p' + str(Cnt.n)
cn = Cnt()
for i in range(3):
    Cnt.n += 1
    print(cn.p, end=' ')
Cnt.p = 'plain'
print(cn.p)
cn.p = 'own'
print(cn.p)
Cnt.p = property(lambda self: 'again')
print(cn.p)
Cnt.__doc__ = 'doc'
print(cn.p, Cnt.__doc__)

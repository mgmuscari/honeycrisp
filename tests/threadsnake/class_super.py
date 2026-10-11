# T4 U5: super(), zero-argument (the __class__ cell) and two-argument;
# a cooperative diamond's __init__ chain; object.__init__; the errors.
class A:
    def __init__(self):
        print('A init')
    def who(self): return 'A'
class B(A):
    def __init__(self):
        print('B init'); super().__init__()
    def who(self): return 'B' + super().who()
class C(A):
    def __init__(self):
        print('C init'); super().__init__()
    def who(self): return 'C' + super().who()
class D(B, C):
    def __init__(self):
        print('D init'); super().__init__()
    def who(self): return 'D' + super().who()
d = D(); print(d.who(), super(B, d).who(), super(D, d).who())
def f(): return super()
for t in [lambda: f(), lambda: super(), lambda: super(1, d), lambda: super(A, 3), lambda: super(D, A()).who, lambda: super(A, d).nope,
          lambda: object.__init__(d, 1), lambda: super(A, d).__init__(1), lambda: print(super(A, d)), lambda: object.__init__(d)]:
    try: print(t())
    except Exception as e: print(type(e).__name__, e)
class E:
    def m(self): return __class__
print(E().m())
class F:
    def g(self):
        s = super()
        return type(s).__name__
print(F().g())
def h(x):
    return super()
try:
    h(1)
except RuntimeError as e:
    print(type(e).__name__, e)
class Base:
    def __init__(self, n):
        self.n = n
    def show(self):
        return 'Base' + str(self.n)
class Kid(Base):
    def __init__(self, n, m):
        super().__init__(n)
        self.m = m
    def show(self):
        def inner():
            return __class__.__name__
        return super().show() + '/' + inner() + str(self.m)
k = Kid(1, 2)
print(k.show(), k.n, k.m)
class Deep(Kid):
    def show(self):
        return 'Deep:' + super().show()
print(Deep(3, 4).show(), Deep.__mro__[1].__name__)
def outer():
    class Local(Base):
        def show(self):
            return 'L' + super().show()
    return Local(5)
print(outer().show())
print(super(Kid, k).show(), type(super(Kid, k)) is super, isinstance(super(Kid, k), super))
class G:
    def g(self):
        super_ = super
        return super_().__init__()
print(G().g())
# super(T, cls): a class as the second argument binds only classmethods (#30.1)
class SA:
    def f(self):
        return 'A.f'
    @classmethod
    def cm(cls):
        return 'cm ' + cls.__name__
    @staticmethod
    def sm():
        return 'sm'
class SB(SA):
    def f(self):
        return 'B.f'
    @classmethod
    def make(cls):
        return super(SB, cls).cm() + ' ' + super().cm()
class SC(SB):
    pass
sc = SC()
print(super(SB, SC).f(sc), super(SB, SC).cm(), super(SB, SC).sm(), SC.make())
print(super(SB, SC).f is SA.f, super(SB, sc).f is SA.f)
# zero-argument super() checks its first argument as super(C, x) does (#30.2)
class SD(SA):
    def gen(self):
        return list(super().f() for _ in range(1))
    def nest(self):
        def inner(o):
            return super().f()
        return inner(5)
for t in [lambda: SD().gen(), lambda: SD().nest()]:
    try:
        print(t())
    except TypeError as e:
        print('TypeError', e)

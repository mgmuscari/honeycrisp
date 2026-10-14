# T4 U4: C3 linearization (MRO) on a diamond, isinstance and issubclass
# across it, the builtin hierarchy as data, and type(name, bases, dict).
class A:
    def who(self):
        return 'A'
    def only_a(self):
        return 'only A'
class B(A):
    def who(self):
        return 'B'
class C(A):
    def who(self):
        return 'C'
    def only_c(self):
        return 'only C'
class D(B, C):
    pass
print([k.__name__ for k in D.__mro__])
print([k.__name__ for k in D.mro()])
d = D()
print(d.who(), d.only_c(), d.only_a())
print(isinstance(d, A), isinstance(d, C), isinstance(d, (int, B)), isinstance(A(), D))
print(issubclass(D, A), issubclass(D, (int, C)), issubclass(A, D), issubclass(D, object))
print(issubclass(bool, int), issubclass(int, object), isinstance(True, int), isinstance(3, object))
print(issubclass(ValueError, Exception), issubclass(D, D))
class X: pass
class Y: pass
class Z(X, Y): pass
class W(Y, X): pass
try:
    class Bad(Z, W):
        pass
except TypeError as e:
    print(e)
class O1: pass
class O2: pass
class O3: pass
class K1(O1, O2): pass
class K2(O2, O3): pass
class K3(K1, K2): pass
print([k.__name__ for k in K3.__mro__])
try:
    class Dup(A, A):
        pass
except TypeError as e:
    print(e)
try:
    issubclass(3, int)
except TypeError as e:
    print(e)
try:
    isinstance(3, 4)
except TypeError as e:
    print(e)
T = type('T', (A,), {'k': 7, 'who': lambda self: 'T'})
print(T.__name__, T.k, T().who(), T().only_a(), [k.__name__ for k in T.__mro__])
print(type(T), type(d) is D, type(3), type(type))
print(D.__bases__ == (B, C))

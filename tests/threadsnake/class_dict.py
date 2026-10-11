# T4 U6d: C.__dict__ (a snapshot: class_dict_snapshot.py) and vars() (#31.2);
# a property's name in its messages (#33.1); super().__class__ (#33.2).
class A:
    x = 1
    def f(self):
        return 2
class B(A):
    y = 3
print('x' in A.__dict__, 'x' in B.__dict__, B.__dict__['y'], A.__dict__['f'] is A.f)
print(sorted(k for k in B.__dict__ if not k.startswith('__')), len(A.__dict__) > 2)
b = B()
b.z = 4
print(vars(b), vars(b) is b.__dict__, vars(B)['y'], vars(A)['x'])
for bad in [lambda: vars(5), lambda: vars(1, 2), lambda: vars('s')]:
    try:
        bad()
    except TypeError as e:
        print('TypeError', e)
class C:
    x = property(lambda s: 1)
    y = x
    def g(self):
        return 2
    z = property(g)
    w = property()
    @property
    def v(self):
        return 5
    @v.setter
    def v(self, val):
        pass
C.late = property(lambda s: 3)
def nm(self):
    return 4
C.named = property(nm)
C.none = property()
o = C()
for n in ['x', 'y', 'z', 'w', 'v', 'late', 'named', 'none']:
    try:
        setattr(o, n, 1)
        print(n, 'set')
    except AttributeError as e:
        print(e)
    try:
        delattr(o, n)
    except AttributeError as e:
        print(e)
for n in ['w', 'none']:
    try:
        getattr(o, n)
    except AttributeError as e:
        print(e)
class S(A):
    def m(self):
        return super().__class__ is super, super().__class__.__name__
print(S().m(), super(S, S()).__class__ is super)
try:
    super(S, S()).nope
except AttributeError as e:
    print(e)
# several property names along an MRO (CL_HASP's bits): each still wins
# over the instance's own dict, and a plain name still reads its own
class M:
    @property
    def a(self):
        return 'pa'
    @property
    def b(self):
        return 'pb'
m = M()
m.__dict__['a'] = 'own'
m.c = 'c'
print(m.a, m.b, m.c)
class M2(M):
    @property
    def c(self):
        return 'pc'
m2 = M2()
m2.__dict__['c'] = 'own'
m2.d = 'd'
print(m2.a, m2.c, m2.d, vars(m2))

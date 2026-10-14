# T4 U7: the arithmetic dunders at the opcode (one frame each), with
# NotImplemented, the reflected methods, the subclass rule, the augmented
# forms and the unary ones; native operands' own messages when all decline.
class V:
    def __init__(self, x):
        self.x = x
    def __add__(self, o):
        if isinstance(o, V):
            return V(self.x + o.x)
        if isinstance(o, int):
            return V(self.x + o)
        return NotImplemented
    def __radd__(self, o):
        return V(o + self.x) if isinstance(o, int) else NotImplemented
    def __sub__(self, o):
        return V(self.x - (o.x if isinstance(o, V) else o))
    def __rsub__(self, o):
        return V(o - self.x)
    def __mul__(self, o):
        return V(self.x * o)
    def __rmul__(self, o):
        return V(o * self.x * 10)
    def __floordiv__(self, o):
        return ('fd', self.x, o)
    def __rfloordiv__(self, o):
        return ('rfd', o, self.x)
    def __mod__(self, o):
        return ('mod', o)
    def __rmod__(self, o):
        return ('rmod', o)
    def __pow__(self, o):
        return ('pow', o)
    def __rpow__(self, o):
        return ('rpow', o)
    def __lshift__(self, o):
        return ('lsh', o)
    def __rlshift__(self, o):
        return ('rlsh', o)
    def __rshift__(self, o):
        return ('rsh', o)
    def __rrshift__(self, o):
        return ('rrsh', o)
    def __and__(self, o):
        return ('and', o)
    def __rand__(self, o):
        return ('rand', o)
    def __xor__(self, o):
        return ('xor', o)
    def __rxor__(self, o):
        return ('rxor', o)
    def __or__(self, o):
        return ('or', o)
    def __ror__(self, o):
        return ('ror', o)
    def __neg__(self):
        return V(-self.x)
    def __pos__(self):
        return ('pos', self.x)
    def __invert__(self):
        return ('inv', self.x)
a, b = V(2), V(5)
print((a + b).x, (a + 1).x, (1 + a).x, (b - a).x, (10 - a).x, (a * 3).x, (3 * a).x)
print(a // 7, 7 // a, a % 1, 1 % a, a ** 2, 2 ** a, a << 1, 1 << a, a >> 1, 1 >> a)
print(a & 1, 1 & a, a ^ 1, 1 ^ a, a | 1, 1 | a, (-a).x, +a, ~a)
def t(f):
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)
t(lambda: a + 'x')
t(lambda: 'x' + a)
t(lambda: [1] + a)
t(lambda: (1,) + a)
t(lambda: a + None)
class W:
    pass
w = W()
t(lambda: w + 1)
t(lambda: 1 + w)
t(lambda: w + w)
t(lambda: w * [1])
t(lambda: [1] * w)
t(lambda: w ** 2)
t(lambda: -w)
t(lambda: ~w)
t(lambda: +w)
t(lambda: a + w)
t(lambda: w + a)
# the subclass's reflected method first, when it overrides
class Base:
    def __add__(self, o):
        return 'Base.add'
    def __radd__(self, o):
        return 'Base.radd'
class Sub(Base):
    def __radd__(self, o):
        return 'Sub.radd'
class Same(Base):
    pass
class Declines(Base):
    def __radd__(self, o):
        return NotImplemented
print(Base() + Sub(), Sub() + Base(), Base() + Same(), Same() + Base(), Base() + Declines())
class Other:
    def __radd__(self, o):
        return 'Other.radd'
print(Base() + Other(), 1 + Other())
class NoFwd:
    def __add__(self, o):
        return NotImplemented
print(NoFwd() + Other())
t(lambda: NoFwd() + NoFwd())
# augmented: __iadd__ first, then the plain ones
class Acc:
    def __init__(self):
        self.items = []
    def __iadd__(self, o):
        self.items.append(o)
        return self
    def __add__(self, o):
        return 'plain add'
acc = Acc()
acc += 1
acc += 2
print(acc.items, acc + 3)
class IDecl:
    def __iadd__(self, o):
        return NotImplemented
    def __add__(self, o):
        return ('add', o)
i = IDecl()
i += 4
print(i)
v = V(1)
v += 1
v -= 5
v *= 2
print(v.x)
n = 3
n += V(4)
print(n.x)
def aug(o, k):
    try:
        o **= k
        return o
    except TypeError as e:
        return 'TypeError ' + str(e)
print(aug(W(), 2), aug(2, W()))
# NotImplemented itself
print(NotImplemented, repr(NotImplemented), type(NotImplemented).__name__)
print(NotImplemented is NotImplemented, [NotImplemented])
# a dunder added to the class after its instances exist, and taken away
class L:
    pass
l = L()
t(lambda: l + 1)
L.__add__ = lambda self, o: ('late', o)
L.__radd__ = lambda self, o: ('rlate', o)
print(l + 1, 1 + l)
del L.__add__
t(lambda: l + 1)
print(1 + l)

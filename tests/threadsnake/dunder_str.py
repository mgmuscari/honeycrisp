# T4 U9: __str__ and __repr__ in str(), repr(), print and nested str();
# a container holding instances printed through the prelude (#5.1, #5.2);
# print builds all it prints first, so nothing shows before a frame.
class A:
    def __repr__(self):
        return 'A'
class S:
    def __init__(self, v):
        self.v = v
    def __str__(self):
        return 'S(' + str(self.v) + ')'
    def __repr__(self):
        return 'S!' + repr(self.v)
class R:
    def __repr__(self):
        try:
            int('x')
        except ValueError:
            return 'caught'
class Plain:
    pass
a, s = A(), S(1)
print(a, s, str(a), str(s), repr(a), repr(s))
print(str([A(), 1]), [s, (s,), {s: s}], (A(),), {1: A()}, {A()}, set(), [])
print(str(S(S(2))), repr(S([S(3)])), S('x'), [S('x')])
print(R(), [R()])
print('ab', [1, 2], s, sep='-', end='!\n')
pl = Plain()
print(type(str(pl)).__name__, str(pl) == repr(pl), str(pl).startswith('<__main__.Plain object at 0x'))
l = [A()]
l.append(l)
print(l)
d = {'k': A()}
d['self'] = d
print(d)
class Bad:
    def __str__(self):
        return 5
class BadR:
    def __repr__(self):
        return None
def t(f):
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)
t(lambda: str(Bad()))
t(lambda: repr(BadR()))
t(lambda: str(BadR()))
t(lambda: [BadR()])
class Count:
    n = 0
    def __repr__(self):
        Count.n += 1
        return 'C' + str(Count.n)
print('first', [Count(), Count()], 'last')
print(Count.n)
print(str({'a': [A(), (A(), {A()})]}), {}.keys(), {1: A()}.values(), {A(): 2}.items())
class Late:
    pass
lt = Late()
Late.__repr__ = lambda self: 'late repr'
print(lt, [lt])
print('x' * 3, 'y', sep='')
# a failure part-way writes what CPython wrote before it
class Boom:
    def __str__(self):
        raise ValueError('boom')
try:
    print('before', [A()], Boom(), 'after')
except ValueError as e:
    print('|', e)
try:
    print('n', 1, [1, [2]], Boom())
except ValueError as e:
    print('|', e)
# object's own __eq__, __ne__, __repr__ and __str__, through super() and
# object.X (#40.2, #36.3)
class O:
    def __init__(self, k):
        self.k = k
    def __eq__(self, o):
        return isinstance(o, O) and self.k == o.k
    def __repr__(self):
        return 'O' + str(self.k)
    def ne(self, o):
        return super().__ne__(o)
    def eq(self, o):
        return super().__eq__(o)
    def plain(self):
        return super().__repr__().startswith('<__main__.O object at 0x')
    def s(self):
        return super().__str__()
o1, o2, o3 = O(1), O(1), O(2)
print(o1.ne(o2), o1.ne(o3), o1.ne(5), o1.eq(o1), o1.eq(o2), o1.plain(), o1.s())
print(object.__eq__(o1, o1), object.__eq__(o1, o2), object.__ne__(o1, o2), object.__ne__(o1, o3))
print(object.__repr__(o1).startswith('<__main__.O object at 0x'), object.__str__(o1), object.__ne__(o1, 'x'))

# U15: exceptions are classes (mailbox #5.3, #19, #8.4)
class E(ValueError): pass
print(E('x').args, str(E('x')), repr(E('x')), E.__mro__)
print(E().args, E(1, 2).args, str(E(1, 2)), str(E()) == '')

class F(Exception):
    def __init__(self, a, b=2):
        super().__init__(a)
        self.b = b
f = F(1, b=3)
print(f.args, f.b, repr(f), str(f), f.__dict__)

class G(Exception):
    def __init__(self, a, b):
        self.a = a
g = G(1, 2)
print(g.args, repr(g), g.a)
print(G(1, b=2).args)

try:
    raise E('bad')
except ValueError as e:
    print('caught', type(e).__name__, e, isinstance(e, E), e.__class__ is E)
try:
    raise E
except (KeyError, E) as e:
    print('class raised', repr(e), e.args)
try:
    raise F('x', 9)
except E:
    print('wrong')
except Exception as e:
    print('F caught', e.b)

class H(Exception):
    def __str__(self):
        return 'H!' + super().__str__()
print(str(H(1)), H(2), repr(H(3)), [H(4)])
class R(Exception):
    def __repr__(self):
        return 'R!'
print(str(R(1)), R(2), repr(R(3)), [R(4)])

e = ValueError('v')
e.x = 5
print(e.x, e.__dict__)

class S(StopIteration): pass
class It:
    def __iter__(self):
        return self
    def __next__(self):
        raise S
for i in It():
    print('never')
print('loop ended', list(It()))
def gen():
    yield 1
    raise S
try:
    list(gen())
except RuntimeError as r:
    print('RT', r, type(r.__cause__).__name__)

class K(KeyError): pass
try:
    raise K('k')
except LookupError as e:
    print(str(e), repr(e))

class M:
    def hi(self):
        return 'hi ' + str(self.args)
class EM(M, IndexError): pass
print(EM.__mro__, EM(3).hi(), issubclass(EM, LookupError), issubclass(EM, M))
print(issubclass(E, Exception), issubclass(E, KeyError), isinstance(E('q'), BaseException))

class NoKw(Exception): pass
try:
    NoKw(1, b=2)
except TypeError as t:
    print(t)
class P:
    pass
try:
    try:
        raise E('p')
    except P:
        pass
except TypeError as t:
    print(t)
try:
    raise P
except TypeError as t:
    print(t)

def outer():
    class Inner(E):
        pass
    raise Inner('deep')
outer()

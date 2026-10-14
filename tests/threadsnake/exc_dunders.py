# U15b (#56): an exception of a class's own is an instance: its dunders run
# wherever an instance's do, and raise C runs C's own __init__.
class P(Exception):
    def __init__(self, x):
        super().__init__(x)
        self.x = x
    def __eq__(self, o):
        print('eq', self.x)
        return isinstance(o, P) and self.x == o.x
    def __hash__(self):
        return hash(self.x)
    def __lt__(self, o):
        return self.x < o.x
    def __add__(self, o):
        return P(self.x + o)
    def __radd__(self, o):
        return P(o + self.x)
    def __neg__(self):
        return P(-self.x)
    def __len__(self):
        return self.x
    def __bool__(self):
        return self.x > 1
    def __iter__(self):
        return iter(range(self.x))
    def __getitem__(self, i):
        return i * self.x
    def __call__(self, y):
        return self.x * y
    def __contains__(self, y):
        return y == 7
print(P(1) == P(1), P(1) != P(2), P(2) in [P(1), P(2)])
d = {P(1): 'one'}
print(d[P(1)], P(3) in {P(3)}, len({P(4), P(4)}))
print(sorted([P(3), P(1), P(2)])[0].x, (P(1) + 2).x, (2 + P(1)).x, (-P(5)).x)
print(len(P(3)), bool(P(1)), bool(P(2)), list(P(3)), P(3)[2], P(3)(4), 7 in P(1), 8 in P(1))
if P(2):
    print('truthy')
for i in P(2):
    print('it', i)
a, b = P(2)
print(a, b, max(P(1), P(3)).x, min([P(5), P(4)]).x)
print(callable(P(1)), callable(ValueError(1)), list(reversed(P(3))), P(1) < P(2), [P(1)], hash(P(5)) == hash(5))
print(hasattr(P(1), 'x'), hasattr(P(1), 'args'), hasattr(P(1), 'nope'), getattr(P(1), 'nope', 'd'), vars(P(1)))
v = ValueError('v')
print(v == v, v == ValueError('v'), len({v, v}), bool(v), vars(v))

class Q(Exception):
    def __init__(self):
        super().__init__('made by raise Q')
        print('Q init')
try:
    raise Q
except Q as q:
    print('caught', q)
class C(Exception):
    def __init__(self, *a):
        super().__init__('cause', *a)
try:
    raise Q from C
except Q as q:
    print('cause', repr(q.__cause__), q.__suppress_context__)
class Bad(Exception):
    def __init__(self):
        raise KeyError('in init')
try:
    raise Bad
except KeyError as k:
    print('init raised', k)
def g():
    yield 1
    raise Q
try:
    list(g())
except Q as q:
    print('from a generator', q)
raise Q

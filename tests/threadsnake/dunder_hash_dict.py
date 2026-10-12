# T4 U14: __hash__ and __eq__ in dicts and sets. hash() calls __hash__ (an
# int, -1 becomes -2); __eq__ without __hash__ is unhashable; a lookup
# calls __hash__ once and __eq__ only on keys whose hash is equal, after
# identity, as CPython's lookdict (#50.3, #50.4).
class P:
    def __init__(s, x, y):
        s.x = x
        s.y = y
    def __hash__(s):
        print('hash', s.x, s.y)
        return hash((s.x, s.y))
    def __eq__(s, o):
        print('eq', s.x, s.y)
        return isinstance(o, P) and (s.x, s.y) == (o.x, o.y)
    def __repr__(s):
        return 'P(%d, %d)' % (s.x, s.y)
print(hash(P(1, 2)) == hash((1, 2)))
d = {}
d[P(1, 2)] = 'a'
d[P(1, 2)] = 'b'
print(len(d), d[P(1, 2)])
print(P(1, 2) in d, P(2, 1) in d, P(3, 3) not in d)
print(d.get(P(1, 2)), d.get(P(9, 9), 'none'), d.setdefault(P(4, 4), 'c'), d.setdefault(P(4, 4), 'd'))
print(d.pop(P(4, 4)), d.pop(P(5, 5), 'gone'), len(d))
del d[P(1, 2)]
print(len(d))
try:
    del d[P(1, 2)]
except KeyError:
    print('KeyError')
print({}.pop(P(7, 7), 'empty: no hash'))
s = set()
s.add(P(1, 1))
s.add(P(1, 1))
print(len(s), P(1, 1) in s)
s.discard(P(1, 1))
s.discard(P(1, 1))
try:
    s.remove(P(1, 1))
except KeyError:
    print('KeyError')
class E:
    def __eq__(s, o):
        return True
for f in [lambda: hash(E()), lambda: {}.get(E()), lambda: set().add(E())]:
    try:
        f()
    except TypeError as e:
        print('TypeError', e)
print(E.__hash__ is None, 'x' in {'x': 1})
class F(E):
    def __hash__(s):
        return 5
f5 = {}
f5[F()] = 1
print(hash(F()), F() in {5: 1}, 5 in f5)
class G:
    def __hash__(s):
        return -1
print(hash(G()))
class H:
    def __hash__(s):
        return 'no'
try:
    hash(H())
except TypeError as e:
    print('TypeError', e)
class O:
    pass
o = O()
print(hash(o) == object.__hash__(o), {o: 1}[o])
class R(P):
    __hash__ = object.__hash__
r = R(1, 1)
print({r: 2}[r])
print(hash((P(1, 2), 0)) == hash(((1, 2), 0)))
# #50.4: equal hashes, a printing __eq__: calls as CPython's
class C:
    def __init__(s, v):
        s.v = v
    def __hash__(s):
        return 7
    def __eq__(s, o):
        print('C eq', s.v, o.v)
        return s.v == o.v
t = {}
t[C(0)] = 0
t[C(1)] = 1
t[C(2)] = 2
print(C(1) in t, t[C(2)])
# #8.5: an __eq__ that inserts 50 keys into the dict being probed
class M:
    def __init__(s, v):
        s.v = v
    def __hash__(s):
        return 3
    def __eq__(s, o):
        if s.v == 0 and len(big) < 50:
            for i in range(100, 150):
                big[i] = i
        print('M eq', s.v, o.v, len(big))
        return s.v == o.v
big = {}
big[M(0)] = 'zero'
big[M(1)] = 'one'
print(big[M(1)], len(big))

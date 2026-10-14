# T4 U14b: __hash__ and __eq__ wherever a dict or set takes keys:
# displays, comprehensions, dict()/set()/frozenset(), fromkeys, update,
# copy, the set methods and operators, dict and set ==. __hash__ is called
# where CPython calls it (not where it reuses a stored hash), __eq__ only
# on equal hashes (#8 Root 2, #7.2).
class P:
    def __init__(s, x, y=0):
        s.x = x
        s.y = y
    def __hash__(s):
        print('h', s.x)
        return s.x % 4
    def __eq__(s, o):
        print('e', s.x, o.x)
        return isinstance(o, P) and (s.x, s.y) == (o.x, o.y)
    def __repr__(s):
        return 'P' + str(s.x)
print('display')
d = {P(1): 'a', P(5): 'b', P(1): 'c'}
print(d)
s = {P(2), P(6), P(2)}
print(s, len(s))
print('comprehension')
print({p: p.x for p in [P(3), P(7), P(3)]})
print({p for p in [P(3), P(7), P(3)]})
print('constructors')
print(dict([(P(1), 1), (P(5), 2)]), dict(d), set([P(4), P(8)]), frozenset(s))
print(dict.fromkeys([P(9), P(9)], 0), dict.fromkeys(s))
print('update copy')
e = {P(0): 0}
e.update(d)
e.update([(P(5), 'x')])
e.update({P(12): 'y'})
print(e, e.copy())
print('set methods')
a = {P(1), P(2), P(3)}
b = {P(2), P(3), P(4)}
print(a.union(b), a.intersection(b), a.difference(b), a.symmetric_difference(b))
print(a.union([P(5)]), a.intersection([P(2), P(9)]), a.difference([P(1)]))
print(a.issubset(b), a.issubset([P(1), P(2), P(3), P(4)]), a.issuperset([P(1)]), a.isdisjoint(b), a.isdisjoint([P(7)]))
print('operators')
print(a | b, a & b, a - b, a ^ b)
print(a <= b, a < a | b, a >= {P(1)}, a > a, a == {P(3), P(2), P(1)}, a != b)
c = set(a)
c |= b
c -= {P(4)}
c &= {P(1), P(2), P(9)}
c ^= {P(2), P(10)}
print(c)
f = set(a)
f.update([P(8)], b)
f.difference_update([P(8)])
f.intersection_update(b, {P(2), P(3)})
f.symmetric_difference_update([P(3), P(11)])
print(f)
print('dict ==')
print({P(1): 1, P(2): 2} == {P(2): 2, P(1): 1}, {P(1): 1} == {P(1): 2})
print('#8 Root 2')
class Q:
    def __init__(s, x, y):
        s.x = x
        s.y = y
    def __eq__(s, o):
        return isinstance(o, Q) and (s.x, s.y) == (o.x, o.y)
    def __hash__(s):
        return hash((s.x, s.y))
print({Q(1, 2)} | {Q(1, 2)} == {Q(1, 2)}, len({Q(1, 2)} | {Q(1, 2)}))
t = {}
t[(Q(1, 2), 0)] = 'v'
print(t[(Q(1, 2), 0)], hash((Q(1, 2),)) == hash(((1, 2),)))
print('views, |, copies')
v = {P(1): 'one', P(2): 'two'}
print(P(1) in v.keys(), P(3) in v.keys(), (P(1), 'one') in v.items(), (P(1), 'x') in v.items(), 'two' in v.values())
w = {P(5): 'five'}
print(v | w, len(v))
v |= w
print(v)
del v[P(1)]
print(v.copy(), dict(v))
z = frozenset([P(1), P(2)])
print(z | {P(3)}, z & {P(2)}, type(z - {P(1)}).__name__, z.union([P(5)]), {P(1)} <= z)
l = [P(2), P(1)]
list.sort(l, key=lambda p: p.x)
print(sorted(set([P(3), P(1)]), key=lambda p: p.x), l)

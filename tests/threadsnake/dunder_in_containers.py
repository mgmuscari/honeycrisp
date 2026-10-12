# T4 U12: path 2 for comparisons: ==, !=, <..., in, list.index/count/remove
# and dict == over containers holding instances, each __eq__ called as often
# as CPython calls it (#5.1, #36.2, #41).
class P:
    def __init__(self, v):
        self.v = v
    def __eq__(self, o):
        return isinstance(o, P) and self.v == o.v
    def __repr__(self):
        return 'P' + str(self.v)
print([P(1)], [P(1)] == [P(1)], [P(1)] != [P(2)], (P(1), 2) == (P(1), 2), [P(1)] == (P(1),))
print(P(1) in [P(0), P(1)], P(5) in [P(0)], P(1) not in [P(1)], [P(0), P(1)].index(P(1)))
print([P(1), P(2), P(1)].count(P(1)), {'a': P(1)} == {'a': P(1)}, {'a': P(1)} == {'a': P(2)})
l = [P(1), P(2), P(3)]
l.remove(P(2))
print(l, [[P(1)]] == [[P(1)]], [1, [P(2)]] == [1, [P(2)]])
class A:
    n = 0
    def __eq__(self, o):
        A.n += 1
        print('eq', A.n)
        return True
a1, a2 = A(), A()
print([a1] == [a2])
print(a1 in [a2])
print([1, [a2]].index([a1]))
print([a1, a2].count(a1))
print([a1] != [a2])
class N:
    def __eq__(self, o):
        print('neq')
        return NotImplemented
n1 = N()
print([n1] == [n1], [N()] == [N()], N() in [1, 2])
def t(f):
    try:
        print(f())
    except ValueError as e:
        print('ValueError', e)
t(lambda: [P(1)].index(P(9)))
def rem():
    x = [P(1)]
    x.remove(P(9))
t(rem)
class L:
    def __init__(self, v):
        self.v = v
    def __lt__(self, o):
        print('lt', self.v, o.v)
        return self.v < o.v
class G:
    def __init__(self, v):
        self.v = v
    def __gt__(self, o):
        print('gt', self.v, o.v)
        return self.v > o.v
print([L(1)] < [L(2)], (L(3), 1) < (L(2), 2), [1, L(1)] < [1, L(1)], [L(1)] < [L(1), 0])
class V:
    def __init__(self, v):
        self.v = v
print([V(0)] < [G(1)], [G(2)] > [V(3)])
for f in [lambda: [P(1)] < [P(2)], lambda: (V(1),) <= (G(0),)]:
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)
# #47.1: a conditional jump as a region's last instruction (#10)
class B:
    def __bool__(s):
        return 1
try:
    if B():
        pass
except TypeError:
    print('caught')
# #41/#42 for ordering: dunders that decline leave BINARY's native re-run
# with its operands opaque to dn_cmpother, so no second redirect, no loop
class D:
    def __lt__(s, o):
        print('lt')
        return NotImplemented
    def __gt__(s, o):
        print('gt')
        return NotImplemented
for f in [lambda: D() < D(), lambda: [D()] < [D()], lambda: (1, D()) > (1, D())]:
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)

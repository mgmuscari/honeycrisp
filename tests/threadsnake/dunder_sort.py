# T4 U13: path 2 for ordering. sorted(), list.sort() (with and without
# key=), min(), max() and sum() over instances run their comparisons and
# additions as bytecode: the __lt__/__add__ calls are CPython's, one for
# one, below 64 items (#5.1); stable with __lt__ and with key=.
class A:
    n = 0
    def __init__(s, v, tag=''):
        s.v = v
        s.tag = tag
    def __lt__(s, o):
        A.n += 1
        print('lt', s.v, o.v)
        return s.v < o.v
    def __add__(s, o):
        print('add', s.v, o.v if isinstance(o, A) else o)
        return A(s.v + (o.v if isinstance(o, A) else o))
    def __radd__(s, o):
        print('radd', s.v, o)
        return A(o + s.v)
    def __repr__(s):
        return 'A' + str(s.v) + s.tag
print(sorted([A(2), A(1)]))
print(sorted([A(1), A(3), A(2)], reverse=True))
l = [A(3), A(1), A(2), A(1, 'b')]
l.sort()
print(l)
print(min(A(5), A(4), A(6)), max([A(5), A(4), A(6)]))
print(sum([A(1), A(2)], A(10)))
print(sum([A(1), A(2)]))
print(sorted([3, 1, 2], key=lambda x: A(x)))
print(sorted([(A(1), 'x'), (A(0), 'y')]))
# stability: equal keys keep their order
A.n = 0
class Q:
    def __init__(s, k, i):
        s.k = k
        s.i = i
    def __lt__(s, o):
        return s.k < o.k
    def __repr__(s):
        return str(s.k) + ':' + str(s.i)
q = [Q(i % 3, i) for i in range(10)]
print(sorted(q))
print(sorted(q, reverse=True))
print(sorted(range(10), key=lambda i: Q(i % 3, i)))
w = [Q(k, i) for i, k in enumerate([5, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9, 3, 2, 3, 8, 4, 6, 2, 6, 4, 3, 3, 8, 3, 2, 7, 9, 5, 0, 2, 8, 8, 4, 1, 9, 7, 1, 6, 9, 3, 9, 9, 3, 7, 5, 1, 0, 5, 8, 2, 0, 9, 7, 4, 9, 4, 4, 5, 9, 2, 3, 0, 7, 8, 1, 6])]
print(sorted(w) == sorted(w, key=lambda x: x.k), [x.i for x in sorted(w)][:12])
# a descending run with ties, and an all-equal prefix (count_run's cases)
for xs in [[3, 2, 2, 1], [1, 1, 1, 0], [2, 2, 3, 1], [5, 4, 3, 4, 2]]:
    print(sorted([A(x) for x in xs]))
class B:
    def __bool__(s):
        print('bool')
        return True
print(sorted([A(1), A(2)], reverse=B()), sorted([2, 1, 3], reverse=B()))
l = [A(1), A(2)]
l.sort(reverse=B())
print(l)
class N:
    pass
try:
    sorted([A(1), N()])
except TypeError as e:
    print('TypeError', e)
try:
    min([N(), N()])
except TypeError as e:
    print('TypeError', e)

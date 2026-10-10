# Starred assignment targets: the rest of the items, as a list.
a, *b = 1, 2, 3
print(a, b)
*c, d = "xyz"
print(c, d)
e, *f, g = range(6)
print(e, f, g)
h, *i, j = [1, 2]
print(h, i, j)
*k, = (7, 8)
print(k)
[*l] = []
print(l)
m, (n, *o) = 1, [2, 3, 4]
print(m, n, o)
for p, *q in [(1, 2, 3), (4,), (5, 6)]:
    print(p, q)
first, *_, last = list(range(10))
print(first, last, _)
def f(seq):
    head, *tail = seq
    return head, tail
print(f("abc"), f([1]))

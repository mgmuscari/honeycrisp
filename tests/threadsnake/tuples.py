t = (1, 2, 3)
print(t, len(t), t[0], t[-1])
print((), (1,), ((),), (1, (2, 3)), ('a', "b"))
u = 1, 2
print(u, u == (1, 2), (1, 2) < (1, 3), (1, 2) < (1,), (1,) == [1])
v = 4,
print(v)
print(t + (4,), (0,) * 3, 2 * ('x',), (1,) * 0)
w = t
t += (9,)
print(w, t)
print(tuple(), tuple(range(3)), tuple('ab'), tuple([1, [2]]))
def pair(a, b):
    return a, b
print(pair(1, 2), pair(1, 2)[1])
for x in (3, 4):
    print(x)
for x in 5, 6:
    print(x)
print(not not (), not not (0,), (1, 2) != (1, 2), ((1, 2),) == ((1, 2),))
s = 0
for p in ((1, 2), (3, 4)):
    s += p[0] * p[1]
print(s)
print((1, 'a', None, True))
1, 2
print(tuple((1, 2)) == (1, 2))

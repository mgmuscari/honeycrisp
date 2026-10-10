# Assignment targets: tuples and lists of targets, nested, subscripts,
# chained; unpacking any iterable; for loops that unpack.
a, b = 1, 2
print(a, b)
a, b = b, a
print(a, b)
(c, d) = [3, 4]
[e, f] = "xy"
print(c, d, e, f)
g, = (5,)
[h] = [6]
print(g, h)
p, (q, r) = 7, (8, 9)
print(p, q, r)
s = t, u = 10, 11
print(s, t, u)
v, w, x = range(3)
print(v, w, x)
y, z = (12, 13)
print(y, z)
lst = [0, 0, 0]
lst[0], lst[1] = 1, 2
lst[-1] = 3
print(lst)
m = [[0, 0], [0, 0]]
m[1][0] = 5
m[0][1] += 7
print(m)
lst[1] += 10
lst[2] *= 2
print(lst)
n = [1]
n[0] -= 1
print(n)
for i, j in [(1, 2), (3, 4)]:
    print(i, j)
for i, (j, k) in [(1, (2, 3)), (4, (5, 6))]:
    print(i + j + k)
for lst[0] in range(3):
    pass
print(lst)
def swap(pair):
    a, b = pair
    return b, a
print(swap((1, 2)))
def f():
    x, y = 1, 2
    [x, y] = y, x
    return x * 10 + y
print(f())
a = b = c = [1]
print(a is b, b is c)
k = [1, 2, 3]; k[True] = 9; print(k)

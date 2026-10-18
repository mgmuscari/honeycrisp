# bytearray (graphics U3): slices, + and * as block operations, the
# methods (append, extend, pop, clear, copy), del, comparisons.
b = bytearray(range(10))
print(b[2:5], b[:3], b[7:], b[-3:], b[::2], b[::-1], b[8:2:-2], b[5:5], b[20:30])
c = b[:]
print(c == b, c is b, type(b[1:2]).__name__)
b[0:3] = bytearray([9, 9, 9])
b[3:5] = bytearray('AB', 'ascii')
b[5:7] = [1, 2]
b[7:9] = b[0:2]
print(b)
b[::3] = bytearray([100, 101, 102, 103])
print(b)
b[2:2] = bytearray()
print(len(b))
x = bytearray([1, 2]) + bytearray([3])
print(x, x + bytearray(), bytearray(2) * 3, 3 * bytearray([7]), bytearray([5]) * 0, bytearray([5]) * -2)
y = bytearray([1, 2])
z = y
y += bytearray([3, 4])
y *= 2
print(y, z is y, len(z))
w = bytearray()
for i in range(300):
    w.append(i % 256)
print(len(w), w[255], w[256], w[-1], sum(w))
w.extend([1, 2, 3])
w.extend(bytearray([4]))
w.extend(x for x in range(2))
w.extend(range(3))
print(len(w), w[-9:])
print(w.pop(), w.pop(0), w.pop(-2), len(w), w[:3])
d = w.copy()
d[0] = 99
print(d[0], w[0], d is w, d == w)
w.clear()
print(w, len(w), w == bytearray())
e = bytearray([1, 2, 3, 4])
del e[1]
del e[-1]
print(e)
print(bytearray([1, 2]) < bytearray([1, 3]), bytearray([1, 2]) < bytearray([1, 2, 0]),
      bytearray([2]) > bytearray([1, 9]), bytearray([1]) <= bytearray([1]), bytearray([0]) >= bytearray([0, 0]))
print(sorted([bytearray([3]), bytearray([1, 2]), bytearray([1])]), max(bytearray([1]), bytearray([0, 9])))
f = bytearray(5)
f[1:4] = bytearray([7]) * 3
print(f)
def setsl(t, v):
    t[::2] = v
for bad in (lambda: setsl(bytearray(4), bytearray(3)), lambda: bytearray(2).pop(5),
            lambda: bytearray().pop(), lambda: bytearray(2).append(300), lambda: bytearray(2).append('a'),
            lambda: bytearray(2) + [1], lambda: bytearray(2) * 'a', lambda: bytearray(1) < 1,
            lambda: bytearray(1).extend(5), lambda: bytearray(1).copy(1), lambda: b['a':]):
    try:
        bad()
    except (IndexError, TypeError, ValueError) as ex:
        print(type(ex).__name__, ex)

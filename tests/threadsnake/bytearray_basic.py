# bytearray (graphics U2): a place to keep pixels. The type, its
# constructors, len, indexing, iteration, repr, ==, in, truth.
b = bytearray(4)
print(b, len(b), type(b).__name__, isinstance(b, bytearray))
print(bytearray(), len(bytearray()), bool(bytearray()), bool(b))
b[0] = 255
b[1] = 17
b[-1] = 7
print(b, b[0], b[1], b[-1], b[-4])
print(list(b), [x * 2 for x in b], sum(b))
c = bytearray([104, 105, 33])
print(c, repr(c), str(c))
print(bytearray('hi there', 'ascii'), bytearray(range(5)), bytearray((1, 2)))
print(bytearray(c), bytearray(c) == c, bytearray(c) is c, c == bytearray([104, 105]), c != b)
print(c == 'hi!', c == [104, 105, 33])
print(bytearray(x for x in range(3)), bytearray([]))
print(bytearray([0, 9, 10, 13, 39, 34, 92, 127, 128, 255, 32, 126]))
print(bytearray([39]), bytearray([39, 34]), bytearray([34]))
print(105 in c, 7 in c, bytearray([105, 33]) in c, bytearray([33, 105]) in c, bytearray() in c)
d = bytearray(3)
for i in range(len(d)):
    d[i] = i * 100
print(d, max(d), sorted(bytearray([3, 1, 2])))
it = iter(c)
print(type(it).__name__, next(it), next(it), next(it), next(it, 'end'))
e = c
e[0] = 72
print(c, e is c)
def put(v):
    b[0] = v
for bad in (lambda: b[4], lambda: b[-5], lambda: b['x'], lambda: put(256),
            lambda: put(-1), lambda: put('a'), lambda: bytearray(-1),
            lambda: bytearray([1, 256]), lambda: bytearray(['a']), lambda: bytearray(None),
            lambda: bytearray(1, 'ascii'), lambda: hash(b), lambda: 256 in b, lambda: {b: 1}):
    try:
        bad()
    except (IndexError, TypeError, ValueError) as ex:
        print(type(ex).__name__, ex)
try:
    b[9] = 1
except IndexError as ex:
    print(ex)

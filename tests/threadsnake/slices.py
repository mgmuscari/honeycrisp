# Slicing with steps: lists, tuples, strs and ranges; assigning to and
# deleting slices of a list; slice objects.
a = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
print(a[2:5], a[:3], a[7:], a[:], a[::2], a[1::3], a[::-1], a[8:2:-2])
print(a[-3:], a[:-7], a[-100:100], a[5:2], a[100:], a[::-3], a[-1:-4:-1])
print(a[None:None:None], a[True:3], a[::1000000000], a[3:0:-1000000000])
t = (1, 2, 3, 4)
print(t[1:3], t[::-1], t[:0], t[2:], len(t[1:2]))
s = "hello world"
print(s[0:5], s[6:], s[::-1], s[::2], s[-5:], s[3:3], s[100:], s[1:-1:3])
print(len(s[:]), s[4], s[-1])
for ch in s[::4]:
    print(ch)
r = range(10)
print(r[2:5], r[::-1], r[::-2], r[100:], r[-3:])
print(range(0, 10, 3)[1:], range(5, 0, -1)[1:3], range(-5, 5)[2:-2])
print(range(0, 100, 7)[::3], range(0, 100, 7)[5::-2], len(range(1000000000)[5:]))
print(list(range(20)[3:15:4]), range(1000000000)[::100000000])
print(slice(1, 2), slice(None, 3, None), a[slice(2, 4)])
b = list(range(10))
b[2:5] = ["x", "y"]
print(b)
b[:0] = [-1]
print(b)
b[-2:] = []
print(b)
b[:] = range(3)
print(b)
b[1:1] = b
print(b)
c = list(range(10))
c[1:9:2] = "abcd"
print(c)
c[::-1] = c
print(c)
d = list(range(10))
del d[::3]
print(d)
del d[1:3]
print(d)
del d[::-2]
print(d)
del d[:]
print(d, len(d))
e = [1, 2, 3]
e[3:1] = [9]
e[True:] = "ab"
print(e)
m = [[1, 2, 3], [4, 5, 6]]
print(m[1][::-1], m[::-1][0][1:])
m[0][1:] = [7]
print(m)

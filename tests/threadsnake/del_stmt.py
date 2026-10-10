# del: names (global and local), list items, several targets at once; a
# deleted builtin's name falls back to the builtin.
x = 1
del x
x = 2
print(x)
a = [1, 2, 3, 4, 5]
del a[0]
print(a)
del a[-1], a[1]
print(a)
del a[0], a[0]
print(a, len(a))
b = [[1, 2], [3, 4]]
del b[1][0]
print(b)
len = 5
print(len)
del len
print(len("abc"))
def f():
    y = 3
    del y
    y = 4
    return y
print(f())
p, q = 1, 2
del (p, q)
p = 3
print(p)
c = [1, 2, 3]
del [c[0]]
print(c)

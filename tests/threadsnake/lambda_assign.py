# A lambda with defaults on the right of an assignment (mailbox #19).
f = lambda x, y=2: x * y
print(f(3))
f = lambda y=2: y
print(f())
f = lambda *, k=1: k
print(f())
def m():
    f = lambda x, y=2: x * y
    return f(4)
print(m())
a = b = lambda q=5: q
print(a(), b())
f = lambda x=2, *a, k=3, **kw: (x, a, k, kw)
print(f(1, 2, k=4, z=5))

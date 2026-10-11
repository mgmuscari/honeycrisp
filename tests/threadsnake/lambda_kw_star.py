# A keyword argument whose value is a lambda with a comma, on the
# CALL_EX path (*x, **x, more than 30 arguments) (mailbox #17, #21).
def f(*a, key=None):
    return key(*a)
print(f(*[1, 2], key=lambda a, b: a + b))
def f(*a, **k):
    return k["key"](*a)
print(f(*[1, 2], key=lambda a, b=10, *c: a + b))
def f(*a, key=None, **k):
    return key(1, 2)
print(f(**{}, key=lambda a, b: a + b))
def g(*args, key=None):
    return key(len(args), 1)
print(g(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, key=lambda p, q: p))
def f(*a, key=None, z=0):
    return key(*a) + z
print(f(*[1, 2], key=lambda a, b: a + b, z=100))
print((lambda *a, **k: (a, k))(lambda x, y: 0, *[], z=1)[1])

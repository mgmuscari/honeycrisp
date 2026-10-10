# Unpacking a generator with too many items: CPython's ValueError, after
# taking one more than wanted.
def g():
    for i in range(5):
        print("gave", i)
        yield i

a, b = g()

# A free variable used before the enclosing function assigns it.
def f():
    def g():
        return x
    r = g()
    x = 1
f()

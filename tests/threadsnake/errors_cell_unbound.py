# A cell variable read in its own function before it is assigned.
def f():
    def g():
        return x
    print(x)
    x = 1
f()

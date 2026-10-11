# Closures: cells, nonlocal, free variables passed through, late binding.
def counter():
    n = 0
    def inc(step=1):
        nonlocal n
        n += step
        return n
    return inc
c = counter()
d = counter()
print(c(), c(), c(5), d())
def make_adders():
    return [lambda x, k=k: x + k for k in range(3)]
print([f(10) for f in make_adders()])
def late():
    fs = []
    for i in range(3):
        fs.append(lambda: i)
    return [f() for f in fs]
print(late())
def outer(a):
    b = a * 2
    def mid():
        def inner():
            return a + b
        return inner
    return mid()()
print(outer(5))
def shadow():
    x = "outer"
    def f():
        x = "inner"
        return x
    return f(), x
print(shadow())
def cell_param(p):
    def get():
        return p
    p = p + 1
    return get()
print(cell_param(1))
def writer():
    v = []
    def add(item):
        v.append(item)
    add(1)
    add(2)
    return v
print(writer())
def twolevel():
    x = 1
    def a():
        def b():
            nonlocal x
            x += 10
        b()
        return x
    return a(), x
print(twolevel())
g = "global"
def uses_global():
    def f():
        return g
    return f()
print(uses_global())
def del_cell():
    y = 5
    def get():
        return y
    del y
    y = 6
    return get()
print(del_cell())
def gen_fns():
    out = {}
    for name in ["a", "b"]:
        def f(name=name):
            return name * 2
        out[name] = f
    return out["a"](), out["b"]()
print(gen_fns())
def compose(f, g):
    return lambda x: f(g(x))
inc = lambda x: x + 1
dbl = lambda x: x * 2
print(compose(inc, dbl)(5), compose(dbl, inc)(5))
def acc():
    total = 0
    def add(n):
        nonlocal total
        total = total + n
        return total
    return add
a = acc()
for i in range(5):
    a(i)
print(a(0))

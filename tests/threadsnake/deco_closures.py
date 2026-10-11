# Decorators inside functions: they close over the enclosing scope, and the
# decorated name can itself be a cell.
def outer():
    n = 10
    def add_n(f):
        def w(x):
            return f(x) + n
        return w
    @add_n
    def inc(x):
        return x + 1
    return inc(5)

print(outer())

def maker():
    @staticish
    def inner():
        return "inner"
    return lambda: inner()

def staticish(f):
    return f

print(maker()())

def counted(f):
    calls = 0
    def w(*a):
        nonlocal calls
        calls += 1
        return (calls, f(*a))
    return w

@counted
def sq(x):
    return x * x

print(sq(3), sq(4))

# Default arguments: evaluated once, when the def runs; the last
# positional parameters take them.
def f(a, b=2):
    return a + b
print(f(1), f(1, 5))
n = 10
def g(x, y=n, z=n * 2):
    return x, y, z
n = 99
print(g(1), g(1, 2), g(1, 2, 3))
def h(lst=[]):
    lst.append(1)
    return lst
print(h(), h(), h([5]))
def none_default(x=None):
    if x is None:
        x = "nothing"
    return x
print(none_default(), none_default(0))
def k(a, b=lambda: 7):
    return a + b()
print(k(1))

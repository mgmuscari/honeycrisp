# Nested functions that need no closure keep working: they read globals,
# builtins and their own locals, and a global declared in the outer one.
g = 10
def outer(n):
    def inner(k):
        m = k * 2
        return m + g + len('ab')
    return inner(n) + 1
print(outer(5))
def counter():
    global g
    g = 20
    def show():
        return g
    return show()
print(counter(), g)
def twice(v):
    def double(v):
        return v * 2
    return double(double(v))
print(twice(3))

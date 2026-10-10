# Two levels down: the innermost function reads the outermost's local
# (the middle one passes its cell on).
def f(a):
    def g():
        def h():
            return a
        return h()
    return g()
print(f(3))

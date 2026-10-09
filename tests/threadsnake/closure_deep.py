# Two levels down: the innermost function reads the outermost's local.
# iigs: SyntaxError: closures are not supported yet ('a' is a local of an enclosing function)
def f(a):
    def g():
        def h():
            return a
        return h()
    return g()
print(f(3))

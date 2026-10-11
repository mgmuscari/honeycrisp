# eval() inside a function sees the session's globals, not the function's
# locals.
# iigs: NameError: name 'a' is not defined
def f(a):
    return eval("a + 1")
print(f(1))

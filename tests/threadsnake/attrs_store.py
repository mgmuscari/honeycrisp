# Attributes set on functions; the builtin types refuse them.
def f():
    return 1
f.calls = 0
f.calls += 1
f.calls += 1
f.tag = "x"
print(f.calls, f.tag, f.__name__)
del f.tag
print(f.calls)
def g():
    pass
print(g.__name__, f.__name__ + g.__name__)

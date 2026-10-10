def f():
    return 1

f.__name__ = "renamed"
print(f.__name__, f())
g = f
g.__name__ = "again"
print(f.__name__)
f.tag = 3
print(f.tag, f.__name__)

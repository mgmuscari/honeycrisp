# A decorator that isn't callable with the function: CPython's error.
print("before")
@len
def f():
    pass

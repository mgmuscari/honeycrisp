# The decorator's expression runs before the def: its error stops it.
print("before")
@undefined_decorator
def f():
    print("never")

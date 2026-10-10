def f():
    pass

f.__name__ = "g"
del f.__name__

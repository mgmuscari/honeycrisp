# `from m import *` is allowed only at a module's top level (CPython's
# SyntaxError, before anything runs).
print('never')
def f():
    from greet import *

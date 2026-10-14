# T4 (#24): the read-only class attributes; every class has its own
# __doc__; a class (and its instances) print by its __module__.
class C:
    'doc'
class D(C):
    pass
tests = ["del C.__name__", "del C.__qualname__", "del C.__mro__", "C.__mro__ = ()", "del C.__bases__",
         "C.__module__ = 'm'", "print(C.__module__)", "del C.__module__", "print(C.__module__)",
         "C.__doc__ = 'new'", "print(C.__doc__, D.__doc__)", "del C.__doc__", "print(C.__doc__)",
         "C.__name__ = 'K'", "print(C, C.__qualname__)", "C.__qualname__ = 'Q.R'", "print(C, C.__name__)",
         "C.__bases__ = 5", "D.__bases__ = ()", "print(D.__bases__)"]
for t in tests:
    try:
        exec(t)
    except (AttributeError, TypeError) as e:
        print(t, '->', type(e).__name__ + ':', e)
class M:
    pass
M.__module__ = 'mod'
print(M, repr(M()).startswith('<mod.M object at 0x'))

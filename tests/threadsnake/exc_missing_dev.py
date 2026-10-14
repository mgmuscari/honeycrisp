# Attributes T4 doesn't build (docs/threadsnake-deviations.md): an
# exception's with_traceback(), and a builtin type's __mro__ and
# __bases__ (a builtin type has __name__ alone). CPython has them all.
# iigs: AttributeError 'ValueError' object has no attribute 'with_traceback'
# iigs: AttributeError type object 'int' has no attribute '__mro__'
# iigs: AttributeError type object 'list' has no attribute '__bases__'
def t(f):
    try:
        print(f())
    except AttributeError as e:
        print('AttributeError', e)
t(lambda: ValueError(1).with_traceback(None))
t(lambda: int.__mro__)
t(lambda: list.__bases__)

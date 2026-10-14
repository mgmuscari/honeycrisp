# Errors from instances' formatting (T5 U5), CPython's words.
class A:
    def __format__(self, spec):
        return 5
    def __str__(self):
        return 6
    def __repr__(self):
        return 7
class B:
    pass
def t(f):
    try:
        print(repr(f()))
    except Exception as e:
        print(type(e).__name__ + ':', e)
t(lambda: format(A()))
t(lambda: f'{A()}')
t(lambda: f'{A()!s}')
t(lambda: f'{A()!r}')
t(lambda: f'{A()!a}')
t(lambda: ascii(A()))
t(lambda: str(A()))
t(lambda: '{}'.format(A()))
t(lambda: '%s' % A())
t(lambda: '%r' % (A(),))
t(lambda: format(B(), 'x'))
t(lambda: f'{B():x}')
t(lambda: '{:x}'.format(B()))
t(lambda: object.__format__(B(), 'd'))
t(lambda: object.__format__(B()))
t(lambda: object.__format__(B(), 5))
t(lambda: '{0.zz}'.format(B()))
t(lambda: '{0[1]}'.format(B()))
t(lambda: f'{[B()]:>9}')
t(lambda: '%d' % B())

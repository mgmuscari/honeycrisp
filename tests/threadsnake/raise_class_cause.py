# U15b's pins (the lead's, for the prelude's <raise>; the reviewer's, for
# a dunder given after the class is made): raise C and raise C(...) with
# from keep __cause__, __context__ and __suppress_context__ as CPython's.
class C(Exception):
    def __init__(self, *a):
        super().__init__('own', *a)
def show(f):
    try:
        f()
    except Exception as e:
        print(type(e).__name__, e.args, repr(e.__cause__), repr(e.__context__), e.__suppress_context__)
def a():
    raise C from KeyError('k')
def b():
    raise C(1) from KeyError('k')
def c():
    try:
        raise ValueError('v')
    except ValueError:
        raise C
def d():
    try:
        raise ValueError('v')
    except ValueError:
        raise C from None
for f in (a, b, c, d):
    show(f)
class E(Exception):
    pass
E.__eq__ = lambda s, o: True
print(E() == E())

# U18b: raise X from C, C a class whose __init__ is its own (#59.4): X is
# checked first, as CPython's do_raise does, so C isn't called when X
# isn't an exception; X's __init__ runs before C's.
class Q(Exception):
    def __init__(self, *a):
        print('Q init')
        super().__init__(*a)
class R(Exception):
    def __init__(self):
        print('R init')
def t(f):
    try:
        f()
    except Exception as e:
        print(type(e).__name__, e, repr(e.__cause__))
def a():
    raise 5 from Q
def b():
    raise Q from 5
def c():
    raise R from Q
def d():
    raise Q from None
for f in (a, b, c, d):
    t(f)

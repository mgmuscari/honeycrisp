# T6a U6: import from a disk (the oracle makes this folder one): import x,
# import x as y, from x import a, b as c, from x import *, with and
# without __all__; __name__; sys.modules (a second import runs nothing);
# a circular pair; errors.
print(__name__)
import greet
print(greet.hi(), greet.NAME, greet.__name__)
import greet as g2
print(g2 is greet)
import greet
from greet import hi, NAME as N
print(hi('you'), N)
from star_mod import *
print(sorted(k for k in globals() if k.startswith('pub')), '_priv' in globals())
from all_mod import *
print(a1, _a3, 'a2' in globals())
from all_mod import (a2,
                     a1,)
print(a2, a1)
import circ_a
print(circ_a.done)
try:
    import no_such_mod
except ModuleNotFoundError as e:
    print(type(e).__name__, e)
try:
    from greet import not_there
except ImportError as e:
    print(type(e).__name__, isinstance(e, ModuleNotFoundError))
try:
    import raiser
except ZeroDivisionError as e:
    print('raiser raised:', e)
try:
    import raiser
except ZeroDivisionError:
    print('and again: it was taken out of sys.modules')
def f():
    import greet as gg
    from greet import NAME
    return gg.hi(NAME)
print(f())
print(issubclass(ModuleNotFoundError, ImportError), issubclass(ImportError, Exception))
import greet.sub

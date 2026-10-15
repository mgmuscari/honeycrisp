# T6a U7: packages: a directory with __init__.py, imported by its dotted
# names (the oracle makes this folder a disk; __init__.py is INIT.PY there).
import pkg
print(pkg.VALUE, pkg.twice(4))
import pkg.sub
print(pkg.sub.twice(5))
import pkg.sub as s
print(s is pkg.sub)
from pkg import sub
print(sub is s)
from pkg.inner import deep_mod
print(deep_mod.ANSWER)
import pkg.inner.deep_mod
print(pkg.inner.deep_mod.ANSWER)
from pkg import *
print(sorted(k for k in ('twice', 'VALUE', 'sub') if k in globals()))
try:
    import pkg.nope
except ModuleNotFoundError as e:
    print(e)
try:
    from pkg import nope
except ImportError as e:
    print(type(e).__name__)
print(pkg.__name__, pkg.inner.__name__, pkg.inner.deep_mod.__name__)
print(pkg.__path__ == ['/pkg'] or pkg.__path__[0].endswith('pkg'))

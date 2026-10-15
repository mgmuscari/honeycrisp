# T6a U7b (#29.2, #30.2): `from pkg import *` first imports each name in
# the package's __all__ it lacks, as a submodule (_handle_fromlist), then
# binds them. A non-str item is CPython's TypeError; a name no submodule
# has is the AttributeError.
from stars import *
print(sub1.A, sub2.B, V, 'sub3' in globals())
import stars
print(sorted(k for k in vars(stars) if not k.startswith('__')))
try:
    from bad import *
except TypeError as e:
    print(e)
try:
    from miss import *
except AttributeError as e:
    print(e)

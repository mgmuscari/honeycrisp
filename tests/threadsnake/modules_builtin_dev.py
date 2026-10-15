# T6a U8, deviations (docs/threadsnake-deviations.md): sys.path is the
# disk's root, sys.version names Threadsnake, the three modules print as
# built in (CPython's math and string are files), and math has no float
# names (pi, sqrt ...: Threadsnake has no floats yet), and no module has
# a docstring.
# iigs: ['/'] 3.13 (Threadsnake)
# iigs: <module 'sys' (built-in)> <module 'math' (built-in)> <module 'string' (built-in)>
# iigs: AttributeError module 'math' has no attribute 'pi'
# iigs: None None None
import sys, math, string
print(sys.path, sys.version)
print(sys, math, string)
try:
    print(math.pi)
except AttributeError as e:
    print('AttributeError', e)
print(sys.__doc__, math.__doc__, string.__doc__)

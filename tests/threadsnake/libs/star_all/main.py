# T6a U6b (#24, #25): `from m import *` reads __all__ as 3.13 does, by
# index: a list or tuple; a str (each character a name); a range (ints:
# CPython's TypeError, unless empty); anything else a TypeError, a
# dict's in its own words; and an item that isn't a str is CPython's
# TypeError, never skipped.
for i in range(1, 14):
    g = {}
    try:
        exec('from m%d import *' % i, g)
        print(i, sorted(k for k in g if not k.startswith('__')))
    except (TypeError, AttributeError) as e:
        print(i, type(e).__name__, e)

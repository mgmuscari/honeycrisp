# T6a U6b, a deviation (docs/threadsnake-deviations.md): `from m import *`
# reads __all__ natively, so an instance with its own __getitem__ is a
# TypeError, where CPython indexes it.
# iigs: TypeError 'Names' object does not support indexing
try:
    from m import *
    print(a, b)
except TypeError as e:
    print('TypeError', e)

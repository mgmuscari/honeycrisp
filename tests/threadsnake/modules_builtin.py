# T6a U8: the built-in modules sys, math and string, each Python source in
# the ROM compiled on its first import: their names' values, CPython's
# errors, the import forms, and sys.modules holding them.
import math, string
import sys
from math import gcd
import string as s
print(gcd(12, 18), gcd(), gcd(-4, 6), gcd(0, 0), gcd(7), gcd(12, 18, 27), gcd(True, 4))
print(math.lcm(4, 6), math.lcm(), math.lcm(0, 5), math.lcm(-4, 6), math.lcm(2, 3, 4))
print(math.isqrt(0), math.isqrt(15), math.isqrt(16), math.isqrt(2 ** 29), math.isqrt(1073741823))
print(math.factorial(0), math.factorial(5), math.factorial(12))
print(math.comb(5, 2), math.comb(5, 0), math.comb(5, 6), math.comb(10, 5), math.comb(30, 15))
print(math.perm(5, 2), math.perm(5), math.perm(5, 6), math.perm(5, 0), math.perm(5, None))
print(math.prod([1, 2, 3, 4]), math.prod([]), math.prod([2, 3], start=10), math.prod(range(1, 6)), math.prod(['a'], start=1))
for f, a in [(math.factorial, (-1,)), (math.isqrt, (-1,)), (math.comb, (-1, 2)), (math.comb, (3, -1)),
             (math.perm, (-1, 2)), (math.perm, (3, -1)), (math.gcd, (None,)), (math.factorial, ('2',)),
             (math.isqrt, ('a',)), (math.lcm, (1, 'x')), (math.comb, (5,)), (math.factorial, ()),
             (math.perm, ()), (math.perm, (1, 2, 3)), (math.perm, (-1,))]:
    try:
        f(*a)
    except (ValueError, TypeError) as e:
        print(f.__name__, type(e).__name__, e)
print(string.ascii_letters)
print(string.ascii_lowercase, string.ascii_uppercase)
print(string.digits, string.hexdigits, string.octdigits)
print(string.punctuation)
print(repr(string.whitespace), repr(string.printable))
print(s.capwords(' hello   world  '), s.capwords('a-b-c', '-'), s.capwords(''), repr(s.capwords('x y', ' ')))
print(s is string, sys.modules['string'] is string, sys.modules['math'] is math, 'sys' in sys.modules)
import math as m2
print(m2 is math, math.gcd is gcd)
sys.modules['nothere'] = None
try:
    import nothere
except ModuleNotFoundError as e:
    print(e, e.name)
del sys.modules['nothere']
try:
    import nothere
except ModuleNotFoundError as e:
    print(e, e.name)
try:
    from sys import nope
except ImportError as e:
    print(e, e.name, e.path)

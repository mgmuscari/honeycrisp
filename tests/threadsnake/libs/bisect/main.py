# T6a U11, the milestone: CPython 3.13's Lib/bisect.py, copied unmodified
# (its `from _bisect import *` finds no _bisect on the disk, and its own
# `except ImportError: pass` takes that), imported from the disk and run.
import bisect
from bisect import bisect_left, bisect_right, insort_left, insort_right

a = [1, 2, 4, 4, 4, 7, 9]
for x in [0, 1, 4, 5, 9, 10]:
    print(x, bisect_left(a, x), bisect_right(a, x), bisect.bisect(a, x))
print(bisect_left(a, 4, 3), bisect_right(a, 4, 0, 4), bisect_left(a, 4, lo=4, hi=6))
b = []
for x in [5, 1, 4, 1, 9, 2, 6, 5]:
    insort_left(b, x)
print(b)
c = []
for x in [5, 1, 4, 1, 9, 2, 6, 5]:
    bisect.insort(c, x)
print(c, b == c)

# key=: records sorted by their second field
recs = [('a', 1), ('b', 3), ('c', 3), ('d', 8)]
second = lambda r: r[1]
print(bisect_left(recs, 3, key=second), bisect_right(recs, 3, key=second))
insort_right(recs, ('e', 3), key=second)
insort_left(recs, ('f', 3), key=second)
insort_right(recs, ('g', 0), key=second)
print(recs)

# grades, as the bisect docs do it
def grade(score, breakpoints=[60, 70, 80, 90], grades='FDCBA'):
    return grades[bisect.bisect(breakpoints, score)]
print([grade(s) for s in [33, 99, 77, 70, 89, 90, 100]])

try:
    bisect_left(a, 3, -1)
except ValueError as e:
    print('ValueError', e)
try:
    insort_left(a, 3, lo=-2)
except ValueError as e:
    print('ValueError', e)
print(sorted(n for n in vars(bisect) if not n.startswith('_')))
print(bisect.__name__, bisect.__doc__)

# T6a U8c, a deviation (docs/threadsnake-deviations.md, lead #33b):
# Threadsnake's sys, math and string are built in and come before
# sys.path, as CPython's sys does; the oracle's CPython keeps math in
# lib-dynload, after sys.path, so a math.py on the disk shadows it there.
# iigs: 2
import math
print(math.gcd(4, 6))

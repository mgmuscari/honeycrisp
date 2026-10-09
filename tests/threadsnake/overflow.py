# Ints are 31 bits: past that, OverflowError (CPython's are unbounded).
# iigs: 1073741823 -1073741824
# iigs: OverflowError: integer out of range (31 bits)
print(1073741823, -1073741824)
print(1073741823 + 1)

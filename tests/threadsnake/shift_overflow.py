# Ints are 31 bits: a shift past that is OverflowError.
# iigs: OverflowError: integer out of range (31 bits)
print(1 << 31)

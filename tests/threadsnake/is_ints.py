# `is` on ints compares values: an int is a value in its cell, not an
# object, so two equal ints are always the same.
# iigs: True
x = 1000
y = x + 1 - 1
print(x is y)

# hash() of a str, tuple or frozenset is a different number from
# CPython's (equal values still hash equal).
# iigs: -279844241
print(hash((1, 2)))

# ** with a negative exponent gives a float in CPython; Threadsnake has
# no floats yet (Tier 2), so it stops with ValueError.
# iigs: ValueError: a negative exponent needs floats, which Threadsnake does not have yet
print(2 ** -1)

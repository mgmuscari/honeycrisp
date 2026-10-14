# %c takes 0..255, as chr() does (deviations: Strings are bytes).
try:
    print('%c' % 256)
except OverflowError as e:
    print('OverflowError:', e)
# iigs: OverflowError: %c arg not in range(256)

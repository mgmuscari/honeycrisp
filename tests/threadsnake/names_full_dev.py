# The name table holds 16,384 names, or 64 KB of their text, whichever
# fills first (T6a U1; docs/threadsnake-deviations.md): a program that
# makes more stops with a clear error. Long names fill the text first.
# iigs: MemoryError: too many names
# torture: skip
# frames: 20000
class O:
    pass
o = O()
for i in range(8000):
    setattr(o, 'a_rather_long_attribute_name_%d' % i, i)
print('done')

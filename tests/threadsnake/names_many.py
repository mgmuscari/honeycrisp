# T6a U1: the name table holds 16,384 names (or 64 KB of their text),
# no longer 1,024: 2,000 attribute names, each interned by setattr, then
# a sample read back; and a function named by a name past the old 1,024
# (cp_finish kept 10 bits of it).
# frames: 6000
class O:
    pass
o = O()
for i in range(2000):
    setattr(o, 'n%d' % i, i)
print(getattr(o, 'n0'), getattr(o, 'n999'), getattr(o, 'n1999'))
print(sum(getattr(o, 'n%d' % i) for i in range(0, 2000, 7)))
exec('def late_function_name_x():\n    return 1\n')
print(late_function_name_x.__name__, late_function_name_x())

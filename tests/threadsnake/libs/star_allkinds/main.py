# T6a U6b (#27): the verifier's ver-corpus/allkinds, `from m import *` by the
# type of __all__, as 3.13 reads it (by index).
for m in ['s_str', 's_set', 's_gen', 's_dict', 's_int', 's_bad', 's_cls']:
    try:
        exec('from %s import *' % m)
        print(m, 'ok')
    except Exception as e:
        print(m, type(e).__name__, e)
print(a, b)

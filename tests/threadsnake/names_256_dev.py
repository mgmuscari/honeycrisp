# A name is at most 255 characters in Threadsnake (T6a U1b; docs/
# threadsnake-deviations.md): 256 is refused wherever a name is made: by
# setattr, as a **kwargs key, and in source (here through exec).
# iigs: MemoryError: name too long (more than 255 characters)
# iigs: MemoryError: name too long (more than 255 characters)
# iigs: MemoryError: name too long (more than 255 characters)
# iigs: 256
class O:
    pass
o = O()
try:
    setattr(o, 'a' * 256, 1)
except MemoryError as e:
    print('MemoryError:', e)
def f(**k):
    return k
try:
    f(**{'b' * 256: 1})
except MemoryError as e:
    print('MemoryError:', e)
try:
    exec('c' * 256 + ' = 1')
except MemoryError as e:
    print('MemoryError:', e)
globals()['d' * 256] = 256
print(globals()['d' * 256])

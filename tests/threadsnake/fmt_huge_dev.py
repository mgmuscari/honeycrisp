# A formatted str is at most about 64 KB, as every str is (deviations:
# Memory is the IIgs's): past it, MemoryError.
for f in (lambda: '%99999d' % 1, lambda: format(1, '99999'), lambda: f'{1:99999}', lambda: '{:>99999}'.format('a')):
    try:
        print(len(f()))
    except MemoryError:
        print('MemoryError')
print(len('%60000d' % 1))
# iigs: MemoryError
# iigs: MemoryError
# iigs: MemoryError
# iigs: MemoryError
# iigs: 60000

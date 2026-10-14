# A str.format field's .attr is looked up, never interned (mailbox #12.8,
# #13): 700 distinct names each an AttributeError, where interning them
# ran out of names at the 671st (MemoryError: too many names).
n = 0
for i in range(700):
    try:
        ('{0.n%d}' % i).format(1)
    except AttributeError:
        n += 1
    except MemoryError as e:
        print('MemoryError at', i, e)
        break
print(n)
x = 5
print(x + 1)

# Only one file is open for writing at a time in Threadsnake (T7b U8,
# mailbox #18; docs/threadsnake-deviations.md): a second is OSError.
# writes
# frames: 8000
# iigs: only one file may be open for writing
# iigs: saved
a = open('a.txt', 'w')
try:
    b = open('b.txt', 'w')
except OSError as e:
    print(e)
a.write('saved\n')
a.close()
print(open('a.txt').read(), end='')

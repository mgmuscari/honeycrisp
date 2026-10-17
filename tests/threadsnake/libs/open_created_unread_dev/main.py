# A new file appears on the disk at its first flush or close in
# Threadsnake (T7b U8c, mailbox #55; docs/threadsnake-deviations.md), whole
# or not at all: reading its name before then is FileNotFoundError, where
# CPython shows an empty file.
# writes
# frames: 8000
# iigs: not there yet
# iigs: x
f = open('n.txt', 'w')
f.write('x\n')
try:
    print(repr(open('n.txt').read()))
except FileNotFoundError:
    print('not there yet')
f.close()
print(open('n.txt').read(), end='')

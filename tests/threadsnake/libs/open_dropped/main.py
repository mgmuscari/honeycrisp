# T7b U8b (mailbox #44): a file object for writing that nothing reaches
# any more is closed, as CPython's refcount closes it: a second open for
# writing then works, and the first file is saved. (f = open(a, 'w') then
# f = open(b, 'w') is not this: f still reaches the first file object while
# the second opens: libs/open_two_writers_dev.)
# writes
# frames: 12000
open('a.txt', 'w').write('x\n')
open('b.txt', 'w').write('y\n')
for n in ['c.txt', 'd.txt']:
    open(n, 'w').write(n + '\n')
print(open('a.txt').read(), open('b.txt').read(), open('c.txt').read(), open('d.txt').read(), sep='')

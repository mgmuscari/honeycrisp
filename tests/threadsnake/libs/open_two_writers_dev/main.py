# Only one file is open for writing at a time in Threadsnake (T7b U8,
# mailbox #18, #44; docs/threadsnake-deviations.md): a second is OSError
# while the first file object is still reachable, as `a` is here, and as
# `f` is while `f = open(...)` opens the next (the name is rebound only
# after). One that nothing reaches is closed first (libs/open_dropped).
# writes
# frames: 8000
# iigs: only one file may be open for writing
# iigs: saved
# iigs: only one file may be open for writing
a = open('a.txt', 'w')
try:
    b = open('b.txt', 'w')
except OSError as e:
    print(e)
a.write('saved\n')
a.close()
print(open('a.txt').read(), end='')
f = open('e.txt', 'w')
try:
    f = open('f.txt', 'w')
except OSError as e:
    print(e)
f.close()

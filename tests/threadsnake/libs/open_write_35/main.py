# T7b U8: writing on a 3.5" disk: a file past a block, appended to,
# replaced, and read back.
# disk: 3.5
# writes
# frames: 20000
with open('notes.txt', 'w') as f:
    for i in range(60):
        f.write('note %d: the 3.5" drive takes it\n' % i)
with open('notes.txt', 'a') as f:
    f.write('appended\n')
t = open('notes.txt').read()
print(len(t), t.splitlines()[0], t.splitlines()[-1])
with open('short.txt', 'w') as f:
    f.write('one line\n')
with open('short.txt', 'w') as f:
    f.write('replaced by a shorter one\n')
print(open('short.txt').read(), end='')

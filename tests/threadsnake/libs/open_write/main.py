# T7b U8: open(path, 'w' / 'a') on a ProDOS disk, written, then read back.
# The oracle runs CPython in a copy of this folder; afterwards every file
# CPython left there must be on the disk, byte for byte (CR read as LF).
# writes
# frames: 20000
f = open('out.txt', 'w')
print(f)
print(f.write('hello\n'), f.write('world\n'))
f.close()
print(f.closed)
print(repr(open('out.txt').read()))
with open('out.txt', 'a') as g:
    print(g.mode, g.write('more\n'))
print(open('out.txt').readlines())
with open('out.txt', 'w') as g:
    g.write('replaced')
print(repr(open('out.txt').read()))
with open('new_mod.py', 'w') as h:
    h.write('x = 1\nprint("new_mod says", x + 1)\n')
import new_mod
old = open('data.txt').read()
with open('data.txt', 'a') as w:
    w.write('appended line\n')
print(open('data.txt').read() == old + 'appended line\n')
with open('sub_dir/inner_file.txt', 'w') as w:
    w.write('in a folder\n')
print(open('sub_dir/inner_file.txt').read(), end='')
w = open('big.txt', 'w')
for i in range(120):
    w.write('line %d of a file past several blocks\n' % i)
w.flush()
print(len(open('big.txt').read()))
w.write('the end\n')
w.close()
print(repr(open('big.txt').read()[-8:]))
try:
    w.write('x')
except ValueError as e:
    print(e)
r = open('out.txt')
try:
    r.write('x')
except OSError as e:
    print(e)
w = open('out.txt', 'a')
try:
    w.read()
except OSError as e:
    print(e)
try:
    w.write(5)
except TypeError as e:
    print(e)
w.close()
print(open('out.txt').read())

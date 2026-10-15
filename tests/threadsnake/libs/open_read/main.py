# T6a U5: open(path).read() and the file object, from a ProDOS disk (the
# oracle puts this folder on one); CPython reads the same folder.
f = open('data.txt')
print(f)
print(type(f), type(f).__name__)
print(f.read())
f.close()
print(f.closed)
with open('data.txt') as g:
    for line in g:
        print(repr(line))
print(open('sub_dir/more_data.txt').read().split())
h = open('data.txt', 'r')
print(repr(h.readline()), repr(h.read(4)), repr(h.read()))
print(open('data.txt').readlines())
print(repr(open('crlf.txt').read()))
try:
    open('nope.txt')
except FileNotFoundError as e:
    print(type(e).__name__, e)
try:
    f.read()
except ValueError as e:
    print(e)
try:
    open([1])
except TypeError as e:
    print(e)
print(isinstance(FileNotFoundError('x'), OSError), issubclass(FileNotFoundError, OSError))
open('missing.txt')

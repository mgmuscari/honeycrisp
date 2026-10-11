# T3 U2: exceptions and generators: a raise inside one reaches its
# consumer (and finishes it); one caught inside goes on yielding; a
# caught raise in a for body over a generator leaves it running.
def gen():
    yield 1
    yield 2
    1 // 0
    yield 3
g = gen()
out = []
try:
    for x in g:
        out.append(x)
except ZeroDivisionError as e:
    out.append('caught')
print(out, list(g))
def safe():
    for i in range(4):
        try:
            if i == 2:
                raise ValueError(i)
            yield i
        except ValueError as e:
            yield 'skipped'
print(list(safe()))
def counter():
    n = 0
    while n < 3:
        n += 1
        yield n
c = counter()
for v in c:
    try:
        if v == 2:
            raise KeyError(v)
        print('got', v)
    except KeyError as k:
        print('caught in body', k)
print('after', list(c))
def outer():
    yield from inner()
def inner():
    yield 'a'
    raise IndexError('from inner')
try:
    print(list(outer()))
except IndexError as e:
    print('through yield from:', e)
def fin():
    try:
        yield 1
        yield 2
    finally:
        print('gen finally')
print(list(fin()))
it = iter([1, 2])
try:
    while True:
        print(next(it))
except StopIteration:
    print('exhausted')
def keyf(x):
    if x == 3:
        raise ValueError('bad key')
    return -x
try:
    sorted([1, 2, 3], key=keyf)
except ValueError as e:
    print('key raised', e)
print(sorted([1, 2], key=keyf))
try:
    print(max([], default=None), min(x for x in []))
except ValueError as e:
    print('empty', e)

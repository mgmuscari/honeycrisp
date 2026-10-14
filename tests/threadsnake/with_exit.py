# U16: with (mailbox #8 Root 1, #9, #43): __exit__ on the end, a return,
# break, continue and an exception, which a true answer swallows.
class CM:
    def __init__(self, name, swallow=False, val=None):
        self.name = name
        self.swallow = swallow
        self.val = val
    def __enter__(self):
        print('enter', self.name)
        if self.val is None:
            return self
        return self.val
    def __exit__(self, t, e, tb):
        print('exit', self.name, None if t is None else t.__name__, e)
        return self.swallow

with CM('a') as c:
    print('body', c.name)
try:
    with CM('b'):
        raise ValueError('v')
except ValueError as e:
    print('out', e)
with CM('c', 1):
    raise KeyError('k')
print('after c')
def f():
    with CM('d'):
        return 'ret'
print(f())
for i in range(3):
    with CM('e' + str(i)):
        if i == 0:
            continue
        if i == 1:
            break
        print('never')
print('loop done')
with CM('f') as x, CM('g') as y:
    print(x.name, y.name)
try:
    with CM('h1'), CM('h2'):
        raise IndexError('i')
except IndexError:
    print('caught h')
with CM('h3', True), CM('h4'):
    raise IndexError('j')
print('h3 swallowed it')

class BadEnter:
    def __enter__(self):
        raise RuntimeError('enter failed')
    def __exit__(self, *a):
        print('never exits')
try:
    with BadEnter():
        print('never')
except RuntimeError as e:
    print('enter raised', e)

class A:
    def __enter__(self):
        return 1
class B:
    def __exit__(self, *a):
        pass
for m in (1, A(), B()):
    try:
        with m:
            print('never')
    except TypeError as e:
        print(e)

# #9's pin, both forms: the unpacking of what __enter__ gave raises
class It:
    def __iter__(self):
        raise ValueError('iter raised')
with CM('u1', True, It()) as (a, b):
    print('never')
print('u1 done')
def gen():
    raise ValueError('gen raised')
    yield 1
with CM('u2', True, gen()) as (a, b):
    print('never')
print('u2 done')
class O:
    def getp(self):
        return 0
    def setp(self, v):
        raise AttributeError('no p for you')
    p = property(getp, setp)
o = O()
with CM('p', True, 5) as o.p:
    print('never')
print('p done')

class Loud:
    def __enter__(self):
        return self
    def __exit__(self, t, e, tb):
        raise KeyError('from exit')
try:
    with Loud():
        raise ValueError('body')
except KeyError as k:
    print('exit raised', k, 'context', repr(k.__context__))
def g():
    with CM('y'):
        yield 1
        yield 2
print(list(g()))
def h():
    for i in range(2):
        with CM('n' + str(i)), CM('m' + str(i)):
            if i:
                return i
print(h())
with CM('last') as z:
    pass
print(z.name)
with CM('uncaught'):
    raise NameError('the end')

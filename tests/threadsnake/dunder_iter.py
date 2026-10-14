# T4 U10: the iteration protocol: __iter__ at GET_ITER and in iter(),
# __next__ at FOR_ITER and in next(), a StopIteration from __next__ ending
# the loop; an instance iterable everywhere a generator goes natively.
class Count:
    def __init__(self, n):
        self.n = n
    def __iter__(self):
        return CountIt(self.n)
class CountIt:
    def __init__(self, n):
        self.i, self.n = 0, n
    def __iter__(self):
        return self
    def __next__(self):
        if self.i >= self.n:
            raise StopIteration
        self.i += 1
        return self.i
for x in Count(3):
    print(x, end=' ')
print()
print(list(Count(4)), tuple(Count(2)), sorted(Count(3), key=lambda v: -v), sum(Count(4)))
print(set(Count(3)) == {1, 2, 3}, dict.fromkeys(Count(2)), max(Count(5)), min(Count(5)), any(Count(0)), all(Count(2)))
a, b, c = Count(3)
print(a, b, c, [y * 2 for y in Count(3)], ', '.join(str(v) for v in Count(3)))
print(*Count(3), sep='+')
print(2 in Count(3), 7 in Count(3), list(enumerate(Count(2))), list(zip(Count(2), 'ab')))
it = iter(Count(2))
print(next(it), next(it), next(it, 'done'))
try:
    next(it)
except StopIteration:
    print('stop')
class Gen:
    def __iter__(self):
        yield 'g1'
        yield 'g2'
print(list(Gen()), [z for z in Gen()])
for z in Gen():
    print(z, end=' ')
print()
def deleg():
    yield from Count(2)
    yield from Gen()
print(list(deleg()))
# a StopIteration raised part-way through __next__, and an early break
class Stops:
    def __iter__(self):
        return self
    def __next__(self):
        raise StopIteration('early')
for q in Stops():
    print('never')
print('after', list(Stops()))
for x in Count(5):
    if x == 2:
        break
print('broke at', x)
def t(f):
    try:
        print(f())
    except TypeError as e:
        print('TypeError', e)
class BadIter:
    def __iter__(self):
        return 5
class NoNext:
    def __iter__(self):
        return self
class Plain:
    pass
t(lambda: iter(BadIter()))
t(lambda: [x for x in BadIter()])
t(lambda: iter(NoNext()))
t(lambda: list(Plain()))
t(lambda: next(Plain()))
t(lambda: [x for x in Plain()])
t(lambda: 1 in Plain())
# other exceptions from __next__ propagate
class Raises:
    def __iter__(self):
        return self
    def __next__(self):
        raise ValueError('inner')
try:
    for x in Raises():
        pass
except ValueError as e:
    print('ValueError', e)
# nested loops over instances, and a loop inside __next__
class Twice:
    def __init__(self, xs):
        self.xs = xs
        self.k = 0
    def __iter__(self):
        return self
    def __next__(self):
        if self.k >= len(self.xs):
            raise StopIteration
        s = 0
        for v in Count(self.xs[self.k]):
            s += v
        self.k += 1
        return s
print([(i, j) for i in Count(2) for j in Twice([1, 3])])
# #42: an op the prelude does over an instance iterable re-runs past its
# own start, so an exception from inside is looked up at the op itself
class G:
    def __iter__(self):
        raise ValueError('from __iter__')
try:
    for (a, b) in [G()]:
        pass
except ValueError as e:
    print('caught', e)
try:
    a, b = G()
except ValueError as e:
    print('caught', e)
def unpack_first():
    try:
        x, y = G()
    except ValueError:
        return 'first instruction caught'
print(unpack_first())

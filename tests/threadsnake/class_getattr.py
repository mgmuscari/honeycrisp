# T4 U4b (#18): getattr, hasattr, setattr and delattr, on instances,
# classes, functions and builtins, with CPython's errors.
class E: pass
e = E()
tests = [lambda: getattr(e), lambda: getattr(e, 'a', 1, 2), lambda: getattr(e, 3), lambda: getattr(e, 'zz'),
  lambda: hasattr(e), lambda: hasattr(e, 3), lambda: setattr(e, 'x'), lambda: setattr(e, 3, 1), lambda: delattr(e),
  lambda: delattr(e, 'nope'), lambda: setattr([], 'x', 1), lambda: delattr([], 'append'), lambda: setattr(3, 'real', 1),
  lambda: getattr(e, 'x', default=1), lambda: setattr(E, 'k', 1), lambda: delattr(E, 'k'), lambda: delattr(E, 'k'),
  lambda: getattr(E, 'nope'), lambda: setattr(len, 'x', 1)]
for t in tests:
    try:
        print(t())
    except Exception as x:
        print(type(x).__name__, x)
print(getattr([1], 'append')(2), getattr(3, 'real'), hasattr(str, 'lower'), getattr(str, 'lower'))
l = [1]
getattr(l, 'append')(5)
print(l, getattr('AbC', 'lower')())
print(hasattr(e, '__class__'), getattr(e, '__class__'), hasattr(3, 'imag'))
def f(): pass
setattr(f, 'tag', 5); print(f.tag, getattr(f, 'tag'), hasattr(f, 'tag')); delattr(f, 'tag'); print(hasattr(f, 'tag'))
class A:
    k = 1
    def m(self):
        return 'm'
class B(A):
    pass
b = B()
setattr(b, 'q', 2)
print(getattr(b, 'k'), getattr(b, 'q'), getattr(b, 'm')(), hasattr(B, 'm'), getattr(B, 'nope', None))
setattr(A, 'k', 10)
print(b.k, getattr(b, 'k'))
delattr(A, 'k')
print(hasattr(b, 'k'), hasattr(b, 'q'))
names = ['n' + str(i) for i in range(5)]
for i, n in enumerate(names):
    setattr(b, n, i * i)
print([getattr(b, n) for n in names])
class P:
    def __init__(self):
        self.calls = 0
    def bump(self):
        self.calls += 1
        raise AttributeError('inside')
p = P()
print(getattr(p, 'missing', 'd'), hasattr(p, 'missing'))

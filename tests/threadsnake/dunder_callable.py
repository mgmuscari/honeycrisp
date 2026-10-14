# callable() (mailbox #48): functions, lambdas, bound methods, builtins,
# methods of builtin types, types, exception classes, classes, and
# instances whose class has __call__; not ints, strings, containers,
# instances without __call__, generators or exceptions.
def f(): pass
class A:
    def m(s): pass
class C:
    def __call__(s, x): return x + 1
class D(C): pass
def g():
    yield 1
print(callable(f), callable(lambda: 0), callable(A().m), callable(A.m))
print(callable(len), callable(print), callable([].append), callable(list.append))
print(callable(int), callable(list), callable(type(None)), callable(ValueError))
print(callable(A), callable(C), callable(object))
print(callable(C()), callable(D()), D()(4))
print(callable(A()), callable(1), callable('s'), callable([f]), callable(None))
print(callable(g()), callable(ValueError()), callable(staticmethod(f)), callable(property()))
c = C()
c.__call__ = None
print(callable(c))
try:
    callable()
except TypeError as e: print(e)
try:
    callable(1, 2)
except TypeError as e: print(e)

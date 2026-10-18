# dir(), __builtins__ and locals() (the agent's introspection): the names
# without a leading underscore are CPython's. (CPython's objects carry
# dunders Threadsnake's don't list: docs/threadsnake-deviations.md.)
def pub(names):
    return [n for n in names if not n.startswith('_')]
class Base:
    kind = 'base'
    def hello(self):
        return 'hi'
class Thing(Base):
    def __init__(self, n):
        self.n = n
    def size(self):
        return self.n
t = Thing(3)
x = 1
print(pub(dir()))
print(pub(dir(t)))
print(pub(dir(Thing)), pub(dir(Base)))
print(pub(dir([])), pub(dir(list)) == pub(dir([])))
print(pub(dir({})))
print(pub(dir(set())))
print(pub(dir(frozenset())))
print(pub(dir(())))
print(pub(dir(len)), pub(dir(t.size)))
print(dir() == sorted(dir()), dir(t) == sorted(dir(t)))
print('len' in dir(__builtins__), 'ValueError' in dir(__builtins__), 'print' in vars(__builtins__))
print('dir' in dir(__builtins__), 'locals' in vars(__builtins__), 'True' in dir(__builtins__))
print(__builtins__.len is len, __builtins__.ValueError is ValueError, __builtins__.__name__)
print(dir(__builtins__) == sorted(dir(__builtins__)))
def f(a, b=2):
    c = a + b
    return locals()
print(f(1))
def g(p):
    q = p
    return dir()
print(g(0))
print(locals() is globals())
def outer():
    v = 1
    def inner(w):
        y = v + w
        return sorted(locals())
    return inner(2)
print(outer())
def shadow():
    __builtins__ = 'mine'
    return __builtins__
print(shadow(), type(__builtins__).__name__)
try:
    dir(1, 2)
except TypeError as e:
    print('TypeError:', e)

# T4 U3b (mailbox #16): a name a class body binds is its namespace's, not
# the enclosing function's; nonlocal in a class body; docstrings; a
# generator __init__; read-only class attributes.
x = 'g'
def f():
    x = 1
    class A:
        y = x
        x = 2
        z = x
    return A.y, A.z, x
print(f())
def f2():
    w = 1
    class A:
        try:
            y = w
        except NameError as e:
            y = 'NameError: ' + str(e)
        w = 2
    return A.y
print(f2())
def h():
    n = 0
    class C:
        nonlocal n
        n = 5
        k = n + 1
    return n, C.k
print(h())
class G:
    global gg
    gg = 'set by class'
    q = gg
print(gg, G.q)
def g():
    v = 'outer'
    class B:
        u = v
        def m():
            return v
    v = 'later'
    return B.u, B.m()
print(g())
class Doc:
    'the doc'
    n = 1
    def meth(self):
        """method doc""" " and more"
        return 1
class NoDoc:
    x = 1
    'late'
def fd():
    'fdoc'
def nd():
    1
    'not doc'
print(Doc.__doc__, Doc.meth.__doc__, Doc().meth.__doc__, fd.__doc__)
print(NoDoc.__doc__, nd.__doc__, (lambda: 0).__doc__)
class Gen:
    def __init__(self):
        yield 1
def five():
    return 5
try:
    Gen()
except TypeError as e:
    print(e)
print(five(), five() + 1)
class C:
    pass
for name in ['__name__', '__qualname__', '__bases__', '__mro__', '__module__', '__doc__']:
    try:
        exec('del C.' + name)
        print('del ok', name)
    except Exception as e:
        print(type(e).__name__, e)
for name, v in [('__mro__', ()), ('__bases__', ()), ('__name__', 3), ('__bases__', 5)]:
    try:
        exec('C.' + name + ' = v')
        print('set ok', name)
    except Exception as e:
        print(type(e).__name__, e)

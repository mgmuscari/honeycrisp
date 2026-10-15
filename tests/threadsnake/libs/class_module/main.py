# T6a U6b (#26): a class's __module__ is its defining module's __name__
# (its globals', as a class body reads it); a dict without one gives
# 'builtins', as CPython's __builtins__ does. An uncaught exception of a
# module's class prints its module. ImportError carries .name and .path.
import lib
print(lib.K, lib.K.__module__, repr(lib.K()).split(' object')[0])
class M:
    pass
print(M, M.__module__, repr(M()).split(' object')[0])
g = {'__name__': 'fake'}
exec('class C:\n    pass\n', g)
print(g['C'], g['C'].__module__)
h = {}
exec('class D:\n    pass\nprint(__name__)\n', h)
print(h['D'].__module__, h['D'])
print(type('T', (), {}).__module__, lib.make_type().__module__, lib.make_type())
class N:
    __module__ = 'elsewhere'
print(N, N.__module__)
try:
    import missing_mod
except ImportError as e:
    print(type(e).__name__, e.name, e.path)
try:
    from lib import nope
except ImportError as e:
    print(e.name, e.path.endswith('lib.py'))
print(getattr(lib, '__fi' + 'le__', 'gone').endswith('lib.py'), getattr(lib, 'n' + 'o', 'gone'))
e = ImportError('x', name='n', path='p')
print(e.name, e.path, e.args, ImportError('y').name, ModuleNotFoundError().path)
try:
    ImportError('x', other=1)
except TypeError as t:
    print(t)
raise lib.Err('u')

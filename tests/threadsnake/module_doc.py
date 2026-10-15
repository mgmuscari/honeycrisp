"""A program's docstring is its module's __doc__."""
# T6a U11: a module's first statement, a str alone, is its __doc__; a
# module without one has __doc__ None.
print(__doc__)
g = {}
exec('"""Set by exec."""\ny = 1\n', g)
print(g['__doc__'], g['y'])
h = {}
exec('y = 1\n"""not first"""\n', h)
print('__doc__' in h)

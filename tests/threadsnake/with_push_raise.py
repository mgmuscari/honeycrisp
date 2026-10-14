# U16c (#58.1): a raise made while a with op pushes its dunder's frame
# (here a wrong arity) is the op's, not the with region's: __exit__
# doesn't run for __enter__'s, and __exit__'s leaves no stale exception.
class BadEnter:
    def __enter__(self, extra):
        return self
    def __exit__(self, *a):
        print('exit ran', a[0])
        return True
try:
    with BadEnter():
        print('never')
except TypeError as e:
    print('enter:', e)
class BadExit:
    def __enter__(self):
        return self
    def __exit__(self):
        return True
try:
    with BadExit():
        raise ValueError('body')
except TypeError as e:
    print('exit:', e, repr(e.__context__))
try:
    raise KeyError('k')
except KeyError as k:
    print('context after:', repr(k.__context__))
try:
    with BadExit():
        pass
except TypeError as e:
    print('exit, no error:', e, repr(e.__context__))

# An exception of a class's own (U15, docs/threadsnake-deviations.md): an
# exception's own fields can't be set; a generator's throw(C) needs C()
# when C has an __init__ of its own; an uncaught one's line (and a pause's
# message) print its args as BaseException's str() does, never its class's
# __str__ (#5.3).
# iigs: Threadsnake can't set or delete an exception's 'args'
# iigs: ('a',)
# iigs: Threadsnake takes C() here, not C, when C has an __init__ of its own
# iigs: custom
# iigs: U: a
class E(Exception):
    def __init__(self, m='dflt'):
        super().__init__(m)
e = ValueError('a')
try:
    e.args = ('b',)
except AttributeError as x:
    print(x)
print(e.args)
def g():
    yield 1
it = g()
next(it)
try:
    it.throw(E)
except Exception as x:
    print(x)
class U(Exception):
    def __str__(self):
        return 'custom'
print(str(U('a')))
raise U('a')

# An exception of a class's own (U15, docs/threadsnake-deviations.md): an
# exception's own fields can't be set; an uncaught one's line (and a
# pause's message) print its args as BaseException's str() does, never its
# class's __str__ (#5.3). Until U15b, loud: raise C when C has an __init__
# of its own, and an exception class with other dunders.
# iigs: TypeError raise C, a class with an __init__ of its own, runs from T4 U15b (raise C() runs now)
# iigs: Threadsnake can't set or delete an exception's 'args'
# iigs: ('a',)
# iigs: an exception class's dunders but __init__, __str__ and __repr__ run from T4 U15b
# iigs: custom
# iigs: U: a
class E(Exception):
    def __init__(self, m='dflt'):
        super().__init__(m)
try:
    raise E
except Exception as x:
    print(type(x).__name__, x)
e = ValueError('a')
try:
    e.args = ('b',)
except AttributeError as x:
    print(x)
print(e.args)
try:
    class Q(Exception):
        def __eq__(self, o):
            return True
    print(Q(1) == Q(2))
except TypeError as x:
    print(x)
class U(Exception):
    def __str__(self):
        return 'custom'
print(str(U('a')))
raise U('a')

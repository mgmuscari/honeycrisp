# The dispatch table's NOPL method-call line (#51.2): a list's sort(),
# index(), count(), remove() and a dict's or set's one-key methods meet an
# instance's dunder in bytecode only when called as x.m(...) (CALL_METHOD,
# whose call the prelude takes again). Called another way (list.sort(l),
# f = l.sort; f(), l.sort(**opts)) they are SystemError, loud rather than
# a wrong answer. CPython runs them all.
# iigs: loud loud loud loud loud
class A:
    def __init__(s, v):
        s.v = v
    def __lt__(s, o):
        return s.v < o.v
    def __eq__(s, o):
        return s.v == o.v
    def __hash__(s):
        return s.v
def t(f):
    try:
        f()
        return 'ok'
    except SystemError:
        return 'loud'
l = [A(2), A(1)]
f = l.sort
d = {}
d[A(1)] = 1
g = d.get
print(t(lambda: list.sort(l)), t(f), t(lambda: l.sort(**{'reverse': True})),
      t(lambda: list.index(l, A(1))), t(lambda: g(A(1))))

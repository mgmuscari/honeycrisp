# The dispatch table's NOPL method-call line (#51.2): a list's sort(),
# index(), count(), remove() and a dict's or set's methods meet an
# instance's dunder in bytecode when called as x.m(...) or type.m(x, ...)
# (CALL_METHOD, whose call the prelude takes again; U14b: list.sort(l)
# too). Through a bound method object (f = l.sort; f()) or with **opts
# they are SystemError, loud rather than a wrong answer. CPython runs
# them all.
# iigs: ok loud loud ok loud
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

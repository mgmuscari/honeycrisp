# The dispatch table's NOPL hash line (U14b): a dict's view in a set
# operator (keys() & s, items() | s, keys() == s, ...), type(name, bases,
# ns) with ns keyed by an instance whose class has __hash__, and
# isdisjoint()/issuperset() given an iterator of them (they may stop
# part-way, so it can't be taken again) are SystemError, loud rather than
# a wrong answer. Everything else a dict or set does with such a key runs
# its __hash__ and __eq__ as CPython's.
# iigs: loud loud loud loud loud loud
# iigs: loud
class P:
    def __init__(s, x): s.x = x
    def __hash__(s): return hash(s.x)
    def __eq__(s, o): return isinstance(o, P) and s.x == o.x
def t(f):
    try:
        f()
        return 'ok'
    except SystemError:
        return 'loud'
d = {}
d[P(1)] = 1
u = set()
u.add(P(1))
print(t(lambda: d.keys() & u), t(lambda: d.items() | {(P(2), 2)}), t(lambda: d.keys() - u), t(lambda: d.keys() ^ u),
      t(lambda: u.isdisjoint(iter([P(2)]))), t(lambda: u.issuperset(iter([P(1)]))))
class K:
    def __hash__(s):
        return hash('__module__')
    def __eq__(s, o):
        return False
print(t(lambda: type('X', (), {K(): 1})))

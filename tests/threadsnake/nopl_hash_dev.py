# The dispatch table's NOPL hash line (U14a): an instance whose class has
# __hash__ goes through the prelude in d[k], d[k] = v, del d[k], in, get,
# pop, setdefault, add, remove, discard and hash(); everywhere else a dict
# or set meets one (displays, comprehensions, dict(), set(),
# frozenset(), fromkeys, update, copy, the set methods and operators) it
# is SystemError until U14b, loud rather than a wrong answer. CPython
# calls __hash__.
# iigs: loud loud loud loud loud loud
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
u = set()
u.add(P(1))
print(t(lambda: {P(1): 'a'}), t(lambda: {P(1)}), t(lambda: {p: 1 for p in [P(2)]}),
      t(lambda: set([P(1)])), t(lambda: {}.update([(P(1), 1)])), t(lambda: u.union([P(2)])))

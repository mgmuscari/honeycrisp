# The dispatch table's NOPL lines for hashing and ordering (U12): a class's
# __hash__ isn't called for a dict key or set member yet (U14: an instance
# hashes by identity), and native ordering (sorted, min, list.sort) needs a
# frame it can't restart into (U13: SystemError), and sum() doesn't call
# __radd__ (TypeError). CPython calls them.
# iigs: False 2
# iigs: loud loud loud TypeError
class P:
    def __init__(s, x): s.x = x
    def __hash__(s): return hash(s.x)
    def __eq__(s, o): return isinstance(o, P) and s.x == o.x
print(P(1) in {P(1): 'a'}, len({P(2), P(2)}))
class L:
    def __lt__(s, o): return True
    def __radd__(s, o): return 0
def t(f):
    try:
        f()
        return 'ok'
    except TypeError:
        return 'TypeError'
    except SystemError:
        return 'loud'
print(t(lambda: sorted([L(), L()])), t(lambda: min(L(), L())), t(lambda: [L(), L()].sort()), t(lambda: sum([L()])))

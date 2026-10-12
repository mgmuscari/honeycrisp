# The dispatch table's NOPL hash line: a class's __hash__ isn't called for
# a dict key or set member yet (U14: an instance hashes by identity), and
# a class with __eq__ but no __hash__ is still hashable (CPython makes it
# unhashable). CPython calls __hash__, and raises TypeError.
# iigs: False 2
# iigs: hashed hashed
class P:
    def __init__(s, x): s.x = x
    def __hash__(s): return hash(s.x)
    def __eq__(s, o): return isinstance(o, P) and s.x == o.x
print(P(1) in {P(1): 'a'}, len({P(2), P(2)}))
class E:
    def __eq__(s, o): return True
def t(f):
    try:
        f()
        return 'hashed'
    except TypeError:
        return 'TypeError'
d = {}
def put():
    d[E()] = 1
print(t(lambda: {E()}), t(put))

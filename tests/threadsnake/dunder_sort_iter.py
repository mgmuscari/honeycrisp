# T4 U13b (#51.1): sorted(), min(), max() and sum() over a native iterator
# of instances: the iterator is drained into a list first, which the
# prelude's bytecode can take again.
class B:
    def __init__(s, v):
        s.v = v
    def __lt__(s, o):
        print('lt', s.v, o.v)
        return s.v < o.v
    def __add__(s, o):
        print('add', s.v, o.v)
        return B(s.v + o.v)
    def __repr__(s):
        return 'B' + str(s.v)
print(sorted(reversed([B(2), B(1)])))
print(sorted(iter([B(3), B(1), B(2)]), reverse=True))
print(sum(iter([B(1), B(2)]), B(0)))
print(min(iter([B(5), B(4)])), max(reversed([B(5), B(4)])))
it = iter([B(1), B(0)])
print(sorted(it), list(it))
d = {B(1): 1, B(0): 0}
print(sorted(d), min(d.keys()), max(iter(d)))
# a range's or a str's iterator is never drained: no instance can be in it,
# and the list could be huge (U14c)
print(sum(iter(range(20000))) == 199990000, max(iter('threadsnake')), sorted(reversed(range(3))))

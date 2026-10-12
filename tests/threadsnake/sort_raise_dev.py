# list.sort() works on a copy and writes it back at the end (what makes it
# restartable, T4 U13), so a __lt__ that raises part-way leaves the list
# as it was. CPython sorts in place and leaves it partly sorted, which
# Python's docs allow ("likely be left in a partially modified state";
# #52).
# iigs: TypeError [3, 1, 4, 5, 2, 0]
class K:
    n = 0
    def __init__(s, v):
        s.v = v
    def __lt__(s, o):
        K.n += 1
        if K.n == 6:
            raise TypeError('no')
        return s.v < o.v
    def __repr__(s):
        return str(s.v)
l = [K(3), K(1), K(4), K(5), K(2), K(0)]
try:
    l.sort()
except TypeError:
    print('TypeError', l)

# From 64 items an instance sort calls __lt__ in another order (and a
# different number of times) from CPython's timsort, which finds natural
# runs and gallops; the result is the same, stably (#6 Q2, U13). Below 64
# the calls are CPython's own (dunder_sort.py).
# iigs: True 442
class Q:
    n = 0
    def __init__(s, k, i):
        s.k = k
        s.i = i
    def __lt__(s, o):
        Q.n += 1
        return s.k < o.k
w = [Q((i * 37) % 11, i) for i in range(80)]
r = sorted(w)
print([q.i for q in r] == sorted(range(80), key=lambda i: ((i * 37) % 11, i)), Q.n)

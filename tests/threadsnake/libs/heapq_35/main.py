# T7a U5: CPython 3.13.15's Lib/heapq.py, byte for byte, imported from an
# 800K disk in the 3.5" drive (no 5.25" disk: the root is the 3.5").
# disk: 3.5
import heapq

h = []
for v in [5, 3, 8, 1, 9, 2, 7, 4, 6, 0]:
    heapq.heappush(h, v)
print(h)
print([heapq.heappop(h) for _ in range(len(h))])

a = [9, 1, 8, 2, 7, 3, 6, 4, 5]
heapq.heapify(a)
print(a, a[0])
print(heapq.heappushpop(a, 0), heapq.heapreplace(a, 10), a)

# (heapq.merge isn't called: it takes iter(it).__next__, a bound
# __next__ on a list iterator, which Threadsnake doesn't have yet. The
# whole module still compiles and loads.)

data = [(3, 'c'), (1, 'a'), (4, 'd'), (1, 'b'), (5, 'e'), (9, 'f'), (2, 'g')]
print(heapq.nsmallest(3, data))
print(heapq.nlargest(3, data))
print(heapq.nsmallest(2, data, key=lambda t: t[1]))
print(heapq.nlargest(1, [4, 1, 3]), heapq.nsmallest(0, [1]), heapq.nlargest(5, [2, 1]))

words = 'the quick brown fox jumps over the lazy dog'.split()
print(heapq.nlargest(3, words, key=len))

def heapsort(it):
    h = []
    for v in it:
        heapq.heappush(h, v)
    return [heapq.heappop(h) for _ in range(len(h))]

print(heapsort([31, 4, 15, 9, 26, 5, 35, 8, 97, 93, 23, 84, 62, 64, 33]))
print(heapq.__name__, heapq.__file__.endswith('heapq.py'), len(heapq.__all__))
# (heappop([]) isn't printed: CPython runs its C _heapq, whose message
# differs from heapq.py's own fallback, which is what the IIgs runs.)

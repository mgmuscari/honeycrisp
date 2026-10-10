# Fewer than 64 items: CPython's count_run and binary insertion, so
# stability and ties come out as CPython's (keys from tuples' first items).
def first(p):
    return p[0]
pairs = [(3, "a"), (1, "b"), (3, "c"), (2, "d"), (1, "e"), (3, "f"), (2, "g")]
print(sorted(pairs, key=first), sorted(pairs, key=first, reverse=True))
print(sorted([5, 5, 4, 4, 3, 3, 3, 2]), sorted([1, 1, 1]), sorted([2, 1]), sorted([1, 2]))
xs = [9, 8, 8, 7, 7, 7, 1, 2, 3, 3, 0]
xs.sort()
print(xs)
ys = ["pear", "apple", "fig", "apple", "kiwi"]
ys.sort(reverse=True)
print(ys, sorted("the quick brown fox"))
print(sorted(list(range(63, 0, -1)))[:5], sorted([-1, -1073741824, 1073741823, 0]))

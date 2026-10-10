# Sets and frozensets: displays, set(), frozenset(), membership,
# equality, and the order a set of ints iterates in (CPython's table).
s = {5, 3, 1, 9, 17, 33, -1, -8, 100, 1000}
print(s, len(s), 17 in s, 18 in s, -1 in s)
print(set(), frozenset(), set([3, 1, 2, 1, 3]), frozenset(range(5)))
print(set(range(0, 200, 7)), set(range(-50, 50, 9)))
print(set("abcabc") == {"a", "b", "c"}, len(set("mississippi")))
print({1, 2} == {2, 1}, {1, 2} == frozenset({1, 2}), {1} == {1, 2}, set() == frozenset())
print({1, True, 1}, {0, False}, {None, 0} == {0, None})
f = frozenset([3, 4])
g = {f: "fs", frozenset(): "empty"}
print(g[frozenset([4, 3])], g[frozenset()], f in {frozenset({3, 4})})
print(frozenset(f) is f, hash(f) == hash(frozenset([4, 3])))
for x in {10, 20, 30}:
    print(x)
a, b, c = {7, 8, 9}
print(a, b, c)
print(list({64, 32, 16, 8, 4, 2, 1}), tuple({-3, -2, -1}))
print(set({4: "a", 2: "b", 9: "c"}), set(set([12, 4, 20, 36])))
print(set([100000, 7, 300000000, -5, 1]), frozenset([4, 16, 64]))
t = {(1, 2), (1, 2), (2, 1)}
print(len(t), (1, 2) in t, (2, 2) in t)

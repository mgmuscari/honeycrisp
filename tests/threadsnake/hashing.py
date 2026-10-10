# hash(): ints as CPython (hash(-1) is -2), equal values hash equal.
print(hash(0), hash(1), hash(-1), hash(-2), hash(12345), hash(-1073741824))
print(hash(True), hash(False), hash(1) == hash(True))
print(hash("ab") == hash("a" + "b"), hash((1, "x")) == hash((1, "x")), hash(()) == hash(()))
print(hash(frozenset([1, 2])) == hash(frozenset([2, 1])), hash(range(0)) == hash(range(5, 5)))
print(hash(range(1, 10, 2)) == hash(range(1, 11, 2)), hash(slice(1, 2)) == hash(slice(1, 2)))
d = {}
d[(1, 2)] = "a"
d[(1, 2)] = "b"
d["xy"] = 1
d["x" + "y"] = 2
d[range(3)] = 3
d[range(0, 3)] = 4
print(d)

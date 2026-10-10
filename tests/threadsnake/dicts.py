# Dicts: displays, item get/set/del, insertion order (kept through
# deletion and growth), membership, equality, repr, dict().
d = {"one": 1, "two": 2, 3: "three"}
print(d, len(d), d["two"], d[3])
d["four"] = 4
d[3] = "THREE"
print(d)
del d["one"]
print(d, "one" in d, "two" in d, 5 not in d)
d["one"] = 1
print(d)
e = {}
for i in range(40):
    e[i * 7 % 23] = i
print(e)
for k in e:
    if k > 15:
        print(k, e[k])
for i in range(0, 40, 2):
    del e[i * 7 % 23]
print(e, len(e))
print({1: 2} == {1: 2}, {1: 2} == {1: 3}, {1: 2} != {2: 1}, {} == {}, {1: [1, 2]} == {1: [1, 2]})
print({"a": 1, "b": 2} == {"b": 2, "a": 1}, {1: 2} == [1])
print({True: "t"}, {1: "a", True: "b"}, {0: "z", False: "f"})
n = {(1, 2): "pair", None: "none", "s": {"inner": [1, {2: 3}]}}
print(n[(1, 2)], n[None], n["s"]["inner"][1][2], n)
r = {}
r[1] = r
print(r)
print(dict(), dict({1: 2, 3: 4}), dict([(1, 2), [3, 4], "ab"]), dict([]))
print(dict([("x", 1), ("x", 2)]), list({5: 0, 1: 0, 3: 0}), tuple({"q": 1}))
a, b = {"k1": 1, "k2": 2}
print(a, b)
big = {}
for i in range(300):
    big[str(i)] = i
print(len(big), big["299"], big["0"], "150" in big)
print({1: 2}[True], {(1, (2, 3)): 4}[(1, (2, 3))])

# Dict methods and views.
d = {"a": 1, "b": 2, "c": 3}
print(d.keys(), d.values(), d.items(), {}.items())
print(list(d.keys()), list(d.values()), list(d.items()), len(d.items()))
for k, v in d.items():
    print(k, v)
print("a" in d.keys(), "z" in d.keys(), ("b", 2) in d.items(), ("b", 3) in d.items())
print(3 in d.values(), 4 in d.values(), [1] in d.values())
print(d.keys() == {"a", "b", "c"}, d.items() == {("a", 1), ("b", 2), ("c", 3)})
print(d.keys() == d.keys(), d.values() == d.values(), d.keys() == ["a"], not {}.keys())
k = d.keys()
d["e"] = 5
print(k, len(k))
print(d.get("a"), d.get("z"), d.get("z", 0), d.setdefault("q", []), d.setdefault("a", 9))
print(d)
print(d.pop("q"), d.pop("zz", "dflt"), d)
print(d.popitem(), d)
c = d.copy()
c["new"] = 1
print(d, c, c is d)
d.update({"x": 10}, y=20)
d.update([("z", 26)])
d.update(w=23)
print(d)
d.clear()
print(d, len(d))
d["again"] = 1
print(d)
print(dict(a=1, b=2), dict([(1, 2)], c=3), dict({1: 2}, x=0))
counts = {}
for ch in "mississippi":
    counts[ch] = counts.get(ch, 0) + 1
print(counts)
groups = {}
for w in ["apple", "avocado", "banana", "blueberry", "cherry"]:
    groups.setdefault(w[0], []).append(w)
print(groups)
inv = {v: k for k, v in counts.items()}
print(inv)
big = {i: i * i for i in range(100)}
for i in range(0, 100, 3):
    big.pop(i)
print(len(big), big.popitem(), len(big.keys()))

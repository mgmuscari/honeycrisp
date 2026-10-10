# key= for sorted, list.sort, min and max (mailbox #23)
words = ["banana", "Apple", "cherry", "date", "Fig", "elderberry"]
print(sorted(words, key=len), sorted(words, key=len, reverse=True))
def last(s):
    return s[-1]
print(sorted(words, key=last), min(words, key=len), max(words, key=len), max(words, key=last))
calls = []
def k(x):
    calls.append(x)
    return -x
print(sorted([3, 1, 2], key=k), calls)
xs = [5, 3, 8, 1]
print(xs.sort(key=k), xs, xs.sort(key=None), xs)
pairs = [(1, "b"), (0, "a"), (1, "a"), (0, "b")]
def first(p):
    return p[0]
print(sorted(pairs, key=first), sorted(pairs, key=first, reverse=True))
print(min([], key=len, default="none"), max([[1, 2], [3]], key=len), min(3, 1, 2, key=k), max("abc", "de", key=len))
print(sorted(range(-5, 5), key=abs))
d = {"x": 3, "y": 1, "z": 2}
print(sorted(d, key=d.get), max(d, key=d.get), min(d.items(), key=last))
ys = list(range(20))
ys.sort(key=k, reverse=True)
print(ys[:5], len(calls))
print(sorted([], key=k), sorted([7], key=k), min([7], key=k), sorted("hello", key=ord))

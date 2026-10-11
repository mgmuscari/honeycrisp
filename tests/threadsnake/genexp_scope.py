# A generator expression is its own scope (mailbox #22): its first
# iterable is taken at once, in the enclosing scope; the rest runs
# inside it, lazily; its targets are its own.
it = [1]
g = (x for x in it)
it = [2]
print(list(g))
print([f() for f in (lambda: i for i in range(3))])
fs = list(lambda: i for i in range(3))
print([f() for f in fs])
x = "outer"
print(list(x for x in "ab"), x)

def f(n):
    k = 10
    return list(i + k for i in range(n) if i % 2)
print(f(6))

def lazy():
    print("made")
    for i in range(3):
        print("give", i)
        yield i

g = (v * 10 for v in lazy())
print("before")
print(next(g))
print(list(g))

print(list((a, b) for a in range(3) for b in range(a)))
print(list(c for row in ["ab", "cd"] if row != "cd" for c in row))
print(sum(i * i for i in range(10)), max(len(w) for w in ["a", "bcd", "ef"]))
print("-".join(str(i) for i in range(3)))
print(dict((k, len(k)) for k in ["xy", "z"]))
print(sorted((y for y in [3, 1, 2]), reverse=True))
print(any(c == "b" for c in "abc"), all(c < "c" for c in "abc"))
print(type(x for x in []))
print(list(enumerate(x * x for x in range(3))))
print(dict(enumerate(x * x for x in range(3))))
print(list(zip([1, 2, 3], (x for x in "ab"))))
print(list(zip((x for x in "ab"), [1, 2, 3])))
for a, b in zip(range(3), (c for c in "xyz")):
    print(a, b)

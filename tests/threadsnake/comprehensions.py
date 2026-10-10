# List, set and dict comprehensions, compiled inline (PEP 709): their
# targets are hidden locals, so nothing leaks out.
print([x * x for x in range(6)])
print([x for x in range(20) if x % 3 == 0 if x % 2 == 0])
print([(i, j) for i in range(3) for j in range(i)])
print([c + d for c in "ab" for d in "xyz" if d != "y"])
print({x % 7 for x in range(100)}, {n * 37 % 101 for n in range(12)})
print({k: v for k, v in [("a", 1), ("b", 2), ("a", 3)]})
print({i: i * i for i in range(8) if i % 2})
print([[i * j for j in range(4)] for i in range(3)])
print([y for row in [[1, 2], [3], []] for y in row])
print([p[0] for p in [(1, 2), (3, 4)]], [a + b for a, b in [(1, 2), (3, 4)]])
x = "outer"
print([x for x in range(3)], x)
y = [1, 2, 3]
print([y for y in y if y > 1], y)
def f(n):
    total = 10
    squares = [k * k + total for k in range(n)]
    return squares, [k for k in squares if k > total + 3]
print(f(4))
def g():
    [q for q in range(3)]
    return q
q = "global q"
print(g())
print([[w for w in range(v)] for v in range(4)])
print(len([0 for _ in range(1000)]), len({i for i in range(500)}))
print([i for i in []], {i: 0 for i in ()}, {c for c in ""})
print([n for n in range(30) if n > 3 if n < 9 if n != 5])
words = ["apple", "bob", "kayak", "zebra"]
print({w: w[::-1] == w for w in words})
print([(a, b, c) for a in range(1, 12) for b in range(a, 12) for c in range(b, 12) if a * a + b * b == c * c])

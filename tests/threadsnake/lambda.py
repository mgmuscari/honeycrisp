# lambda: a function of one expression.
sq = lambda x: x * x
print(sq(7), (lambda: 42)(), (lambda a, b=10: a + b)(1))
print(sorted(["bb", "a", "ccc"], key=lambda s: len(s)))
print(sorted([(1, "b"), (2, "a")], key=lambda t: t[1]))
f = lambda x: "big" if x > 10 else "small"
print(f(5), f(50))
fs = [lambda: 1, lambda: 2]
print([g() for g in fs])
print((lambda *a, **k: (a, k))(1, 2, z=3))
print(sq.__name__, (lambda: 0).__name__)

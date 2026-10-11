# A function made inside a comprehension captures the comprehension's
# variable as a cell (CPython 3.13: one cell per run of it).
print([f() for f in [lambda: i for i in range(3)]])
def f():
    i = 5
    fs = [lambda: i for i in range(3)]
    return [g() for g in fs], i
print(f())
fs = []
for k in range(2):
    fs += [lambda: i for i in range(k + 1)]
print([g() for g in fs])
print([g() for g in [lambda: (i, j) for i in range(2) for j in "ab"]])
print({k: v() for k, v in {x: (lambda: x * 10) for x in range(3)}.items()})
print([[h() for h in row] for row in [[lambda: (a, b) for b in range(2)] for a in range(2)]])
def nested_lambda():
    return [(lambda: (lambda: i))()() for i in range(3)]
print(nested_lambda())
print([(lambda i: i)(10) for i in range(2)])

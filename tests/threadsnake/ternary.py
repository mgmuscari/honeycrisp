# Conditional expressions: the condition first, then one side only.
order = []
def f(tag, v):
    order.append(tag)
    return v
print(1 if True else 2, 1 if 0 else 2, "a" if [] else "b", [x if x % 2 else -x for x in range(5)])
print(f("x", 10) if f("c", 1) else f("y", 20), order)
order.clear()
print(f("x", 10) if f("c", 0) else f("y", 20), order)
a = 5
b = "big" if a > 3 else "small" if a > 1 else "tiny"
c = ("big" if a > 9 else "small") if a > 1 else "tiny"
print(b, c, (1 if a else 2) + 1, [1 if a == 5 else 0, 2], {a: "five" if a == 5 else "?"})
def g(n):
    return n if n < 2 else g(n - 1) + g(n - 2)
print(g(10), max(1, 2) if a else min(1, 2), not a if a else a, a < 3 or a > 4 if a else 0)
print([y for y in range(10) if y % 3 if y > 2], "ok" if [1] else "no")

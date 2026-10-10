# map, filter and iter(callable, sentinel): lazy, as CPython's.
print(list(map(str, [1, 2])), list(map(lambda a, b: a + b, [1, 2, 3], (10, 20))))
print(list(filter(None, [0, 1, "", "a"])), list(filter(lambda x: x % 2, range(6))))
m = map(lambda x: x * 2, range(3))
print(next(m), list(m), list(m))
print(sum(map(len, ["ab", "c"])), "".join(map(str.upper, "ab")))
print(dict(map(lambda k: (k, 1), "ab")), sorted(map(abs, [-3, 1, -2])))
print(list(iter(lambda: 1, 1)))
stack = [5, 4, 3, 0, 9]
print(list(iter(stack.pop, 3)), stack)
n = [0]
def tick():
    n[0] += 1
    return n[0]
print(list(iter(tick, 4)))

def noisy(x):
    print("saw", x)
    return x

f = filter(noisy, [1, 0, 2])
print("made")
print(next(f), next(f))
print(list(map(lambda x: x, (y for y in "xy"))))
for a, b in zip(map(str, range(3)), filter(None, [5, 0, 6, 7])):
    print(a, b)
print(any(map(lambda x: x > 5, range(10))))

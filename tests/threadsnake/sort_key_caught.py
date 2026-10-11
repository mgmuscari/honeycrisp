# A raise caught around a keyed sort puts that sort's list back, and
# nothing else: the outer sort goes on (T3 U3: <sort> is try/finally).
def bad(x):
    return 1 // 0

q = [6, 5, 4]
def k(x):
    try:
        q.sort(key=bad)
    except ZeroDivisionError:
        pass
    return -x

p = [3, 1, 2]
p.sort(key=k)
print(p, q)

r = [2, 1]
try:
    r.sort(key=lambda x: r.append(x) or x)
except ValueError as e:
    print(e, r)

s = [5, 3, 4]
def g():
    s.sort(key=lambda x: x)
    yield s
print(next(g()))
try:
    s.sort(key=lambda x: {}[x])
except KeyError as e:
    print("KeyError", e, s)

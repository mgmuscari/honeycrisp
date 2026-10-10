for i in range(3):
    print(i)
for i in range(2, 5):
    print(i)
for i in range(10, 0, -3):
    print(i)
for i in range(-2, -8, -2):
    print(i)
for i in range(0):
    print("never")
for i in range(5, 2):
    print("never")
total = 0
for i in range(101):
    total += i
print(total)
print(range(5), range(1, 10, 2), range(-3, 3))
print(range(2, 2))
print(len(range(1, 10, 2)), len(range(10, 1)), len(range(10, 0, -3)), len(range(7)))
def f(n):
    s = 0
    for i in range(n):
        for j in range(i):
            s += j
    return s
print(f(10))
for x in range(3):
    pass
print(x)
r = range(4)
for a in r:
    for b in r:
        if a == b:
            print(a, b)
big = 0
for i in range(1073741800, 1073741823, 7):
    big = i
print(big)

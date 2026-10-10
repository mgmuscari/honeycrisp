for i in range(5):
    if i == 3:
        break
    print(i)
else:
    print("no break")
for i in range(3):
    if i == 1:
        continue
    print("c", i)
else:
    print("else ran")
def find(n, target):
    for i in range(n):
        if i == target:
            return i
    else:
        return -1
print(find(10, 4), find(3, 7))
for i in range(3):
    for j in range(3):
        if j == 1:
            break
        print(i, j)
    else:
        print("inner else")
n = 0
while True:
    for i in range(10):
        if i == 2:
            break
    n += 1
    if n == 3:
        break
print(n, i)
for i in range(2):
    while i < 5:
        i += 1
        if i == 3:
            break
    else:
        continue
    print("broke at", i)
def deep(n):
    if n == 0:
        return 0
    s = 0
    for i in range(2):
        s += deep(n - 1) + 1
    return s
print(deep(8))

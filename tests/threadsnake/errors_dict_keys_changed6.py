d = {0: 0, 1: 1, 2: 2, 3: 3, 4: 4, 5: 5}
n = 0
for k in d:
    n += 1
    del d[k]
    d[k + 1000] = 1
print(n)

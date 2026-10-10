d = {1: 1, 2: 2}
for k in d:
    print(k)
    del d[k]
    d[k + 100] = 1

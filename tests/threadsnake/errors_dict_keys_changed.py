d = {1: "a", 2: "b", 3: "c"}
for k in d:
    print(k)
    del d[k]
    d[k + 100] = 1

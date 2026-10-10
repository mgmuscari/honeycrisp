f = [3, 1, 2]
def k(x):
    f.append(x)
    return 1 // (x - 1)
f.sort(key=k)

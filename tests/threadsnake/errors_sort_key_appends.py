b = [3, 1, 2]
def k(x):
    b.append(x)
    return x
b.sort(key=k)

xs = [3, 1, 2]
def k(x):
    xs.append(x)
    return x
xs.sort(key=k)

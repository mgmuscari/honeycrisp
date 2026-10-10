p = [3, 1, 2]
q = [6, 5, 4]
def bad(x):
    return 1 // 0
def outer(x):
    q.sort(key=bad)
    return x
p.sort(key=outer)

# During list.sort(key=...)'s key calls CPython empties the list; the IIgs
# still shows its items (until T3's try/finally).
# iigs: [3, 3, 3] [1, 2, 3]
xs = [3, 1, 2]
seen = []
def k(x):
    seen.append(len(xs))
    return x
xs.sort(key=k)
print(seen, xs)

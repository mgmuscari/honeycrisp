def k(x):
    if x:
        return [x]
    return "s"

print(sorted([0, 1], key=k))

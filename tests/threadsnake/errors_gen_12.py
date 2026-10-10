# zip(strict=True) over generators: CPython's ValueError.
def g(n):
    yield from range(n)

print(list(zip(g(3), g(3), strict=True)))
print(list(zip(g(3), g(2), strict=True)))

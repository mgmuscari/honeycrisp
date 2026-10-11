# zip(strict=True): a longer argument after the first.
def g(n):
    yield from range(n)

print(list(zip(g(2), g(2), g(3), strict=True)))

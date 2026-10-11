# gen_deep.py's shape, at a fifth of its size, for the collect-at-every-allocation
# run: a yield from chain, and suspended generators through collections.
def chain(n):
    if n == 0:
        yield "bottom"
    else:
        yield from chain(n - 1)

print(list(chain(100)))
gens = []
for i in range(200):
    def g(k=i):
        yield k
        yield k * 2
    it = g()
    next(it)
    gens.append(it)
junk = [[j] * 10 for j in range(400)]
print(sum(next(it) for it in gens))

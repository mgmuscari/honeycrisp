# gen_deep.py's shape, small enough for the collect-at-every-allocation
# run: a yield from chain, and suspended generators through collections.
def chain(n):
    if n == 0:
        yield "bottom"
    else:
        yield from chain(n - 1)

print(list(chain(60)))
gens = []
for i in range(60):
    def g(k=i):
        yield k
        yield k * 2
    it = g()
    next(it)
    gens.append(it)
junk = [[j] * 10 for j in range(100)]
print(sum(next(it) for it in gens))

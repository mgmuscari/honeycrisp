# A 500-deep yield from chain runs in the dispatch loop (the native
# stack stays flat), and 1,000 suspended generators survive collections.
# torture: skip (1,000 generators and 2,000 lists, each collecting a growing heap)
def chain(n):
    if n == 0:
        yield "bottom"
    else:
        yield from chain(n - 1)

print(list(chain(500)))
gens = []
for i in range(1000):
    def g(k=i):
        yield k
        yield k * 2
    it = g()
    next(it)
    gens.append(it)
junk = [[j] * 10 for j in range(2000)]
print(sum(next(it) for it in gens))

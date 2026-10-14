# T6a U2 (#5.1a): a function outlives the dict it was defined in; its
# code holds the dict (CO_GLOBALS), so the collector keeps it.
def make():
    d = {'k': 3}
    exec('def f(n):\n    return n * k\n', d)
    return d['f']
f = make()
junk = [[i] * 4 for i in range(20)]
print(f(5), f(7))
g = make()
del f
junk = [[i] * 4 for i in range(20)]
print(g(2))

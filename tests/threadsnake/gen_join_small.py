# gen_join.py's shape, at a fifth of its size, for the collect-at-every-allocation
# run: join over a generator in a loop, then a deep repr.
print("-".join(str(i) for i in range(3)))
n = 0
while n < 400:
    "-".join(str(i) for i in range(3))
    n += 1
x = []
for i in range(100):
    x = [x]
print(len(repr(x)))

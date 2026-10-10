# join over a generator (mailbox #30): CPython's result, in a long loop,
# then a deep repr, so the native stack is checked to be flat.
# torture: skip (2,000 joins, each collecting a growing heap)
print("-".join(str(i) for i in range(3)))
n = 0
while n < 2000:
    "-".join(str(i) for i in range(3))
    n += 1
x = []
for i in range(500):
    x = [x]
print(len(repr(x)))

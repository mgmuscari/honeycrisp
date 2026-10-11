# The builtins over iterables run in bank $FC (T3-0, mailbox #85), each
# call through a thunk and a long veneer and back, some ending by a tail
# call to the prelude (key=): thousands of calls leave the native stack
# as it was, so a deep repr after them still has all its room (#18).
# frames: 12000
# torture: skip
l = [5, 3, 8, 1]
n = 0
for i in range(800):
    n += min(l) + max(l) + sum(l) + sum(l, 7) + len(sorted(l))
    n += min(l, key=lambda v: -v) + max(3, 9, 4) + sorted(l, key=lambda v: v % 3)[0]
    m = [i % 7, 2, 5]
    m.sort(key=lambda v: -v)
    n += m[0]
    for a, b in zip(l, reversed(l)):
        n += a * b
    for k, v in enumerate(l, 1):
        n += k
    if any(l) and all(l) and not any([]):
        n += 1
print(n)
x = []
for i in range(500):
    x = [x]
print(len(repr(x)))

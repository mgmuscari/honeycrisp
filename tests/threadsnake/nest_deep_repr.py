# repr of a container nested 5,000 deep: CPython prints it; the IIgs's
# native stack takes about 536 levels, then RecursionError.
# iigs: RecursionError: maximum recursion depth exceeded while getting the repr of an object
# torture: skip (thousands of allocations, each collecting a growing heap)
x = []
for i in range(5000):
    x = [x]
print(len(repr(x)))

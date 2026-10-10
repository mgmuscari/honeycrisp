# == (and hash) of containers nested 5,000 deep: about 383 levels on the
# IIgs, then RecursionError; CPython compares them.
# iigs: RecursionError: maximum recursion depth exceeded in comparison
# torture: skip (thousands of allocations, each collecting a growing heap)
a = []
b = []
for i in range(5000):
    a = [a]
    b = [b]
print(a == b)

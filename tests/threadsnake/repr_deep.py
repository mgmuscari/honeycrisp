# A repr is built whole before any of it prints: a container nested too
# deep prints nothing of itself, only the error (CPython's way).
# torture: skip (20,000 allocations, each collecting a heap that grows with them)
x = []
for i in range(10000):
    x = [x]
print("before", [1, 2], x)

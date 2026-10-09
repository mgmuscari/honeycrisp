# A str is at most about 64 KB: one bank of the heap.
# iigs: 60000
# iigs: MemoryError
print(len("ab" * 30000))
print(len("ab" * 40000))

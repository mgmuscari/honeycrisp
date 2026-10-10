# A list holds at most 16,382 items (its cells, one object, stay under
# 64 KB); one more is MemoryError. CPython goes on.
# iigs: 16382
# iigs: MemoryError
l = [0] * 16382
print(len(l))
l.append(1)
print(len(l))

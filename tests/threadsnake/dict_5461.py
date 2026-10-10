# A dict or set holds at most 5,460 entries (its table must stay under
# 64 KB, one object); one more is MemoryError. CPython goes on.
# iigs: MemoryError
d = {}
for i in range(5461):
    d[i] = i
print(len(d))

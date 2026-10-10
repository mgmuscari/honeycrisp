# str() of a list whose repr passes 64 KB: MemoryError (CPython: 176000).
# iigs: MemoryError
print(len(str([123456789] * 16000)))

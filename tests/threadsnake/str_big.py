# str() of a big container: no MemoryError below the 64 KB string limit.
s = str(list(range(3000)))
print(len(s), s[0], s[1], s[-2], s[-1])
t = str((list(range(2000)), "abc" * 2000))
print(len(t))
print(len(str([s, s, s])))

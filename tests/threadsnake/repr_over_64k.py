# repr() and str() build one str, at most 64 KB: past that MemoryError.
# CPython makes it. (print writes out what fills its capture, so a print
# that long shows whole: T4 U9.)
# iigs: start
# iigs: MemoryError
x = "y" * 30000
print("start")
try:
    print(len(repr([x, x, x])))
except MemoryError:
    print("MemoryError")

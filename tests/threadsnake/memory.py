# Holding more than the heap stops with MemoryError, and the REPL goes on.
# CPython, with far more memory, reaches its recursion limit instead.
# iigs: before
# iigs: MemoryError
def hog(n):
    s = "x" * 60000
    return hog(n + 1)
print("before")
hog(0)

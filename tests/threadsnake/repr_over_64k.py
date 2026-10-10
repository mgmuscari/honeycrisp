# A repr is built whole, at most 64 KB (one str): past that MemoryError,
# with nothing of it printed. CPython prints it.
# iigs: start
# iigs: MemoryError
x = "y" * 30000
print("start")
print([x, x, x])

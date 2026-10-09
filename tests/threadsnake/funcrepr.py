# A function prints without its address (CPython adds " at 0x...").
# iigs: <function double>
def double(n):
    return n * 2
print(double)

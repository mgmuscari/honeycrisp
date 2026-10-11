# A code object prints as its type, without CPython's name, address,
# file and line.
# iigs: <code object>
print(compile("1", "f", "eval"))

# TypeErrors raised inside a function: the last line is the exception.
def add(a, b):
    return a + b
print(add(1, 2))
print(add("a", "b"))
print(add(1, "b"))

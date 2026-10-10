# yield inside a comprehension: SyntaxError.
def f():
    return [(yield x) for x in range(3)]
print("before")

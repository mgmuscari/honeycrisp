# A generator expression as one argument of several: SyntaxError.
print("before")
print(1, x for x in [])

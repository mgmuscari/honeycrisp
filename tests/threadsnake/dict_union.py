# dict | dict and |= (3.9+).
a = {"x": 1, "y": 2}
b = {"y": 20, "z": 30}
print(a | b, b | a, a, {} | a)
c = a
a |= b
print(a, c is a)
a |= [("w", 0)]
print(a)

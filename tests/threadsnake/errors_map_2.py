# map() over something not iterable: CPython's TypeError, at once.
print("before")
m = map(abs, 5)
print("not reached")

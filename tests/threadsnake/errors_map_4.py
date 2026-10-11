# filter() over something not iterable: CPython's TypeError, at once.
print("before")
f = filter(None, 5)
print("not reached")

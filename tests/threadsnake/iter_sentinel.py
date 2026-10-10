# iter(callable, sentinel) calls the callable for each item, until it
# gives the sentinel.
xs = [3, 2]
print(list(iter(xs.pop, 2)))

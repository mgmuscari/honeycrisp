# iter(callable, sentinel) calls the callable for each item: that needs
# a call from bytecode per item, which comes in Tier 2.
# iigs: TypeError: iter(callable, sentinel) comes in Threadsnake Tier 2
xs = [3, 2]
print(list(iter(xs.pop, 2)))

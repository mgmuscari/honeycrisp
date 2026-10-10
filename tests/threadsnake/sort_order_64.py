# Sorting 64 or more items compares them in another order from CPython's
# timsort (below 64 it is CPython's own count_run and binary insertion),
# so an unorderable pair can be named the other way round.
# iigs: TypeError: '<' not supported between instances of 'int' and 'str'
xs = list(range(64))
xs[20] = "a"
xs.sort()

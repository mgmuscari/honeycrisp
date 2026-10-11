# map(), filter() and iter(f, sentinel) give generators (the prelude's),
# where CPython's are map, filter and callable_iterator objects.
# iigs: <class 'generator'> <class 'generator'> <class 'generator'>
print(type(map(abs, [1])), type(filter(None, [1])), type(iter(abs, 1)))

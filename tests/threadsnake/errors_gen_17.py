# join over a generator with a non-str: CPython's TypeError (#30).
print(''.join(x for x in [1]))

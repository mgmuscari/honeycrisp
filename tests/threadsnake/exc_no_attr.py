# Only StopIteration has .value; the rest say so, as CPython's.
print(StopIteration(3).value)
ValueError(3).value

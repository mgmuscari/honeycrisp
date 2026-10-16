# KeyboardInterrupt, TimeoutError, MemoryError and RecursionError are
# caught like any other exception (T3 U3). Split from try_hard_classes
# (T6b-0); the RecursionError through finally is in try_hard_classes_b.
try:
    raise KeyboardInterrupt
except KeyboardInterrupt:
    print('ki caught')
try:
    raise TimeoutError('late')
except OSError as e:
    print('timeout caught', e)
try:
    raise MemoryError
except Exception as e:
    print('memory caught', type(e) is MemoryError)
def deep(n):
    return deep(n + 1)
try:
    deep(0)
except RecursionError as e:
    print('recursion caught:', e)

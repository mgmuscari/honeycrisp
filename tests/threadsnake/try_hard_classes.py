# KeyboardInterrupt, RecursionError, MemoryError and TimeoutError are
# caught like any other exception (T3 U3).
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
log = []
def g():
    try:
        deep(0)
    finally:
        log.append('finally')
try:
    g()
except RecursionError:
    print(log)
print(deep.__name__)

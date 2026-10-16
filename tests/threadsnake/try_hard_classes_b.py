# A RecursionError unwinds through finally like any other exception
# (T3 U3). Split from try_hard_classes (T6b-0); the other catches are in
# try_hard_classes_a.
def deep(n):
    return deep(n + 1)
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

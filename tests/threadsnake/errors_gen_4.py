# Resuming a running generator: CPython's ValueError (mailbox #7 T2-a).
def g():
    yield next(me)

me = g()
print("before")
next(me)

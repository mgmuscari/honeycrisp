# T4 U3, mailbox #14: a RecursionError raised at an __init__'s push, and
# deep in a chain of them, is caught; the frames that waited for an
# __init__ keep no kind, so an ordinary call afterwards returns its value.
# torture: skip (a thousand frames deep, many times over)
class C:
    def __init__(self, n):
        self.kid = C(n - 1) if n else None
def g():
    return 5
try:
    C(5000)
except RecursionError:
    print('deep')
print(g(), g() + 1)
c = C(3)
print(c.kid.kid.kid.kid)
class D:
    def __init__(self):
        self.ok = True
def down(n):
    try:
        D()
        return down(n + 1)
    except RecursionError:
        return n
print(down(0) > 100, g(), D().ok)

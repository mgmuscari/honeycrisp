# T4 U7: a dunder costs one frame, so a chain of them goes as deep as
# plain calls; a RecursionError raised at a dunder's push is caught, and
# the frames that waited on dunders keep no kind (mailbox #14).
# torture: skip (hundreds of frames deep, many times over)
# one frame per dunder: a chain as deep as plain calls go
class N:
    def __init__(self, k):
        self.k = k
    def __add__(self, o):
        if self.k == 0:
            return o
        return N(self.k - 1) + (o + 1)
print(N(300) + 0)
# a RecursionError at a dunder's push is caught; nothing is left behind
class R:
    def __add__(self, o):
        return 1
def g():
    return 5
def down(k):
    try:
        R() + R()
        return down(k + 1)
    except RecursionError:
        return k
print(down(0) > 100, g(), R() + R(), g() + 1)

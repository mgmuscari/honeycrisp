# An exception's text prints an instance among its args natively, never
# running a frame (mailbox #5.3, #7.2): str(e), print(e), an uncaught
# exception's line, a pause's RESULT, a KeyError's key. CPython runs the
# instance's __str__ / __repr__ there (a pinned deviation).
# iigs: True True True
class P:
    def __repr__(self):
        return 'P!'
    def __str__(self):
        return 'P?'
e = ValueError(P())
k = KeyError(P())
m = ValueError(P(), 2)
print(str(e).startswith('<__main__.P object at 0x'), str(k).startswith('<__main__.P object at 0x'), str(m).startswith('(<__main__.P object at 0x'))

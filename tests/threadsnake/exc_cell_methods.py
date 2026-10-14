# #57: a builtin exception class's own methods, called through the class
# (Exception.__init__(self, ...), ValueError.__str__(self), __hash__ =
# Exception.__hash__), as object.__init__ is: BaseException's __init__,
# __str__ and __repr__, object's __eq__, __ne__ and __hash__.
class E(Exception):
    def __init__(self, msg, code):
        Exception.__init__(self, msg)
        self.code = code
    def __str__(self):
        return ValueError.__str__(self) + '!'
e = E('m', 7)
print(e.args, e.code, str(e), repr(e))
print(Exception.__repr__(e), BaseException.__str__(e), KeyError.__str__(KeyError('k')))
print(Exception.__eq__(e, e), Exception.__ne__(e, e), Exception.__eq__(e, 1))
class H(Exception):
    __hash__ = Exception.__hash__
    def __eq__(self, o):
        return self is o
h = H()
print(h in {h}, hash(h) == Exception.__hash__(h))
class I(LookupError):
    def __init__(self, *a):
        LookupError.__init__(self, 'look', *a)
print(I(1, 2).args, I().args)

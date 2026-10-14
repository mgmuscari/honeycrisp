# BaseException.__str__ is str(args[0]); only KeyError's own __str__
# uses repr (carried from T4's review into T5 U1).
print(Exception.__str__(KeyError('k')))
print(BaseException.__str__(KeyError('k')))
print(str(KeyError('k')))
print(KeyError.__str__(KeyError('k')))
print(Exception.__str__(KeyError(1, 2)))
print(str(KeyError()))
try:
    {}['x']
except KeyError as e:
    print(e, Exception.__str__(e), repr(e))
class K(KeyError):
    pass
print(str(K('k')), Exception.__str__(K('k')))

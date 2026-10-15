# T6a U10 (T5's verifier): a class's own __class__ is type, as a builtin
# type's is.
class C:
    pass
class M(C):
    pass
print(C.__class__, type(C), C.__class__ is type, int.__class__, C().__class__)
print(M.__class__.__name__, C.__class__.__class__, type(M) is M.__class__)

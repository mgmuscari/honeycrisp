# T6a U11 (the verifier's classof3, #36v): a class's __class__ is type even
# when its body binds one; an instance's is the one its class binds, else
# its class (object's __class__ is a data descriptor: an instance's own
# dict doesn't hide it).
class C:
    __class__ = 5
    x = 1
class D(C):
    pass
print(C.__class__, D.__class__)
print(C().__class__, D().__class__)
class E:
    pass
e = E()
e.__dict__['__class__'] = 'inst' if hasattr(e, '__dict__') else None
print(E.__class__, e.__class__)

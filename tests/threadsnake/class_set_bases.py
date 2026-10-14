# Assigning a class's __bases__ (a non-empty tuple) rebuilds its MRO in
# CPython; Threadsnake refuses it (a pinned deviation).
# iigs: TypeError: Threadsnake can't change a class's __bases__
class A: pass
class B: pass
class C(A): pass
C.__bases__ = (B,)
print(C.__mro__)

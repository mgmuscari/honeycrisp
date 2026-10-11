# A class's __dict__ in CPython is a live, read-only mappingproxy; in
# Threadsnake it's a fresh dict, a snapshot of the namespace (a pinned
# deviation). vars() with no argument (the locals) is out of scope.
# iigs: dict False
# iigs: 1 False
# iigs: TypeError: vars() needs an argument in Threadsnake
class A:
    x = 1
d = A.__dict__
print(type(d).__name__, d is A.__dict__)
A.y = 2
d['x'] = 5
print(A.x, 'y' in d)
vars()

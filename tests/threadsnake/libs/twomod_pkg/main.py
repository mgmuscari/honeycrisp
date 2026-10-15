# T6a U11, the milestone: a two-module package of our own. Its
# __init__ keeps a registry its modules' classes join as they are made
# (a decorator imported from the package while it is still running), and
# takes flat's names with `from shapes.flat import *` and its __all__.
import shapes
from shapes import make, registry, Rect
from shapes.solid import Cube
print(sorted(registry))
items = [make('rect', 2, 5), make('square', 3), Cube(2), Rect(1, 1)]
print(items)
print([s.area() for s in items], sorted(items), Cube(3).volume())
print(Cube.__mro__[1].__name__, Cube.__module__, shapes.Square.__module__, Cube.sides)
print('_Hidden' in vars(shapes), 'Shape' in vars(shapes), shapes.flat.__name__, shapes.solid.Cube is Cube)
print(shapes.__doc__)
try:
    shapes.Shape().area()
except NotImplementedError as e:
    print('NotImplementedError', e)

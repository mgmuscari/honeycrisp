"""Shapes, for dir() and help()."""
SIDES = 4
_private = 1
def area(w, h=1):
    "The area of a w by h box."
    return w * h
class Box:
    def __init__(self, w):
        self.w = w

from shapes import register

__all__ = ['Shape', 'Square', 'Rect']

class Shape:
    sides = 0
    def area(self):
        raise NotImplementedError(type(self).__name__ + '.area')
    def __repr__(self):
        return '%s(%s)' % (type(self).__name__, ', '.join(repr(v) for v in self.dims()))
    def __lt__(self, other):
        return self.area() < other.area()

@register
class Rect(Shape):
    sides = 4
    def __init__(self, w, h):
        self.w, self.h = w, h
    def area(self):
        return self.w * self.h
    def dims(self):
        return (self.w, self.h)

@register
class Square(Rect):
    def __init__(self, s):
        super().__init__(s, s)
    def dims(self):
        return (self.w,)

class _Hidden:
    pass

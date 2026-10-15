from shapes import register
from shapes.flat import Square

@register
class Cube(Square):
    def area(self):
        return 6 * super().area()
    def volume(self):
        return self.w ** 3

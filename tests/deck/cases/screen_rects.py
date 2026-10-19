# U2: the rectangle algebra (x, y, w, h) and the dirty list.
from deck import screen
print(screen.inter((0, 0, 10, 10), (5, 5, 10, 10)), screen.inter((0, 0, 4, 4), (4, 0, 4, 4)))
print(screen.union((0, 0, 4, 4), (10, 2, 2, 8)))
print(screen.subtract((0, 0, 10, 10), (3, 3, 4, 4)))
print(screen.subtract((0, 0, 10, 10), (20, 20, 4, 4)), screen.subtract((2, 2, 4, 4), (0, 0, 10, 10)))
print(screen.subtract((0, 0, 10, 10), (-5, 4, 30, 2)))
print(screen.contains((0, 0, 10, 10), 9, 9), screen.contains((0, 0, 10, 10), 10, 9))
screen.dirty((0, 0, 4, 4))
screen.dirty((2, 2, 4, 4))
screen.dirty((50, 50, 2, 2))
screen.dirty((51, 51, 1, 1))
print(screen.take_dirty(), screen.take_dirty())
for i in range(40):
    screen.dirty((i * 8, 0, 4, 4))
print(len(screen.take_dirty()) <= screen.MAX_DIRTY)

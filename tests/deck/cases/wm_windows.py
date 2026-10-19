# U3: windows: open, z-order and focus, hit-testing, painting, raise and
# close (the exposed rectangle repainted), and children drawn under the
# drawing rule (reviewer #2's pins: a covered child's update leaves the
# front window's bytes alone; exposed, it shows its current value).
import iigs
from deck import screen, wm
screen.start(320, 'neon')
wm.desktop()


class Tag:
    """A test child: text that can change."""
    def __init__(self, s, x, y):
        self.s, self.x, self.y, self.w, self.h = s, x, y, 8 * len(s), 8
        self.stale = False

    def paint(self):
        self.win.text(self.x, self.y, self.s, screen.FG, screen.BG)

    def set(self, s):
        self.s = s
        self.win.redraw(self)


a = wm.Window('ALPHA', 11, 20, 120, 70)
t = a.add(Tag('t=0', 50, 30))
b = wm.Window('BETA', 60, 40, 140, 60)
b.add(Tag('beta', 0, 0))
print(a.rect, b.rect, wm.windows() == [a, b], wm.focused() is b)
print(wm.window_at(20, 30) is a, wm.window_at(70, 50) is b, wm.window_at(300, 190))
print(a.part_at(14, 22), a.part_at(40, 22), a.part_at(40, 50), b.part_at(0, 0))
print(a.content_origin(), a.child_at(a.content_origin()[0] + 5, a.content_origin()[1] + 33) is None, a.child_at(a.content_origin()[0] + 52, a.content_origin()[1] + 33) is t)
front = iigs.grab(60, 40, 140, 60)
t.set('t=1')
print(t.stale, a.stale, iigs.grab(60, 40, 140, 60) == front)
c = wm.Window('GAMMA', 200, 120, 100, 60)
print(wm.focused() is c, wm.windows() == [a, b, c])
wm.raise_(a)
print(wm.windows() == [b, c, a], wm.focused() is a, t.stale)
t.set('t=2')
wm.raise_(b)
t.set('t=3')
print(t.stale)
b.close()
print(wm.windows() == [c, a], t.stale, wm.focused() is a)
print(t.s, t.stale)

# U4: deck.events' dispatch, a frame at a time (step()), from the queue
# iigs.events() gives (the fake's inject()): a click to a child, a click
# on a lower window raising it, a drag by the title, the close box, keys
# to the focused child, Tab, Esc ending run(); and the timers.
# cpython-only
import iigs
import deck
from deck import screen, wm, events
deck.start(320, 'neon')
log = []


class Probe:
    """A child that logs what it is sent."""
    def __init__(self, name, x, y, w=40, h=10, focusable=True):
        self.name, self.x, self.y, self.w, self.h = name, x, y, w, h
        self.focusable = focusable

    def paint(self):
        self.win.fill(self.x, self.y, self.w, self.h, screen.ACCENT)

    def on_down(self, x, y):
        log.append((self.name, 'down', x, y))

    def on_up(self, x, y, inside):
        log.append((self.name, 'up', x, y, inside))

    def on_key(self, code, mods):
        log.append((self.name, 'key', code, mods))
        return code not in (ord('!'), 27)

    def on_focus(self, on):
        log.append((self.name, 'focus', on))


a = wm.Window('A', 10, 10, 140, 80)
p1 = a.add(Probe('p1', 4, 4))
p2 = a.add(Probe('p2', 4, 20))
b = wm.Window('B', 120, 60, 140, 80)
q = b.add(Probe('q', 4, 4, focusable=False))
events.capture(True)
ox, oy = b.content_origin()


def click(x, y, frames=1):
    iigs.inject(('down', x, y))
    for i in range(frames):
        events.step()
    iigs.inject(('up', x, y))
    events.step()


click(ox + 10, oy + 5)
print(log)
del log[:]
# a click on the lower window raises it and goes to its child
ax, ay = a.content_origin()
click(ax + 6, ay + 22)
print(wm.focused() is a, a.focus is p2, log)
del log[:]
# released outside: inside False
iigs.inject(('down', ax + 6, ay + 6))
events.step()
iigs.inject(('up', ax + 100, ay + 60))
events.step()
print(log, a.focus is p1)
del log[:]
# keys go to the focused child; Tab moves the focus; one not taken goes on
events.on_key(lambda code, mods: code == 33 and (log.append(('app', code, mods)) or True))
for e in (('key', 65, 0), ('key', 9, 0), ('key', 66, 1), ('key', 33, 0)):
    iigs.inject(e)
events.step()
print(a.focus is p2, log)
del log[:]
# drag by the title: moves follow the mouse until the button is up
iigs.inject(('down', 60, 13))
events.step()
for (x, y) in ((70, 20), (90, 30)):
    iigs.set_mouse(x, y, True)
    events.step()
iigs.inject(('up', 90, 30))
events.step()
iigs.set_mouse(200, 30, False)
events.step()
print(a.rect, wm.dragging())
# the close box (on the release, inside it)
closed = []
b.on_close = lambda: closed.append('b')
wm.raise_(b)
bx, by = b.rect[0], b.rect[1]
click(bx + 5, by + 4)
print(closed, wm.windows() == [a])
# a dropped run of events is told, not hidden
iigs.inject(('dropped', 3))
events.step()
print(events.dropped())
# timers: every and after, by ticks (a step is a frame here)
seen = []
t1 = events.every(3, lambda: seen.append(('every', iigs.ticks())))
t2 = events.after(5, lambda: seen.append(('after', iigs.ticks())))
for i in range(10):
    events.step()
t1.cancel()
for i in range(5):
    events.step()
print(seen)
# a late timer fires once, then keeps its period from its deadline
seen = []
t3 = events.every(4, lambda: seen.append(iigs.ticks()))
iigs.frames[0] += 10
events.step()
events.step()
for i in range(6):
    events.step()
t3.cancel()
print(seen)
# the due test across ticks' wrap (30 bits; reviewer #8 (deck))
print(events.due(1, (1 << 30) - 2), events.due((1 << 30) - 3, (1 << 30) - 2), events.due(5, 5), events.due(5 + (1 << 29), 5))
# Esc ends run(); quit() does too
events.after(2, lambda: iigs.inject(('key', 27, 0)))
deck.run(text=False)
print('ended by Esc')
events.after(2, deck.quit)
deck.run(text=False)
print('ended by quit', iigs._capture[0])

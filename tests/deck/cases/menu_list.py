# U6: ListView (selection, keys, scrolling by copy) and Menu (a layer
# with save-under: open and close leave the screen as it was, unless
# something under it changed, which then shows current), driven through
# the calls the event loop makes; screens compared with the machine's.
import iigs
import deck
from deck import screen, wm, events
from deck.widgets import Label, ListView, Menu, MenuButton
deck.start(320, 'neon')
w = deck.Window('NODES', 10, 10, 200, 120)
picked = []
names = ['node%d' % i for i in range(20)]
lv = w.add(ListView(4, 4, 96, 5, names, on_select=lambda i, s: picked.append((i, s))))
print(lv.x, lv.w, lv.h, lv.top, lv.selected)
lv.on_down(10, 2 + 9 * 2)
lv.on_up(10, 2 + 9 * 2, True)
print(lv.selected, picked)
for k in (10, 10, 10, 10, 10):
    lv.on_key(k, 0)
print(lv.selected, lv.top)
lv.on_key(11, 0)
lv.on_key(13, 0)
print(lv.selected, lv.top, picked[-1])
lv.select(19)
print(lv.selected, lv.top)
lv.set_items(['a', 'b'])
print(lv.selected, lv.top, lv.items)
# a menu over the window: open and close restore the screen exactly
status = w.add(Label('status', 110, 4))
before = peek(0xE12000, 32000)
m = Menu(['Open', 'Save as', 'Quit'], on_pick=lambda i, s: picked.append(('menu', i, s)))
m.open(120, 30)
print(m.rect, screen.layers()[-1] is m, events._grab[0] is m)
m.on_move(130, 30 + 2 + 9)
print(m.hot)
m.close()
print(peek(0xE12000, 32000) == before, events._grab[0], m in screen.layers())
# picking: the release over an item
m.open(120, 30)
m.on_move(130, 30 + 2 + 9 * 2)
m.on_up(130, 30 + 2 + 9 * 2)
print(picked[-1], m.shown)
# a press outside closes it, picking nothing
m.open(120, 30)
m.on_down(5, 190)
print(m.shown, picked[-1])
# keys: down, down, Return; Esc closes
m.open(120, 30)
m.on_key(10, 0)
m.on_key(10, 0)
m.on_key(13, 0)
print(picked[-1], m.shown)
m.open(120, 30)
m.on_key(27, 0)
print(m.shown)
# under an open menu a label's change waits; on close it shows
m.open(110, 8)
status.set('changed')
print(status.stale)
m.close()
print(status.stale, iigs.pixel(w.content_origin()[0] + 110 + 1, w.content_origin()[1] + 4 + 3) == screen.FG)
# a menu button opens its menu under itself
mb = w.add(MenuButton('FILE', 110, 40, ['New', 'Close'], on_pick=lambda i, s: picked.append(('mb', s))))
mb.on_down(2, 2)
print(mb.menu.shown, mb.menu.rect[1] == w.content_origin()[1] + 40 + 12)
mb.menu.on_move(mb.menu.rect[0] + 4, mb.menu.rect[1] + 2 + 9)
mb.menu.on_up(mb.menu.rect[0] + 4, mb.menu.rect[1] + 2 + 9)
print(picked[-1], mb.menu.shown)

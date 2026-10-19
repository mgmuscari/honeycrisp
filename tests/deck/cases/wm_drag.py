# U3: dragging by the title (an outline drag, lead #L10): the outline
# follows, x snapped to whole bytes, kept on the screen; on release the
# window moves there by copy and what it uncovers is repainted (the desk,
# the window below). Then 640, whose SCBs stay put (reviewer #3.2). Left
# and up or down at once: wm_drag_left.py.
from deck import screen, wm
screen.start(320, 'amber')
wm.desktop()
low = wm.Window('LOW', 10, 10, 160, 120)
top = wm.Window('TOP', 100, 60, 100, 50)
wm.drag_start(top, 110, 62)
for (x, y) in ((115, 62), (131, 70), (131, 90), (161, 81), (400, 300), (330, 300)):
    wm.drag_to(x, y)
    print(top.rect)
wm.drag_end()
wm.drag_start(low, 20, 12)
wm.drag_to(20, 40)
wm.drag_end()
print(low.rect, wm.windows() == [top, low])
screen.start(640, 'ice')
wm.desktop()
w = wm.Window('SIXFORTY', 40, 30, 200, 60)
wm.drag_start(w, 50, 32)
wm.drag_to(57, 50)
wm.drag_to(63, 52)
wm.drag_end()
print(w.rect, all(v == 0x80 for v in peek(0xE19D00, 200)))

# U3 (Maddy, lead #L10): the outline drag. While dragging, an outline of
# the window follows the pointer (x snapped, kept on the screen) and the
# window stays put; erasing the outline puts the screen back byte for
# byte; on release the window moves there once (copy, the uncovered
# strips repainted).
import iigs
from deck import screen, wm
for mode in (320, 640):
    screen.start(mode, 'neon')
    wm.desktop()
    low = wm.Window('LOW', 8, 8, 160, 100)
    top = wm.Window('TOP', 100, 60, 120, 64)
    before = peek(0xE12000, 32000)
    wm.drag_start(top, 110, 62)
    print(mode, wm.dragging() is top, wm.outline())
    for (x, y) in ((115, 70), (131, 90), (61, 30), (900, 900), (0, 0)):
        wm.drag_to(x, y)
        print(wm.outline(), top.rect)
    wm.drag_to(150, 100)
    wm.erase_outline()
    print(peek(0xE12000, 32000) == before)
    wm.draw_outline()
    wm.drag_end()
    print(wm.outline(), top.rect, wm.dragging())
    # a press and release without a move leaves it where it was
    wm.drag_start(low, 20, 10)
    wm.drag_end()
    print(low.rect)

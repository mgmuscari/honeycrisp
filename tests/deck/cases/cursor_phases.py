# U3 (reviewer #3.1): the cursor at every x phase, both modes: nothing
# raises, its hotspot pixel is drawn exactly at x, and hiding it puts the
# screen back byte for byte.
import iigs
from deck import screen, cursor
for mode in (320, 640):
    screen.start(mode, 'neon')
    poke(0xE12000, bytearray(range(7, 167)) * 200)
    before = peek(0xE12000, 32000)
    c = cursor.Cursor()
    hot = []
    for x in range(0, 8):
        c.show(x + 40, 50)
        hot.append(iigs.pixel(x + 40, 50))
    c.show(screen.W - 1, 199)
    c.show(0, 0)
    c.hide()
    print(mode, hot, peek(0xE12000, 32000) == before, c.rect)
    c.show(41, 50)
    print(c.rect)
    # a draw under the cursor hides it first, so its save-under stays true
    screen.cursor = c
    screen.fill(36, 46, 20, 20, screen.ACCENT)
    print(c.rect)
    c.show(41, 50)
    c.hide()
    print(iigs.grab(36, 46, 20, 20) == bytearray([screen.ACCENT * (0x11 if mode == 320 else 0x55)]) * (20 * 20 // screen.PPB))
    screen.cursor = None

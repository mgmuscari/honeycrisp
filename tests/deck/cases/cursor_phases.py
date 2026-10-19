# U3 (reviewer #3.1): the cursor at every x phase, both modes: nothing
# raises, its hotspot pixel is drawn exactly at x, and hiding it puts the
# screen back byte for byte; a draw under it hides it first.
import iigs
from deck import screen, cursor
for mode in (320, 640):
    screen.start(mode, 'neon')
    poke(0xE12000, bytearray(range(7, 167)) * 200)
    before = peek(0xE12000, 32000)
    cursor.init()
    hot = []
    for x in range(0, 8):
        cursor.show(x + 40, 50)
        hot.append(iigs.pixel(x + 40, 50))
    cursor.show(screen.W - 1, 199)
    cursor.show(0, 0)
    cursor.hide()
    print(mode, hot, peek(0xE12000, 32000) == before, cursor.rect(), cursor.shown())
    cursor.show(41, 50)
    print(cursor.rect())
    # a draw under the cursor hides it first, so its save-under stays true
    screen.fill(36, 46, 20, 20, screen.ACCENT)
    print(cursor.rect())
    cursor.show(41, 50)
    cursor.hide()
    print(iigs.grab(36, 46, 20, 20) == bytearray([screen.ACCENT * (0x11 if mode == 320 else 0x55)]) * (20 * 20 // screen.PPB))
    # one not under it leaves it up
    cursor.show(41, 50)
    screen.fill(100, 100, 10, 10, screen.ACCENT)
    print(cursor.shown())
    cursor.off()

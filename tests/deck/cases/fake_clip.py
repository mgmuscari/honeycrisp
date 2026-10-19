# The fake's clip and xor rect against the machine (main 89317cf): every
# drawing native inside a clip at odd x in 320 and mid-byte in 640, the
# clip's return values, and an xor outline drawn twice.
import iigs
for mode, box in ((320, (13, 21, 70, 50)), (640, (14, 21, 73, 50))):
    iigs.shr(mode)
    poke(0xE12000, bytearray(range(7, 167)) * 200)
    print(iigs.clip(*box), iigs.clip(), iigs.clip(*box))
    iigs.fill(0, 15, 90, 70, 3)
    iigs.rect(5, 10, 90, 60, 1)
    iigs.line(0, 0, 100, 80, 2)
    iigs.plot(13, 30, 1)
    print(iigs.text_at(9, 30, 'odd x', 3, 1))
    b = bytearray(range(256)) * 12
    iigs.blit(4, 16, 80, 20, b)
    iigs.copy(0, 0, 99, 60, 8, 4)
    s = iigs.sprite(16, 8, bytearray(range(64)), 0)
    iigs.draw(s, 20, 24)
    print(iigs.clip())
    before = peek(0xE12000, 32000)
    iigs.rect(12, 40, 200, 150, 3, True)
    iigs.rect(12, 40, 200, 150, 3, xor=True)
    print(peek(0xE12000, 32000) == before)
    iigs.rect(20, 50, 120, 90, 2, True)
    _ = iigs.clip(30, 60, 70, 80)
    iigs.clear(1)
    print(iigs.clip(None))

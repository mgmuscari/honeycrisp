# U1: the fake iigs against the machine in 640 mode.
import iigs
iigs.shr(640)
poke(0xE12000, bytearray(range(7, 167)) * 200)
iigs.fill(1, 3, 22, 9, 2)
iigs.rect(30, 30, 101, 60, 3)
iigs.line(0, 0, 639, 199, 1)
print(iigs.text_at(5, 70, 'six\nseven', 3, 0))
print(iigs.text_at(8, 90, 'Hi', 1))
print(iigs.text_at(600, 190, 'edge', 2, 1))
b = bytearray(range(1, 33))
iigs.blit(8, 100, 16, 8, b)
iigs.blit(40, 100, 16, 8, b, key=0)
g = iigs.grab(4, 99, 24, 4)
print(len(g), list(g[:6]))
iigs.copy(0, 100, 63, 115, 16, 4)
s = iigs.sprite(8, 2, bytearray([0xE4, 0x1B, 0x55, 0xAA]), mask=bytearray([0xFF, 0x0F, 0xC3, 0x00]))
iigs.draw(s, 200, 150)
try:
    iigs.blit(2, 0, 8, 1, b)
except ValueError as e:
    print(e)
try:
    iigs.fill(0, 0, 1, 1, 4)
except ValueError as e:
    print(e)
iigs.clear(1)
iigs.fill(0, 0, 3, 0, 2)
print(peek(0xE12000), peek(0xE12001), peek(0xE19D00))

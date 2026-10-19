# U1: the fake iigs against the machine: every native deck draws with, in
# both modes, over a pattern; the harness compares the screens (pixels,
# SCBs, palettes) byte for byte, and the printed results.
import iigs
iigs.shr(320)
poke(0xE12000, bytearray(range(7, 167)) * 200)
iigs.palette(1, 3, 0xABC)
iigs.scb(7, 0x21)
iigs.fill(3, 10, 40, 14, 5)
iigs.fill(50, 20, 45, 18, 9)
iigs.rect(60, 30, 90, 50, 12)
iigs.rect(-5, -5, 10, 12, 2)
iigs.line(100, 100, 140, 117, 3)
iigs.line(200, 10, 190, 60, 4)
iigs.plot(319, 199, 6)
print(iigs.pixel(319, 199), iigs.pixel(3, 10), iigs.pixel(0, 0))
print(iigs.text_at(5, 60, 'Deck 1!', 14, 2))
print(iigs.text_at(11, 70, 'odd x\nsee-through', 9))
print(iigs.text_at(300, 196, 'clip', 1, 0))
tall = bytearray([0x7E, 0x42, 0x5A]) * (95 * 4)
print(iigs.text_at(20, 150, 'Tall', 3, 1, tall))
b = bytearray(range(1, 33))
iigs.blit(10, 80, 8, 8, b)
iigs.blit(30, 80, 8, 8, b, key=1)
iigs.blit(-4, 90, 8, 2, b)
iigs.blit(316, 95, 8, 2, b)
g = iigs.grab(8, 79, 12, 10)
print(len(g), g[0], g[7], g[-1])
print(list(iigs.grab(-4, 199, 8, 2)))
iigs.blit(200, 120, 12, 10, g)
iigs.copy(20, 100, 59, 119, 8, 0)
iigs.copy(20, 100, 59, 119, -6, 0)
iigs.copy(20, 100, 59, 119, 0, 3)
iigs.copy(40, 140, 79, 149, 6, -3)
iigs.copy(300, 190, 319, 199, 16, 8)
m = bytearray([0x00, 0xFF, 0x0F, 0xF0]) * 4
s = iigs.sprite(8, 4, bytearray(range(100, 116)), mask=m)
iigs.draw(s, 40, 160)
iigs.draw(s, -2, 170)
k = iigs.sprite(8, 4, bytearray(range(0, 16)), key=0)
iigs.draw(k, 60, 160)
for line in ('iigs.blit(1, 0, 8, 1, b)', 'iigs.fill(0, 0, 1, 1, 16)', 'iigs.copy(1, 0, 8, 0, 0, 1)'):
    try:
        exec(line)
    except ValueError as e:
        print(e)
# 640 on some lines, then all of them
iigs.scb(180, 0x80)
iigs.scb(181, 0x80)
iigs.fill(0, 180, 101, 181, 2)
print(iigs.text_at(4, 180, 'mixed', 1, 2))
try:
    iigs.fill(0, 179, 3, 180, 7)
except ValueError as e:
    print(e)
print(sum(peek(0xE12000 + 160 * 60, 160)), peek(0xE19D07), peek(0xE19E26))

# U1 (lead #L3): copy moves a box left and up or down at once by exactly
# (dx, dy), as it does right and up or down.
# expected-fail: the ROM moves it a byte short; fixed on fix/iigs-copy-left-diagonal (4b0443c), not yet merged
import iigs
iigs.shr(320)
poke(0xE12000, bytearray(range(7, 167)) * 200)
iigs.copy(20, 100, 59, 119, -6, 3)
iigs.copy(100, 20, 139, 39, -2, -5)
iigs.shr(640, False)
iigs.copy(200, 150, 263, 169, -8, 4)

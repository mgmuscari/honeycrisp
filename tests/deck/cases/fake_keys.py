# The fake's keyboard is the machine's one-byte latch (verifier #8): a
# key read stays (bit 7 off) after $C010; a second key before the read
# replaces the first.
# cpython-only
import iigs
print(peek(0xC000))
iigs.key('a')
print(peek(0xC000), peek(0xC000))
poke(0xC010, 0)
print(peek(0xC000))
iigs.key('x')
iigs.key('y')
print(chr(peek(0xC000) & 0x7F))

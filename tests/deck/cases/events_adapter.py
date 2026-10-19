# U4: without iigs.events (main's ROM today), deck.events reads mouse()
# and the $C000 latch, and gives the same events: the button's edges and
# keys (with $C025's modifiers); a Ctrl-C is left in the latch.
# cpython-only
import iigs
from deck import events
events.use_adapter(True)
events.capture(True)
print(events.poll())
iigs.set_mouse(10, 20, True)
print(events.poll(), events.poll())
iigs.set_mouse(12, 22, False)
iigs.key('q')
poke(0xC025, 0x01)
print(events.poll(), peek(0xC000) & 0x80)
iigs.key(3)
print(events.poll(), peek(0xC000))
events.use_adapter(False)

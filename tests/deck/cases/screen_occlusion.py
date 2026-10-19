# U2 (reviewer #2, lead #L2): a draw reaches the screen only where nothing
# above its layer covers it. Covered while running: skipped, the layer
# marked stale. While repainting: clipped, the layers above unchanged.
from deck import screen
import iigs
screen.start(320, 'neon')
low = screen.Layer((20, 20, 100, 60))
high = screen.Layer((80, 40, 100, 60))
screen.push(low)
screen.push(high)
print(screen.covers(low), screen.covers(high), screen.covers(None))
screen.fill(80, 40, 100, 60, screen.BG, high)
before = iigs.grab(80, 40, 100, 60)
# uncovered: drawn
screen.text(24, 24, 'top left', screen.FG, screen.BG, None, low)
print(low.stale, iigs.pixel(26, 26) != screen.DESK)
# covered in part: skipped, stale
screen.text(70, 50, 'under', screen.FG, screen.BG, None, low)
print(low.stale, iigs.grab(80, 40, 100, 60) == before, iigs.pixel(71, 51) == screen.DESK)
low.stale = False
# repainting: clipped (text and fill), the high layer's bytes kept
screen.begin_repaint()
screen.text(70, 50, 'under', screen.FG, screen.BG, None, low)
screen.fill(20, 60, 100, 20, screen.WARN, low)
screen.end_repaint()
print(low.stale, iigs.grab(80, 40, 100, 60) == before)
print(iigs.pixel(70, 50), iigs.pixel(79, 65), iigs.pixel(80, 65), iigs.pixel(119, 79))
# wholly covered while repainting: skipped, not stale
screen.begin_repaint()
screen.fill(90, 50, 10, 10, screen.OK, low)
screen.end_repaint()
print(low.stale, iigs.grab(80, 40, 100, 60) == before)
# raise: low on top, nothing covers it
screen.raise_(low)
print(screen.covers(low), screen.covers(high))
screen.pull(high)
print(screen.layers() == [low])
# a layer's x and w are snapped to whole bytes
odd = screen.Layer((3, 3, 9, 9))
print(odd.rect)

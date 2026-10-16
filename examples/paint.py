# paint.py: draw with the mouse on super hi-res (Threadsnake, T6b).
# Hold the button to draw, press any key to clear, Ctrl-C to stop.
# On the IIgs: put it on a disk and `import paint`, or type it in.
import iigs

iigs.shr()
last = None
while True:
    x, y, down = iigs.mouse()
    if down:
        if last is None:
            iigs.plot(x, y, 15)
        else:
            iigs.line(last[0], last[1], x, y, 15)
        last = (x, y)
    else:
        last = None
    if peek(0xC000) >= 128:
        poke(0xC010, 0)
        iigs.clear()

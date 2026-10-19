# The focus moving repaints only its indicator (the verifier's press
# probe): a TextInput and a Button, focused and not, look as their full
# paint draws them; screens compared with the machine's.
import iigs
import deck
from deck.widgets import TextInput, Button
deck.start(320, 'neon')
w = deck.Window('FOCUS', 10, 10, 200, 80)
t = w.add(TextInput(4, 4, 120, 'typed'))
b = w.add(Button('GO', 4, 20))
for f in (t, b, t, None):
    w.set_focus(f)
    x0, y0 = t.at()
    g = iigs.grab(x0 & ~1, y0, 124, 10)
    w.redraw(t)
    x1, y1 = b.at()
    h = iigs.grab(x1 & ~1, y1, 44, 12)
    w.redraw(b)
    print(g == iigs.grab(x0 & ~1, y0, 124, 10), h == iigs.grab(x1 & ~1, y1, 44, 12))

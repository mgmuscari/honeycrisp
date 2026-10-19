# U5: the widgets, driven through the calls the event loop makes
# (on_down, on_up, on_key, on_focus): Label, Button, TextInput,
# Checkbox, ProgressBar, Panel; the screen compared with the machine's.
import deck
from deck import screen, wm
from deck.widgets import Label, Button, TextInput, Checkbox, ProgressBar, Panel
deck.start(320, 'neon')
w = deck.Window('UPLINK', 10, 10, 220, 150)
log = w.add(Label('idle', 4, 4))
print(log.w, log.h, log.text)
log.set('connected')
log.set('ok')
print(log.text, log.w)
said = []
inp = w.add(TextInput(4, 18, 180, on_enter=lambda s: log.set('> ' + s)))
b = w.add(Button('PING', 4, 34, on_click=lambda: said.append('pong')))
print(b.w, b.h, b.focusable, inp.focusable)
# a press shows pressed; released inside, it clicks; outside, it doesn't
b.on_down(3, 3)
print(b.pressed)
b.on_up(3, 3, True)
b.on_down(3, 3)
b.on_move(100, 100)
print(b.pressed)
b.on_up(100, 100, False)
print(said, b.pressed)
# typing: keys, Delete, the arrows, Return
w.set_focus(inp)
for c in 'hellp':
    inp.on_key(ord(c), 0)
inp.on_key(127, 0)
inp.on_key(ord('o'), 0)
inp.on_key(8, 0)
inp.on_key(8, 0)
inp.on_key(ord('X'), 0)
inp.on_key(21, 0)
print(inp.text, inp.caret)
print(inp.on_key(13, 0), log.text, inp.on_key(1, 2))
inp.set('')
for c in 'a long line that scrolls past the end':
    inp.on_key(ord(c), 0)
print(inp.text, inp.view)
w.set_focus(None)
c = w.add(Checkbox('ARMED', 4, 50, on_change=lambda v: said.append(('armed', v))))
c.on_up(2, 2, True)
c.on_up(2, 2, True)
print(c.checked, said[-2:], c.on_key(32, 0), c.checked)
p = w.add(ProgressBar(4, 64, 120, value=10, max=40))
p.set(25)
p.set(5)
p.set(99)
print(p.value)
pan = w.add(Panel(130, 34, 80, 60, 'NODE'))
x = pan.add(Label('n1', 0, 0))
print(x.x, x.y, pan.inner())

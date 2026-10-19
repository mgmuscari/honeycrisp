# U5: the widgets in 640 (four colours: the roles fold), the screen
# compared with the machine's.
import deck
from deck.widgets import Label, Button, TextInput, Checkbox, ProgressBar, Panel
deck.start(640, 'amber')
w = deck.Window('SIXFORTY', 40, 20, 400, 120)
w.add(Label('status: nominal', 8, 4))
b = w.add(Button('ENGAGE', 8, 20))
b.on_down(1, 1)
t = w.add(TextInput(8, 40, 200, 'typed'))
w.set_focus(t)
w.add(Checkbox('SAFE', 8, 56, True))
w.add(ProgressBar(8, 72, 200, value=3, max=4))
w.add(Panel(240, 4, 140, 80, 'GRID'))

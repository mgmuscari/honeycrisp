# deck_demo: three windows on the deck library (docs/design/deck-library.md).
#
# Run it: build a disk of this folder,
#     honeycrisp-disk examples/deck_demo demo.po
# put demo.po in drive 1 and turn on the launcher's "Deck library in
# drive 2", then at Threadsnake's >>> type:  import demo
#
# UPLINK, a form: type a callsign, tick ENCRYPT, press SEND (or Return);
# MODE opens a menu. LOG lists what happened (arrows scroll it when it
# has the focus). CLOCK counts the session. Drag a window by its title;
# click one to bring it up; its box closes it. Esc ends the demo.
import deck
from deck import screen
from deck.widgets import Label, Button, TextInput, Checkbox, ProgressBar, ListView, MenuButton

deck.start(320, 'neon')

log = deck.Window('LOG', 4, 4, 152, 92)
lines = log.add(ListView(0, 0, 144, 8, ['deck demo up', 'Esc ends it']))


def note(s):
    """Add a line to the log, scrolled to it."""
    lines.items.append(s)
    lines.select(len(lines.items) - 1)


clock = deck.Window('CLOCK', 4, 104, 152, 52)
shown = clock.add(Label('00:00:00', 0, 0, fg=screen.ACCENT))
minute = clock.add(ProgressBar(0, 14, 140, value=0, max=60))
up = [0]


def tick():
    up[0] += 1
    s = up[0]
    shown.set('%02d:%02d:%02d' % (s // 3600, s // 60 % 60, s % 60))
    minute.set(s % 60)


deck.every(60, tick)

form = deck.Window('UPLINK', 164, 4, 152, 120)
form.add(Label('callsign', 0, 0, fg=screen.DIM))
callsign = form.add(TextInput(0, 10, 140))
crypt = form.add(Checkbox('ENCRYPT', 0, 26, on_change=lambda v: note('encrypt ' + ('on' if v else 'off'))))
sent = [0]


def send(text=None):
    who = callsign.text or 'anon'
    sent[0] += 1
    note('%s%s: ping' % ('*' if crypt.checked else '', who))


callsign.on_enter = send
form.add(Button('SEND', 0, 42, on_click=send))
form.add(MenuButton('MODE', 56, 42, ['scan', 'jam', 'listen'], on_pick=lambda i, s: note('mode ' + s)))
form.set_focus(callsign)

deck.run()
print('deck demo: %d sent, %d lines, %d seconds' % (sent[0], len(lines.items), up[0]))

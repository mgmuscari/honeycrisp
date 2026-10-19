# deck: the cyberdeck UI library

deck is a Threadsnake library on a disk: windows, buttons, inputs and
menus on super hi-res (320 or 640), driven by callbacks. Its design is
docs/design/deck-library.md; its source is libs/deck; its API card (the
agent's, and a newcomer's) is libs/deck/CARD.txt.

## Getting started: your first window

**1. Mount the deck disk.** On the web: File ▸ Disk Library…, then
Insert on "deck" (it needs Honeycrisp 0.2.7 or later). In the desktop
launcher: tick "Deck library in drive 2".

**2. Be patient once.** `import deck` reads about 60 KB from the
emulated disk at the real machine's speed: expect **about 47 seconds**
(about a minute with the widgets; measured) before the first window appears. It's the
disk, not a hang. After that, `import deck` again at `>>>` is instant;
a program you start with `run()` brings it in again in about 3 seconds.

**3. Your first window.** Save this as `hello.py` on your disk (at
Threadsnake's `>>>`: `save('hello', src)` with src the text), then type
`import hello`:

```python
import deck
from deck.widgets import Label, Button
deck.start(320, 'neon')
w = deck.Window('HELLO', 40, 40, 160, 70)
count = [0]
shown = w.add(Label('pressed 0 times', 4, 4))
def press():
    count[0] += 1
    shown.set('pressed %d times' % count[0])
w.add(Button('PRESS ME', 4, 20, on_click=press))
deck.run()
```

Click the button; drag the window by its title; Esc ends it and the
text screen comes back. Next: `help(deck.widgets)` and the card
(`print(open('/DECK/deck/CARD.txt').read())`) list every brick.

## The library

```python
import deck
from deck.widgets import Button, Label, TextInput
w = deck.Window('UPLINK', 20, 20, 200, 100)
log = w.add(Label('idle', 4, 4))
w.add(TextInput(4, 20, 180, on_enter=lambda s: log.set('> ' + s)))
w.add(Button('PING', 4, 40, on_click=lambda: log.set('pong')))
deck.run()
```

**Running it.** In the launcher, tick "Deck library in drive 2": the app
writes its own deck disk (800K, volume DECK, built from libs/deck by
src/deck.rs) and puts it in the 3.5" drive 2, which joins `sys.path` as
`/DECK`. The demo: `honeycrisp-disk examples/deck_demo demo.po`, demo.po
in drive 1, then `import demo` at `>>>`. On the web, deck comes from the
Disk Library (no bundled copy).

**Tests.** `python3 tests/deck/run.py` runs the cases on CPython with a
fake `iigs` (tests/deck/fake/iigs.py, a byte model of the SHR screen);
`cargo test --release --test threadsnake_deck` runs each on the machine
too and compares output and screens byte for byte, plus the input,
demo and performance pins.

## Measured targets (2026-10-18, feature/deck 6fe3c0b)

Time on the emulated machine's clock (slow-RAM waits count), 320 mode,
the "neon" theme, measured by the pins in tests/threadsnake_deck.rs.

| Target (design) | Measured | Met? | Pinned at |
|---|---|---|---|
| A button press redraws only the button, inside one frame | 2.15 frames (the natives alone: 0.3) | no | ≤ 2.5 |
| Text input echoes a key inside one frame | 2.80 frames (natives: 0.2) | no | ≤ 3.0 |
| Dragging holds ≥ 20 updates a second (now: the outline follows, any size; lead #L10) | outline 9.5/s at 120x64 (10.4 at 80x48, 7.9 at 200x100) | no | ≥ 8.5 |
| The release moves the window within ~3 frames, 120x64 (#L10) | drag_end alone 5 frames (bare desk), 24 across a lower window; from the button's release to a settled screen (the verifier's meter, #13) 8 and 37 | no | ≤ 6 (drag_end) |
| An idle loop costs ≤ 10% of a frame | 29.7% (iigs.events) | no | ≤ 36% |
| A menu opens and closes with save-under, no full redraw | yes: restored byte for byte; open+close 12.8 frames, a highlight's move 4.25 | yes (as stated) | ≤ 14, ≤ 5 |
| (not a design target) `import deck` | 2,797 frames (47 s) from 800K; with widgets 3,751 (62 s); from 140K 3,806 / 5,119 | — | — |

**Why the misses, measured.** A Threadsnake bytecode costs ~370-440
cycles (a frame is ~47,700: ~120 bytecodes). An instance attribute costs
~2.2K cycles plus ~230 a letter of its name, hashed at every access; a
method two classes up ~7K; `*` and `//` go through 32-bit multiply and
divide routines (~2-3K). Module attributes and globals are cheap (~1K,
~0.35K). deck's hot paths are written for this (module state, shifts,
one cover check per redraw), and what remains is the VM's.

**What closes them** (findings, each with the lead's ruling):
- attribute access: a cached hash per interned name (inputq, after
  iigs.wait; #17, approved);
- the drag's outline: `iigs.rect(..., xor=True)` (clipnative; #L11) and
  exposure: `iigs.clip` (#L9); deck's draw/erase and drawing-rule seams
  are ready for both;
- idle: a native wait for input or a deadline (iigs.wait, inputq);
- import time: the disk reader (~1.2 KB a second; ~0.4 s a 512-byte
  block) or the bytecode cache (lead's call; mailbox #12 (deck-impl)).

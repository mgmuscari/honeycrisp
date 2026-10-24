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
emulated disk at the real machine's speed: expect **about 34 seconds**
(about 39 with the widgets; measured in machine time, 2026-10-24) before
the first window appears. It's the disk, not a hang. After that, `import
deck` again at `>>>` is instant; a program you start with `run()` clears
the session, so it reads it from the disk again: the same 34-39 seconds.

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

## Measured targets (feature/deck; import times at main c9f5102)

Time on the emulated machine's clock (slow-RAM waits count), 320 mode,
the "neon" theme, measured by the pins in tests/threadsnake_deck.rs.

| Target (design) | Measured | Met? | Pinned at |
|---|---|---|---|
| A button press redraws only the button, inside one frame | the redraw 2.25 frames (the natives alone: 0.3); through the ADB, the press's first pixels 6 frames after the button goes down (lead: ≤ 4) | no | ≤ 2.5; ≤ 7 |
| Text input echoes a key inside one frame | 2.80 frames (natives: 0.2) | no | ≤ 3.0 |
| Dragging holds ≥ 20 updates a second (now: the outline follows, any size; lead #L10) | outline 14.9/s at every size with the pointer shown (iigs xor rect; 19.8/s with the pointer hidden during a drag) | no | ≥ 14.5 |
| A release within ~3 frames (120x64); ≤ 12 across a lower window, end to end (#L10, lead) | button up to the last screen change: 11 frames on the bare desk, 15 across a lower window (iigs.clip; was 37) | no | ≤ 12, ≤ 16 |
| An idle loop costs ≤ 10% of a frame | a window, no timers: 1.3% (iigs.wait, woken by input or a pointer move, sleeping to the next timer; was 29.7%); a label clock: 6.9%; **the demo, its clock on: 11.5%** (the method agreed with the verifier, which confirms it: `import demo`, 600 frames settled, a 600-frame window); the pointer's first move after quiet shows in 2 frames | yes, but the demo | ≤ 10%; ≤ 10%; demo ≤ 12.5%; ≤ 2 |
| A menu opens and closes with save-under, no full redraw | yes: restored byte for byte; open+close 12.8 frames, a highlight's move 4.25 | yes (as stated) | ≤ 14, ≤ 5 |
| (not a design target) `import deck` | from 800K 1,684 frames (28 s), with widgets 2,221 (37 s); from 140K 1,940 / 2,540: the disk's sources stripped (2/3 the bytes) and the ROM's track reads (main c9f5102). Before both: 2,797 / 3,751 | — | — |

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
- the drag (xor outline and clipped exposure in use since main
  89317cf): what remains is the pointer's hide and show each step (a
  product call: hide it during a drag for 19.8/s) and the release's
  natives at the lower window's full size;
- import time: the disk's copy is stripped (src/deck.rs strip: comments,
  docstrings past their first line, indentation; 66% the bytes, 8-13%
  faster: mailbox #26 (deck-impl)); what's left is the ROM's: ~100
  frames to open each file, the reader's ~1.2 KB a second, compiling.

**The web library's disk** is the app's own: `honeycrisp-disk --deck
deck.po`, then `scripts/pack-disk.sh --800k deck.po deck VERSION`.

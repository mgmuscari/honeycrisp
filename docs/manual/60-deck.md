# deck

deck, a library on disk: windows, buttons, inputs and menus on super hi-res, driven by callbacks.

---

## Contents {#contents}

deck draws a desktop of windows on super hi-res (320 or 640) and calls your functions when something is clicked, typed or due. It's Python, on a disk.

- [Getting deck](#get-deck) and [your first window](#first-window)
- [start and run](#start-run), [themes](#themes)
- [Windows](#windows), [more on windows](#windows-2)
- Widgets: [Label](#label), [Button](#button), [TextInput](#textinput), [Checkbox](#checkbox), [ProgressBar](#progressbar), [Panel](#panel), [ListView](#listview), [Menu and MenuButton](#menus)
- [Timers](#timers), [keys and focus](#keys)
- [Colour roles](#roles), [drawing](#drawing), [fonts](#fonts), [the pointer](#pointer)
- [Your own widget](#own-widget), [its events](#widget-events)
- [Keeping it fast](#cost)
- [Minesweeper](#minesweeper)

---

## Getting deck {#get-deck}

deck isn't in the ROM. It comes on its own disk, volume **DECK**.

- **On the web:** File ▸ Disk Library…, then Insert on **deck**.
- **In the desktop app's launcher:** tick "Library disk in drive 2 (import deck; import socket, ssl)".

Then, at `>>>`:

```python
import deck
print(deck.VERSION)
```

> Note: The first `import deck` reads its source at the real machine's disk speed: about **30 seconds** from the 800K disk, nearer 40 with the widgets. It's not a hang. Importing again at `>>>` is instant, but `run()` clears the session, so a program started with `run()` reads it again.

The disk's `/DECK/deck/CARD.txt` is a one-screen summary: `print(open('/DECK/deck/CARD.txt').read())`.

Next: [Your first window](#first-window)

---

## Your first window {#first-window}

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

Click the button and the label counts. Drag the window by its title bar. **Esc** ends `deck.run()` and brings the text screen back.

That's the whole pattern: make windows, add widgets with callbacks, then `deck.run()`.

Next: [start and run](#start-run)

---

## start and run {#start-run}

- `deck.start(mode=320, theme='neon', pointer=True)` turns super hi-res on in `mode` (320 or 640), paints the desk in `theme`'s colours, and forgets any windows, timers and key handlers from before. `pointer=False` draws no mouse pointer.
- `deck.run(root=None, text=True)` runs the app: input, timers and the pointer, one frame at a time, until **Esc** (when nothing else took it) or `deck.quit()`. `root`, a window, is raised first. With `text=True` the text screen comes back at the end.
- `deck.quit()` ends `run()` after this frame.

If you make a `deck.Window` before `start()`, deck starts in 320 mode with 'neon'.

`run()` sleeps while nothing happens, so an idle app costs almost nothing.

Next: [Themes](#themes)

---

## Themes {#themes}

A theme gives each [colour role](#roles) a colour. Three come with deck: **neon** (cyan on black, magenta accents), **amber** and **ice**.

`deck.theme.names()` lists them. `deck.theme.define(name, rgb320, rgb640)` adds one:

```python
import deck
from deck import theme
c = {'desk': 0x020, 'bg': 0x000, 'fg': 0x0F0, 'accent': 0xFF0, 'dim': 0x060, 'warn': 0xF00, 'ok': 0x0F8}
theme.define('green', c, (0x000, 0x060, 0xFF0, 0x0F0))
print(theme.names())
```

- `rgb320`: a dict of every role's `$0RGB` colour: desk, bg, fg, accent, dim, warn, ok.
- `rgb640`: four colours: bg, dim, accent, fg. In 640 mode the desk shares bg, warn shares accent and ok shares fg.

Then `deck.start(320, 'green')`.

Next: [Windows](#windows)

---

## Windows {#windows}

`deck.Window(title, x, y, w, h, on_close=None, closable=True, show=True)` opens a window on top, focused. (x, y, w, h) is its outer box in pixels; x and w snap out to whole bytes.

- Drag it by its title bar; a click anywhere on it raises it.
- The box at the left of the title bar closes it (unless `closable=False`), then calls `on_close()`.
- With `show=False` it stays hidden until `open()`.

Its methods:

- `add(widget)`: put a widget in it; returns the widget.
- `remove(widget)`: take one out.
- `open()`, `close()`: show it on top, or take it off.
- `set_focus(widget)`: give a widget the keys.
- `content_origin()`: the screen point where widgets' (0, 0) is, 4 pixels in and 12 down from the window's corner.

Widgets place themselves in the window's content, so (4, 4) is near its top left whatever the window's position.

Next: [More on windows](#windows-2)

---

## More on windows {#windows-2}

A window draws on itself in content coordinates:

- `win.fill(x, y, w, h, c)`, `win.frame(x, y, w, h, c)`
- `win.text(x, y, s, fg, bg=None, font=None)`
- `win.blit(x, y, w, h, data, key=None)`

`win.rect` is its box, `win.children` its widgets, `win.focus` the focused one, `win.shown` whether it's on screen. `win.part_at(x, y)` says what is at a screen point (`'close'`, `'title'`, `'content'` or None), and `win.child_at(x, y)` the widget there.

`deck.wm` handles the stack:

- `wm.windows()`: open windows, bottom to top. `wm.focused()`: the top one.
- `wm.window_at(x, y)`: the top window at a point.
- `wm.raise_(win)`: bring one to the top.
- `wm.move(win, x, y)`: move the top window.

Nothing is saved under a window: what it uncovers is repainted.

Next: [Label](#label)

---

## Label {#label}

`Label(text, x, y, fg=None, bg=None, font=None, w=None)`: one line of text.

- `set(text)` changes it, redrawing at once.
- `fg` and `bg` are [colour roles](#roles); None means FG on BG.
- `font`: a [font](#fonts); None is the built-in 8x8.
- Without `w`, its box grows with longer text up to the window's edge. With `w`, it stays that wide. What doesn't fit is cut.

```python
import deck, iigs
from deck.widgets import Label
from deck import screen
w = deck.Window('LABELS', 20, 20, 200, 60)
w.add(Label('plain', 4, 4))
w.add(Label('warning', 4, 16, screen.WARN))
clock = w.add(Label('', 4, 28))
deck.every(60, lambda: clock.set('%d s' % (iigs.ticks() // 60)))
deck.run()
```

Next: [Button](#button)

---

## Button {#button}

`Button(label, x, y, on_click=None, w=None)`: a label in a box, 12 pixels high and 8 a letter plus 8 wide unless you give `w`.

- `on_click()` is called when the mouse button is released over it. While held over it, it shows pressed.
- Focused (by a click or Tab), **Space** or **Return** clicks it.

```python
import deck
from deck.widgets import Button, Label
w = deck.Window('BUTTONS', 20, 20, 200, 60)
say = w.add(Label('', 4, 30))
w.add(Button('YES', 4, 4, on_click=lambda: say.set('yes')))
w.add(Button('NO', 44, 4, on_click=lambda: say.set('no')))
w.add(Button('QUIT', 80, 4, on_click=deck.quit))
deck.run()
```

Next: [TextInput](#textinput)

---

## TextInput {#textinput}

`TextInput(x, y, w, text='', on_enter=None, on_change=None, max=255)`: a line of typing, `w` pixels wide (8 a character), 10 high. Longer text scrolls.

- Printable keys insert at the caret; Delete removes the character before it; the left and right arrows move it.
- **Return** calls `on_enter(text)`. `on_change(text)` runs after every edit.
- `set(text)` replaces the text; `.text` reads it. `max` caps its length.

```python
import deck
from deck.widgets import TextInput, Label
w = deck.Window('UPLINK', 20, 20, 200, 60)
log = w.add(Label('type and press Return', 4, 20))
box = w.add(TextInput(4, 4, 180, on_enter=lambda s: log.set('> ' + s)))
w.set_focus(box)
deck.run()
```

A click on it gives it the focus too.

Next: [Checkbox](#checkbox)

---

## Checkbox {#checkbox}

`Checkbox(label, x, y, checked=False, on_change=None)`: a small box and a label.

- A click, or **Space** when it has the focus, turns it over and calls `on_change(checked)`.
- `.checked` is its state; `toggle()` turns it over from code.

```python
import deck
from deck.widgets import Checkbox, Label
w = deck.Window('OPTIONS', 20, 20, 200, 60)
st = w.add(Label('sound off', 4, 30))
def turned(on):
    st.set('sound on' if on else 'sound off')

w.add(Checkbox('SOUND', 4, 4, False, turned))
deck.run()
```

Next: [ProgressBar](#progressbar)

---

## ProgressBar {#progressbar}

`ProgressBar(x, y, w, value=0, max=100, h=8)`: a bar filled `value / max` of its width.

- `set(value)` moves it, clamped to 0..max, and draws only the part that changed.
- `.value` and `.max` read back.

```python
import deck
from deck.widgets import ProgressBar
w = deck.Window('LOADING', 20, 20, 200, 40)
bar = w.add(ProgressBar(4, 4, 180))
def tick():
    bar.set(bar.value + 5)

deck.every(6, tick)
deck.run()
```

It fills in two seconds and stays full.

Next: [Panel](#panel)

---

## Panel {#panel}

`Panel(x, y, w, h, title=None)`: a framed box, with an optional title in its top edge, to group widgets.

- `panel.add(widget)` places the widget relative to the panel's inside, and puts it in the window. Add the panel to its window first.
- `panel.inner()` is the inside `(x, y, w, h)` in window content coordinates.

```python
import deck
from deck.widgets import Panel, Checkbox
w = deck.Window('SETUP', 20, 20, 200, 80)
p = w.add(Panel(4, 4, 180, 50, 'AUDIO'))
p.add(Checkbox('MUSIC', 0, 0, True))
p.add(Checkbox('EFFECTS', 0, 12))
deck.run()
```

Next: [ListView](#listview)

---

## ListView {#listview}

`ListView(x, y, w, rows, items=(), on_select=None)`: a list of strings, `rows` of them visible, one selected.

- A click selects an item; releasing over it calls `on_select(i, item)`.
- Focused, the up and down arrows move the selection, scrolling a row at a time, and **Return** calls `on_select`.
- `set_items(items)` replaces the list; `select(i)` selects (and scrolls to) item i; `.selected` is its index, -1 when empty.
- x and w are rounded to multiples of 4. Each row is 9 pixels.

```python
import deck
from deck.widgets import ListView, Label
w = deck.Window('FILES', 20, 20, 200, 90)
got = w.add(Label('', 4, 64))
names = ['APPLE', 'BANANA', 'CHERRY', 'DATE', 'ELDER', 'FIG', 'GRAPE']
lv = w.add(ListView(4, 4, 120, 6, names, lambda i, s: got.set(s)))
deck.run()
```

Next: [Menu and MenuButton](#menus)

---

## Menu and MenuButton {#menus}

`Menu(items, on_pick=None)`: a pop-up list. `open(x, y)` shows it on top of everything at screen (x, y), saving what it covers, and takes the mouse and keys until it closes.

- Releasing over an item, or choosing with the arrows and **Return**, calls `on_pick(i, item)`.
- A press outside it, or **Esc**, closes it with nothing picked. `close()` closes it from code.

`MenuButton(label, x, y, items, on_pick=None, w=None)` is a button that opens a menu just under itself.

```python
import deck
from deck.widgets import MenuButton, Label
w = deck.Window('MENU', 20, 20, 200, 100)
got = w.add(Label('pick one', 4, 30))
w.add(MenuButton('FILE', 4, 4, ['OPEN', 'SAVE', 'QUIT'], lambda i, s: deck.quit() if s == 'QUIT' else got.set(s)))
deck.run()
```

Next: [Timers](#timers)

---

## Timers {#timers}

- `deck.every(n, f)` calls `f()` every `n` frames (60 a second), from now.
- `deck.after(n, f)` calls `f()` once, `n` frames from now.

Both return a timer; `t.cancel()` stops it. A timer that comes due late fires once, then keeps its period from its deadline. Timers run inside `deck.run()`; `deck.start()` forgets them.

```python
import deck
from deck.widgets import Label
w = deck.Window('TIMER', 20, 20, 160, 40)
n = w.add(Label('0', 4, 4))
secs = [0]
def second():
    secs[0] += 1
    n.set(str(secs[0]))
    if secs[0] == 10:
        t.cancel()

t = deck.every(60, second)
deck.run()
```

The count stops at 10: a timer can cancel itself.

Next: [Keys and focus](#keys)

---

## Keys and focus {#keys}

A key goes first to an open [menu](#menus), then to the top window's focused widget, then to your handlers (the last added first). Each returns True if it took the key. If nobody took it, **Esc** ends `deck.run()`.

**Tab** moves the focus to the window's next focusable widget; so does a click, or `win.set_focus(w)`.

`deck.on_key(f)` adds a handler: `f(code, mods)` returns True if it took the key. Codes and mods are [iigs.events()'s](50-iigs#events): Return 13, Esc 27, left 8, right 21, up 11, down 10.

```python
import deck
from deck.widgets import Label
w = deck.Window('KEYS', 20, 20, 160, 40)
k = w.add(Label('press keys', 4, 4))
def key(code, mods):
    k.set('code %d mods %d' % (code, mods))
    return code != 27

deck.on_key(key)
deck.run()
```

Next: [Colour roles](#roles)

---

## Colour roles {#roles}

deck code names colours by **role**, never by palette number, so every theme and both modes work. The roles are numbers in `deck.screen`, set by `start()`:

| Role | Used for |
|---|---|
| `screen.DESK` | the desktop |
| `screen.BG` | a window's body |
| `screen.FG` | text |
| `screen.ACCENT` | the focused title, buttons, the selection |
| `screen.DIM` | frames, what's inactive |
| `screen.WARN` | warnings |
| `screen.OK` | good news |

`screen.role('fg')` gives a role's number by name. In 320 mode each role has its own palette entry, and entries 7-15 keep the standard colours. In 640 mode there are four: DESK and BG share one, WARN shows as ACCENT and OK as FG.

Next: [Drawing](#drawing)

---

## Drawing {#drawing}

`deck.screen` draws for a window, under deck's rule: a draw reaches the screen only where no window above covers it. Pass the window as `layer`; None means the desktop.

- `screen.fill(x, y, w, h, c, layer=None)`
- `screen.frame(x, y, w, h, c, layer=None)`: a 1-pixel outline.
- `screen.text(x, y, s, fg, bg=None, font=None, layer=None)`: returns the x after `s`.
- `screen.blit(x, y, w, h, data, key=None, layer=None)`
- `screen.text_size(s, font=None)`: `(w, h)` in pixels.

> Note: deck's boxes are `(x, y, w, h)`, a corner and a size. `iigs.fill` and `iigs.rect` take two corners.

`screen.W`, `screen.H`, `screen.MODE` and `screen.PPB` (pixels a byte) describe the mode. A covered draw is skipped and the widget is repainted when uncovered.

Next: [Fonts](#fonts)

---

## Fonts {#fonts}

`deck.font` makes faces for `Label`, `screen.text` and `iigs.text_at`:

- `font.thin()`: the built-in 8x8 face (a new copy).
- `font.bold()`: every stroke 2 pixels wide.
- `font.display()`: a taller, 12-row bold face, for titles.
- `font.height(face)`: its rows (None: 8).
- `font.measure(s, face=None)`: `(w, h)` of `s`, lines included.

```python
import deck
from deck import font
from deck.widgets import Label
w = deck.Window('FONTS', 20, 20, 200, 60)
w.add(Label('DISPLAY', 4, 4, font=font.display()))
w.add(Label('bold text', 4, 20, font=font.bold()))
w.add(Label('thin text', 4, 32))
deck.run()
```

Faces are built once, when first asked for, and kept.

Next: [The pointer](#pointer)

---

## The pointer {#pointer}

deck draws the mouse pointer itself, as a compiled sprite with what it covers saved and put back. `deck.start(pointer=False)` leaves it out.

`deck.cursor.init(shape=ARROW, fg=None, outline=None)` changes its shape: a tuple of equal-length strings, one per row, `'X'` the outline, `'o'` the fill, `' '` clear. The tip is the top left. The colours default to FG and BG.

```python
import deck
from deck import cursor
deck.start(320, 'ice')
cross = ('  X  ', '  X  ', 'XXoXX', '  X  ', '  X  ')
cursor.init(cross)
w = deck.Window('CROSS', 40, 40, 160, 60)
deck.run()
```

Call `cursor.init()` after `deck.start()`, which builds the arrow.

Next: [Your own widget](#own-widget)

---

## Your own widget {#own-widget}

Subclass `widgets.Widget(x, y, w, h)`. Draw in `paint()`, at `self.at()` (your top left on the screen), as `self.win`'s:

```python
import deck
from deck import screen, widgets
class Cell(widgets.Widget):
    on = False
    def paint(self):
        x, y = self.at()
        screen.fill(x, y, self.w, self.h, screen.ACCENT if self.on else screen.DIM, self.win)
    def on_down(self, x, y):
        self.on = not self.on
        self.redraw()

w = deck.Window('CELLS', 20, 20, 120, 60)
for i in range(5): w.add(Cell(i * 20, 4, 16, 16))

deck.run()
```

Click a cell to light it. Call `self.redraw()` after a change: it repaints now, or later if a window covers it.

Next: [Your widget's events](#widget-events)

---

## Your widget's events {#widget-events}

Define any of these; deck calls them if present. x and y are in the window's content coordinates.

- `on_down(x, y)`: the button went down on it. Your widget then gets the moves and the release.
- `on_move(x, y)`: the pointer moved while the button is held.
- `on_up(x, y, inside)`: released; `inside` says whether over your widget.
- `on_key(code, mods)`: a key while focused; return True if you took it.
- `on_focus(on)`: it gained or lost the focus.

Set the class attribute `focusable = True` to receive keys and Tab.

For a modal layer of your own (as `Menu` is), `deck.events.grab(obj)` sends every press, move and key to it, in screen coordinates, until `deck.events.release()`.

Next: [Keeping it fast](#cost)

---

## Keeping it fast {#cost}

On the IIgs a Python line costs about 1% of a frame, so a frame holds about 100. deck's own redraws are built for that; yours should be too.

- Redraw only what changed: call the widget's `set()` or `redraw()`, not a whole window.
- Keep timer callbacks short; work every second, not every frame.
- Module globals are cheap; instance attributes cost several times more, and more for long names. Read one into a local once in a loop.
- `*` and `//` are slow-ish: use shifts (`<< 3`, `>> 1`) where you can.
- Measured: a button's press redraws in about 2 frames, a typed key echoes in about 3, and an idle window costs about 1% of the machine.

Next: [Minesweeper](#minesweeper)

---

## Minesweeper {#minesweeper}

Minesweeper is a deck game in the Disk Library, and Help ▸ Getting Started walks you through it.

1. File ▸ Disk Library…: insert **deck** into Disk 1 and **Minesweeper** into Disk 2.
2. At `>>>`, type `import MINES`. It loads deck too: about a minute, once.
3. Type `MINES.main()`.

Click a cell to uncover it. Press **f** (or the FLAG button) to switch to flagging, and click to place a flag. **n** or NEW starts a new game. The close box ends it.

Its source, MINES.PY on the Minesweeper disk, is a good model (open it with `open()` or list it at `>>>`): one custom widget (`Board`) that paints cells and takes clicks and keys, a Label for status, two Buttons, and `on_key` for the shortcuts.

Back to [Contents](#contents)

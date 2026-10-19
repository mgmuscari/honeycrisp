# deck: a cyberdeck UI library on disk

**Status:** DRAFT · **Weight:** design (a new public library API that
agents build on; no ROM change) · **Test command:** the library's own
CPython tests, the emulator pins (screen bytes and cycles), the global
lints; gate.sh at part boundaries.

## Situation

Maddy, 2026-10-19: "for building the cyberdeck os, we should build the
primitives from the outside as libraries to load from disk, and let the
agent play legos with window manager bits, routines for buttons, inputs,
etc." Her calls:
- **Modes:** both 320 and 640, chosen at start.
- **Input:** callbacks.
- **Builder:** a team from this design.

Why:
- **The agent's window-manager run** (2026-10-19) spent most of its steps
  on infrastructure: a font, writing files, drawing windows by hand.
- **The interpreter is now the bottleneck** (the sprite demo: ~12,000
  cycles of Python per ball against ~2,700 to draw it). Library code
  written once, profiled, and pushed onto the natives beats code an agent
  writes in 30-second slices.
- **ROM is nearly full,** so this is a disk library: updated freely,
  imported like any package.

What exists to build on:
- **iigs natives:** `shr`, `palette`, `scb`, `fill`, `rect`, `line`, `blit`,
  `grab`, `copy`, `text_at` with fonts at any x and height, `font()`,
  `sprite`/`draw` (compiled, `mask=`), `vbl`, `ticks`, `mouse`.
- **Python:** `bytearray`, block `peek`/`poke`, `os.listdir`.
- **Packages:** imported from disk folders (T6a). honeycrisp-disk builds
  a ProDOS image from a folder, with PYNAMES.

## Proposal

### The package (libs/deck/, built into deck.po)

| Module | What it gives |
|---|---|
| `deck.screen` | `start(mode=320, theme=…)`; colour *roles* (desk, bg, fg, accent, dim, warn, ok) mapped per mode; dirty rectangles; layers and the drawing rule (below) |
| `deck.theme` | named themes (neon, amber, ice); each fills the roles for 320 (16 colours) and 640 (one 4-colour palette on every line) |
| `deck.font` | faces built from `iigs.font()` (bold, thin, a 12-row display face); `measure(s)` |
| `deck.wm` | `Window(title, x, y, w, h)`, z-order, focus, drag by title, close box, raise; exposure repaints (no per-window save-under); `copy` for drags |
| `deck.widgets` | Label, Button, TextInput, ListView, Menu (dropdown with save-under), ProgressBar, Panel (layout box), Checkbox |
| `deck.events` | the loop: mouse (`iigs.mouse`), keys (`$C000`), timers `every(ticks, f)` and `after(ticks, f)`, paced by `vbl`; dispatch to the focused window and widget |
| `deck.cursor` | a compiled-sprite cursor, pre-shifted (2 phases in 320, 4 in 640) so any x draws at a whole byte; save-under; drawn last each frame |
| `deck.app` | `run(root)`: the loop until Esc or `app.quit()`; an app is a few lines |

**An app, as an agent would write it:**
```python
import deck
from deck.widgets import Button, Label, TextInput
w = deck.Window("UPLINK", 20, 20, 200, 100)
log = w.add(Label("idle", 4, 4))
w.add(TextInput(4, 20, 180, on_enter=lambda s: log.set("> " + s)))
w.add(Button("PING", 4, 40, on_click=lambda: log.set("pong")))
deck.run(w)
```

### The drawing rule (reviewer #2, lead #L2)

A draw reaches the screen only where no layer above its own covers it.
Covered while running, it is skipped and its layer marked stale; while
repainting it is clipped (fills exactly, text and blits by restoring the
covered bytes), and the layers above keep their bytes. So:
- **Save-under is only for transients** (a menu, a drag, the cursor);
  nothing beneath one changes while it is up.
- **A raise, close or move repaints the exposed rectangle:** the desk,
  then each window touching it, bottom to top.
- **A covered window pauses** (a clock under another window stops) and
  is current again when it is exposed.

### Both modes

Code names colour *roles*, never colour numbers:
- **320:** a theme's roles map to entries 0-6 of palette 0 (desk is 0,
  so a cleared screen is desktop); 7-15 keep the standard colours.
- **640** (4 colours a line): one palette on every line, its four column
  groups alike: bg (and desk), dim, accent, fg. warn folds onto accent
  and ok onto fg. No per-window SCB bands: an SCB covers a whole line,
  and windows overlap and move.

Widths come in *cells*, the font's width; geometry is in pixels. Layout
helpers keep x byte-aligned (even in 320, ×4 in 640) wherever `blit`
needs it.

### Performance targets (measured in the emulator, not estimated)

- A button press redraws only the button, inside one frame.
- Text input echoes a key inside one frame.
- Dragging a window holds ≥ 20 updates a second, at the window sizes the
  demo uses.
- An idle loop costs ≤ 10% of a frame (sleeps in `vbl`).
- A menu opens and closes with save-under, and no full redraw.

### How agents learn it

- Every public name has a docstring; `help(deck.Button)` and `dir(deck)`
  show the API.
- **A short API card** (≤ 2 KB) ships on the disk as `deck/CARD.txt`
  (lead #L2 on reviewer #4): the host reads it from a mounted disk that
  holds the `deck` package and adds it to the prompt (a host-side unit
  after the context-budget work merges). The card says what each brick
  is for, with the example above.
- **The library disk:** the desktop launcher gets a "deck library"
  option, which mounts deck.po in drive 2: an 800K image, so the 3.5"
  drive 2 (Threadsnake never reads slot 6 drive 2; a 3.5" volume joins
  sys.path as '/DECK', and reads faster). The app embeds libs/deck
  (src/deck.rs) and builds it at launch, so it always matches. The web
  page's is the Disk Library's Insert for the `deck` entry (no bundled
  copy).

### How it's tested

- **Logic, in CPython:** a fake `iigs` module (a byte-exact pixel model of
  the SHR screen, already written for the text_at pins, reused) runs the
  library's own tests (hit-testing, z-order, dirty rectangles, event
  dispatch, layout) under CPython, quickly. The same tests run on the
  machine through the oracle (Threadsnake against CPython).
- **The machine:** Rust pins boot Palimpsest with deck.po, run scripted
  input (mouse moves, clicks, keys through the ADB), and check screen
  bytes and the cycle targets above.
- **A demo,** examples/deck_demo: three windows (a log, a clock, a
  form), dragging, a menu, typing. Maddy watches it.

## Consequences

- **A public API** that agents will lean on. Names are chosen once,
  documented in docstrings, and changed only with a deviation-style note.
- **No ROM change** is planned. If profiling shows a hot path that no
  native covers, a native is proposed separately, with its measurement.
- **Threadsnake's limits apply:** no floats; ints to 31 bits; one file
  open for writing at a time. The library avoids floats entirely.
  Anything it needs that Threadsnake lacks is reported as a finding, not
  worked around silently.
- **Disk:** deck.po is an 800K disk (the 3.5" drive; see above); the
  library fits a 140K one too (the tests build that).

## Units

1. **U1:** the fake-iigs CPython model and the test harness (CPython and
   on the machine); the disk build (honeycrisp-disk from libs/deck).
2. **U2:** `deck.screen` and `deck.theme`, both modes: roles, palettes,
   dirty rectangles, clipping.
3. **U3:** `deck.font`, `deck.wm` (windows, z-order, focus, drag,
   save-under) and `deck.cursor`.
4. **U4:** `deck.events` and `deck.app`: the loop, dispatch, timers, vbl
   pacing.
5. **U5:** `deck.widgets`: Label, Button, TextInput, Checkbox, ProgressBar,
   Panel.
6. **U6:** ListView and Menu, with save-under.
7. **U7:** the API card for the reference; the launcher and web
   library-disk option; the demo; the measured targets table.

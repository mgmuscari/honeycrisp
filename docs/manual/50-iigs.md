# IIgs Libraries

The iigs module (screens, drawing, sound, mouse and keys), memory, and files and disks from Python.

---

## Contents {#contents}

Threadsnake's built-in modules reach the machine itself. Start with [the iigs module](#iigs-module), or jump to a group.

- [Built-in modules](#builtin-modules): sys, math, string, os, iigs
- [Screens](#screen-modes): text, super hi-res, palettes, scan lines
- [Drawing](#drawing): points, lines, boxes, clipping, text, fonts
- [Bitmaps](#bitmaps): blit, grab, copy, sprites
- [Timing and animation](#timing): vbl, ticks, palette cycling, 3200 colours
- [Hi-res](#hires): the Apple II hi-res page
- [Mouse and keys](#mouse): mouse, the keyboard, events, wait
- [Sound](#sound-pitches): tones, voices, instruments, tracks
- [Memory](#peek-poke): peek and poke
- [Files](#files-paths): paths, open, os.listdir
- [Modules on disk](#import-disk): import, sys.path, save
- [Disks](#disk-names): names, making disks, floppies, hard disks
- [Example programs](#examples)

---

## The iigs module {#iigs-module}

`iigs` is the machine's own module. It has no CPython counterpart: under CPython, `import iigs` is a ModuleNotFoundError.

```python
import iigs
print(dir(iigs))
help(iigs.plot)
```

- Every call is a builtin (`<built-in function plot>`), so a call costs no Python frame.
- `help(iigs.name)` prints a call's signature and what it does.
- A file named `iigs.py` on a disk never hides it: Threadsnake finds `iigs` before `sys.path`.
- Nothing reads the mouse until you `import iigs`.

Next: [Built-in modules](#builtin-modules)

---

## Built-in modules {#builtin-modules}

Five modules live in the ROM, compiled on their first import:

| Module | What it has |
|---|---|
| `iigs` | the machine: screens, drawing, sound, input |
| `os` | `sep` and `listdir()` ([os](#os-listdir)) |
| `sys` | `modules`, `path`, `version` |
| `math` | the integer functions |
| `string` | the constants and `capwords` |

There is no `time` and no `random`. Time things with [iigs.ticks()](#timing), and see [Random numbers](#random).

`socket`, `ssl`, `http` and `json` come on a disk: see [Networking](70-network).

Next: [sys, math and string](#sys-math-string)

---

## sys, math and string {#sys-math-string}

```python
import sys, math, string
print(sys.version)
print(sys.path)
print(math.gcd(12, 18), math.lcm(4, 6), math.isqrt(50))
print(math.factorial(10), math.comb(5, 2), math.perm(5, 2))
print(math.prod([2, 3, 4]))
print(string.capwords('hello iigs world'))
print(string.hexdigits)
```

- `sys` has `modules`, `path` and `version`, nothing else.
- `math` has `gcd`, `lcm`, `isqrt`, `factorial`, `comb`, `perm` and `prod`. There are no floats, so no `sqrt` or `pi`.
- `string` has `ascii_letters`, `ascii_lowercase`, `ascii_uppercase`, `digits`, `hexdigits`, `octdigits`, `punctuation`, `printable`, `whitespace` and `capwords()`.

Next: [Random numbers](#random)

---

## Random numbers {#random}

There's no `random` module. A few lines make a generator good enough for games:

```python
seed = 12345
def rnd(n):
    global seed
    seed = (seed * 75 + 74) % 65537
    return seed % n

print([rnd(6) + 1 for i in range(10)])
```

`rnd(n)` gives 0 to n-1. Every run starts from the same seed, so it repeats. For a different game each time, seed it from the clock once: `seed = iigs.ticks() % 65537 + 1` after a key press.

Next: [Screens](#screen-modes)

---

## Screens {#screen-modes}

The machine shows one screen at a time:

- `iigs.text()`: the 40-column text screen, where `>>>` lives.
- `iigs.shr(mode=320, clear=True)`: super hi-res, 320 or 640 pixels across, 200 lines. `clear=False` keeps the picture already in memory.
- `iigs.hgr()`: the Apple II hi-res page 1, cleared ([Hi-res](#hires)).

```python
import iigs
iigs.shr(320)
iigs.fill(40, 40, 279, 159, 4)
iigs.wait(180)
iigs.text()
```

The picture stays up while you type, so your typing doesn't show. `iigs.text()` brings the prompt back.

> Note: An uncaught error, or Ctrl-C, turns text back on before its message prints, so an error is never hidden. A program that ends normally leaves its picture up.

Next: [Super hi-res memory](#shr-memory)

---

## Super hi-res memory {#shr-memory}

Super hi-res lives in bank `$E1`:

| Address | What |
|---|---|
| `$E12000` | the pixels: 200 lines of 160 bytes |
| `$E19D00` | a control byte (SCB) per line, 200 of them |
| `$E19E00` | 16 palettes of 16 colours, 2 bytes each |

- **320 mode:** 2 pixels a byte, 16 colours a line. The left pixel is the byte's high 4 bits.
- **640 mode:** 4 pixels a byte, 4 colours a line. The left pixel is bits 7-6.

Each line's SCB picks its mode and its palette, so one screen can mix 320 and 640 lines, and up to 256 colours ([Scan lines](#scb)).

You can [peek and poke](#peek-poke) all of it directly.

Next: [Palettes](#palettes)

---

## Palettes {#palettes}

`iigs.palette(n, i, rgb)` sets palette `n`'s colour `i` to `rgb`, a `$0RGB` value: 4 bits each of red, green and blue, `0x000` to `0xFFF`.

```python
import iigs
iigs.shr(320)
for i in range(16):
    iigs.palette(0, i, i * 0x111)
    iigs.fill(i * 20, 0, i * 20 + 19, 199, i)

iigs.wait(180)
iigs.text()
```

That paints 16 bars from black to white.

`shr()` sets the default palettes. In 320 mode that's QuickDraw II's: 0 black, 1 dark grey, 2 brown, 3 purple, 4 blue, 5 dark green, 6 orange, 7 red, 8 peach, 9 yellow, 10 green, 11 light blue, 12 lilac, 13 periwinkle, 14 light grey, 15 white. In 640 mode it's black, blue, orange, white.

Next: [Scan lines](#scb)

---

## Scan lines {#scb}

`iigs.scb(y, v)` sets line `y`'s control byte. Bits 0-3 pick the line's palette (0-15); bit 7 (`0x80`) makes it a 640 line.

```python
import iigs
iigs.shr(320)
for p in range(1, 16):
    iigs.palette(p, 1, p * 0x011)

iigs.clear(1)
for y in range(200):
    iigs.scb(y, y * 15 // 200 + 1)

iigs.wait(180)
iigs.text()
```

Every pixel is colour 1, but each band of lines reads it from another palette, so the screen fades in bands. With 16 palettes, up to 256 colours show at once.

Next: [Drawing](#drawing)

---

## Drawing {#drawing}

Coordinates are pixels from the top left: x across, y down. A colour is 0-15 on a 320 line, 0-3 on a 640 line.

- `iigs.clear(c=0)`: every pixel colour `c`.
- `iigs.plot(x, y, c)`: one pixel.
- `iigs.pixel(x, y)`: the colour at (x, y).
- `iigs.line(x0, y0, x1, y1, c)`: a line between two points.

```python
import iigs
iigs.shr(320)
for x in range(0, 320, 16):
    iigs.line(160, 199, x, 0, x // 16 % 15 + 1)

iigs.plot(160, 100, 15)
print(iigs.pixel(160, 100))
iigs.wait(180)
iigs.text()
```

Next: [Boxes](#boxes)

---

## Boxes {#boxes}

A box is given by two opposite corners, both included.

- `iigs.rect(x0, y0, x1, y1, c, xor=False)`: the outline.
- `iigs.fill(x0, y0, x1, y1, c)`: the box filled.

With `xor=True`, `rect` exclusive-ors colour `c` into the pixels, so drawing the same rectangle twice puts the screen back. That's how a rubber-band outline moves without saving what's under it.

```python
import iigs
iigs.shr(320)
iigs.fill(20, 20, 299, 179, 4)
iigs.rect(10, 10, 309, 189, 15)
for i in range(60):
    iigs.rect(100, 60, 220, 140, 15, xor=True)
    iigs.vbl()

iigs.text()
```

Next: [Edges and limits](#draw-limits)

---

## Edges and limits {#draw-limits}

Drawing is clipped to the screen: what falls off it isn't drawn, and no error is raised.

- `line`, `rect`, `fill` and `hline` take coordinates from -4096 to 4095. Past that is a ValueError, never a wrap.
- `plot`, `pixel` and `hplot` take any int. Off the screen, `plot` draws nothing and `pixel` is a ValueError.
- A colour past 3 is a ValueError when any on-screen line the call touches is a 640 line, wherever x is.
- A call whose rows are all off the screen draws nothing and raises nothing.

To draw only inside part of the screen, use [clip](#clip).

Next: [Clipping](#clip)

---

## Clipping {#clip}

`iigs.clip(x0, y0, x1, y1)` limits every later drawing call to that box, corners included. `iigs.clip()` (or `clip(None)`) lifts it. Each call returns the clip it replaced, as `(x0, y0, x1, y1)`, so you can put it back.

```python
import iigs
iigs.shr(320)
old = iigs.clip(100, 50, 219, 149)
for x in range(0, 320, 8):
    iigs.line(x, 0, 319 - x, 199, x // 8 % 15 + 1)

iigs.clip(*old)
iigs.rect(99, 49, 220, 150, 15)
iigs.wait(180)
iigs.text()
```

With no clip set, `clip()` returns `(0, 0, 639, 199)`.

Next: [Text on super hi-res](#text-at)

---

## Text on super hi-res {#text-at}

`iigs.text_at(x, y, s, fg=15, bg=None, font=None)` draws `s` with its top left at (x, y), 8 pixels a character. It returns the x just past the text, so you can continue a line.

- `fg`: the ink colour.
- `bg`: the colour behind each character, or `None` to let the picture show through.
- `font`: a font bytearray, or `None` for the built-in 8x8 one ([Fonts](#fonts)).

```python
import iigs
iigs.shr(320)
iigs.fill(0, 0, 319, 199, 4)
x = iigs.text_at(8, 8, 'SCORE ', 14)
iigs.text_at(x, 8, '1200', 9, 0)
iigs.text_at(8, 30, 'see-through', 15)
iigs.wait(180)
iigs.text()
```

Text is clipped like everything else. A `'\n'` doesn't start a new line: draw each line with its own y.

Next: [Fonts](#fonts)

---

## Fonts {#fonts}

A font is a bytearray of 95 glyphs, `' '` to `'~'` in order. Each glyph is `h` bytes, one byte a row, bit 7 the leftmost pixel; every glyph is 8 pixels wide. `h` is the font's length divided by 95.

`iigs.font()` returns a new copy of the built-in 8x8 font (760 bytes), for you to change.

```python
import iigs
bold = iigs.font()
for i in range(len(bold)):
    bold[i] = bold[i] | bold[i] >> 1

iigs.shr(320)
iigs.text_at(8, 8, 'thin', 15)
iigs.text_at(8, 20, 'bold', 15, None, bold)
iigs.wait(180)
iigs.text()
```

Next: [Bitmaps](#bitmaps)

---

## Bitmaps {#bitmaps}

`iigs.blit(x, y, w, h, data, key=None)` draws a `w` by `h` picture from `data`, a bytearray or str packed as the screen packs it ([memory](#shr-memory)): in 320 mode a row is `w // 2` bytes.

- x and w must be whole bytes: even in 320 mode, multiples of 4 in 640. Otherwise ValueError.
- `key`: a colour that shows through, for shapes that aren't square.
- It's clipped. The mode is that of line y.

```python
import iigs
iigs.shr(320)
iigs.fill(0, 0, 319, 199, 4)
row = bytearray([0x9F, 0xF9, 0x9F, 0xF9])
pic = (row + bytearray([0xF9, 0x9F, 0xF9, 0x9F])) * 4
for x in range(0, 320, 16):
    iigs.blit(x, 96, 8, 8, pic, key=15)

iigs.wait(180)
iigs.text()
```

Each byte is two pixels: `0x9F` is yellow then white. With `key=15` the white is see-through.

Next: [Grab and put back](#grab)

---

## Grab and put back {#grab}

`iigs.grab(x, y, w, h)` returns the box's screen bytes as a new bytearray, packed as `blit` takes them (0 for any part off the screen). Blit them back to restore what was there: a save-under, for pop-ups and pointers.

```python
import iigs
iigs.shr(320)
iigs.fill(0, 0, 319, 199, 5)
under = iigs.grab(100, 80, 120, 40)
iigs.fill(100, 80, 219, 119, 15)
iigs.text_at(112, 96, 'POP-UP!', 7)
iigs.wait(90)
iigs.blit(100, 80, 120, 40, under)
iigs.wait(90)
iigs.text()
```

The same rule applies as for `blit`: x and w in whole bytes.

Next: [Scrolling with copy](#copy)

---

## Scrolling with copy {#copy}

`iigs.copy(x0, y0, x1, y1, dx, dy)` moves the box with corners (x0, y0) and (x1, y1) by `dx` across and `dy` down, in whole bytes, clipped. It's how you scroll: one call moves the whole band without a round trip through Python. A full-width 8-line band moves in under a frame.

```python
import iigs
iigs.shr(320)
for i in range(100):
    iigs.copy(0, 9, 319, 199, 0, -8)
    iigs.fill(0, 192, 319, 199, 0)
    iigs.text_at(i * 8 % 300, 192, '*', i % 15 + 1)
    iigs.vbl()

iigs.text()
```

Each step moves everything below line 9 up by 8 lines and draws a new row at the bottom.

Next: [Sprites](#sprites)

---

## Sprites {#sprites}

`iigs.sprite(w, h, data, key=None, mask=None)` compiles a bitmap (as `blit` takes it) into 65816 code, once. `iigs.draw(s, x, y)` then draws it three or more times faster than `blit`.

- `key`: a colour that shows through, as blit's.
- `mask`: a second bitmap of the same size and packing; a pixel shows where its mask pixel isn't 0. Use it to keep all 16 colours. Not with `key`.
- The sprite keeps a copy of `data`: changing the bytearray later changes nothing.
- It's compiled for the mode of line 0 at the time. Off the screen, at an odd x or on a line of the other mode, `draw` falls back to blit, which is slower but the same.

```python
import iigs
iigs.shr(320)
box = bytearray([0x77] * 32)
s = iigs.sprite(8, 8, box)
for x in range(0, 312, 2):
    iigs.draw(s, x, 96)
    iigs.vbl()

iigs.text()
```

Next: [Timing](#timing)

---

## Timing {#timing}

- `iigs.vbl()` waits for the next vertical blank, when the beam is off the screen. Draw right after it and the picture won't tear; call it once a loop and the loop runs at a steady 60 (or 30, 20...) updates a second.
- `iigs.ticks()` counts frames (60 a second) since `import iigs`. Time things by the difference.
- `iigs.wait(frames)` sleeps up to `frames` (0-32767), or until input ([wait](#wait)).

```python
import iigs
t = iigs.ticks()
n = 0
for i in range(1000):
    n += i

print(iigs.ticks() - t, 'frames')
```

ticks() counts the frames the program sees. A single builtin that runs for longer than a frame (`sorted()` on 2,000 items, a disk read) loses most of the frames it spans, so it runs slow over such work. A loop paced by `vbl()` is counted exactly.

Next: [Animating](#animating)

---

## Animating {#animating}

A Python line costs about 1% of a frame, so redraw only what moves:

- Give a moving sprite a margin of background colour as wide as its biggest step. Each draw then erases where it was, with nothing saved.
- Pace each update with `vbl()`.
- Change colours, not pixels: [palette cycling](#palette-cycling).

```python
import iigs
iigs.shr(320)
ball = bytearray(5) + bytearray([0, 0xFF, 0xFF, 0xFF, 0]) * 8 + bytearray(5)
s = iigs.sprite(10, 10, ball)
x, dx = 0, 2
for i in range(300):
    iigs.draw(s, x, 95)
    x += dx
    if x <= 0 or x >= 310: dx = -dx
    iigs.vbl()

iigs.text()
```

Next: [Palette cycling](#palette-cycling)

---

## Palette cycling {#palette-cycling}

Change a palette entry and every pixel of that colour changes at once, with nothing redrawn. Rotate a run of entries and stripes seem to move.

```python
import iigs
iigs.shr(320)
for i in range(1, 16):
    iigs.fill(i * 20, 0, i * 20 + 19, 199, i)

ramp = [0x00F, 0x04F, 0x08F, 0x0CF, 0x0FF, 0x0FC, 0x0F8, 0x0F4, 0x0F0, 0x4F0, 0x8F0, 0xCF0, 0xFF0, 0xFC0, 0xF80]
for t in range(120):
    for i in range(1, 16):
        iigs.palette(0, i, ramp[(i + t) % 15])
    iigs.vbl()

iigs.text()
```

For speed, write a whole palette with one [poke](#peek-poke) of 32 bytes at `0xE19E00 + 32 * n` (each entry low byte first). `import sprites`, on the Examples disk in the [Disk Library](10-desktop#library), animates a star field this way.

Next: [3200 colours](#show3200)

---

## 3200 colours {#show3200}

`iigs.show3200(pixels, palettes, frames=0)` shows a picture with its own 16 colours on every line: up to 3200 at once. It rewrites the palettes as the beam draws.

- `pixels`: 32,000 bytes, 200 lines of 320-mode pixels.
- `palettes`: 6,400 bytes, 16 `$0RGB` colours for each line, 2 bytes each (low byte first: green and blue, then red).
- `frames`: how long to show it; 0 means until a key. A key ends it early either way, and it takes that key. Ctrl-C raises KeyboardInterrupt.

```python
import iigs
px = bytearray(i * 17 for i in range(16) for _ in range(10)) * 200
pal = bytearray(x for i in range(16) for x in (0, i)) * 200
rows = [bytearray(g << 4 | i % 16 for i in range(32)) for g in range(16)]
for y in range(200):
    pal[y * 32:y * 32 + 32:2] = rows[y * 16 // 200][y % 16:y % 16 + 16]

iigs.show3200(px, pal, 600); iigs.text()
```

Sixteen bands across the screen, each in its own colour on every line: red rises left to right, green top to bottom, and blue steps on every line. That's 3,200 different colours at once. Building the palettes takes about 4 seconds; the picture stays 10 seconds, or until a key.

The last line does both calls at once: typed on separate lines, the next line's first key would end the picture, and be taken.

Next: [3200 colours: the rules](#show3200-rules)

---

## 3200 colours: the rules {#show3200-rules}

- show3200 uses memory `$01:6000` to `$01:A00F` for its own code and leaves it there. Anything you poked into that range is lost.
- It changes the SCBs: line L uses palette 15 - (L mod 16).
- When it returns, the picture stays on the screen, but only lines 184-199 keep their right colours.
- While [events](#events) are being captured, `frames=0` waits forever: the capture has the key. Stop the capture first, or give it frames.

`import show3200`, on the Examples disk in the [Disk Library](10-desktop#library), shows diagonal rainbows of nearly 3200 colours (its palettes take a while to build in Python; any key ends it).

Next: [Hi-res](#hires)

---

## Hi-res {#hires}

The Apple II's own hi-res page: 280 by 192, in Applesoft's colours.

- `iigs.hgr()`: hi-res page 1 on, cleared.
- `iigs.hplot(x, y, c)`: a dot, in Applesoft's HCOLOR `c`.
- `iigs.hline(x0, y0, x1, y1, c)`: a line.

HCOLOR is 0-7: 0 black, 1 green, 2 violet, 3 white, 4 black, 5 orange, 6 blue, 7 white.

```python
import iigs
iigs.hgr()
for x in range(0, 280, 10):
    iigs.hline(0, 191, x, 0, x // 10 % 7 + 1)

iigs.hplot(140, 96, 3)
iigs.wait(180)
iigs.text()
```

Next: [The mouse](#mouse)

---

## The mouse {#mouse}

`iigs.mouse()` returns `(x, y, down)`: the pointer, in the pixels of its line's mode (0-319 or 0-639 across, 0-199 down), and whether the button is held.

```python
import iigs
def scribble():
    iigs.shr(320)
    while True:
        x, y, down = iigs.mouse()
        if down: iigs.plot(x, y, 15)

scribble()
```

Hold the button to draw; Ctrl-C stops it. The machine draws no pointer of its own: draw one yourself, as [deck](60-deck) does. In text and hi-res, `mouse()` gives the last super hi-res position and the live button.

`import paint`, on the Examples disk in the [Disk Library](10-desktop#library), is this with lines between the points.

Next: [The keyboard](#keyboard)

---

## The keyboard {#keyboard}

`iigs.key()` returns the next key's code, or `None` if no key is waiting. `iigs.key(True)` waits for one:

```python
import iigs
print('you pressed', iigs.key(True))
```

Some codes: Return 13, Esc 27, Tab 9, Delete 127, Space 32, left arrow 8, right 21, up 11, down 10. Letters are their ASCII codes.

It holds one key: a second key pressed before you take the first replaces it. It gives no modifiers. To catch every key and click, with Shift and the rest, use [events](#events). While `iigs.events` is capturing, `key()` is `None` and `key(True)` is a `RuntimeError`: the capture has the keys.

Underneath, the keyboard is two addresses: `peek(0xC000)` is 128 or more when a key is waiting, its low 7 bits the code, and `poke(0xC010, 0)` takes it. A program that reads them sees only the real keyboard, so an attached agent can't type into it; that is how `http.getpass` keeps your password out of its reach. A program that uses `iigs.key()` or `input()` can be driven by an agent.

Next: [Events](#events)

---

## Events {#events}

`iigs.events(True)` starts capturing input: once a frame, the machine queues every key and every press and release of the button, so a slow loop misses nothing.

- `iigs.events()` returns the queue as a list, and empties it.
- `iigs.events(False)` stops the capture. Reaching `>>>` stops it too.

Each item is a tuple:

| Event | Means |
|---|---|
| `('down', x, y)` | the button went down at (x, y) |
| `('up', x, y)` | it came up |
| `('key', code, mods)` | a key; code 0-127 |
| `('dropped', n)` | the queue (32 events) was full and n were lost |

`mods` adds Shift 1, Control 2, Option 64 and Open-Apple 128. Ctrl-C is never captured: it still stops the program.

While capturing, `peek(0xC000)` sees no keys: the capture has them.

Next: [An event loop](#wait)

---

## An event loop {#wait}

`iigs.wait(frames)` sleeps until an event is queued or the pointer moves, or until `frames` pass (0-32767). It returns True if events are waiting. Without a capture, it just sleeps.

```python
import iigs
def loop():
    iigs.events(True)
    while True:
        iigs.wait(60)
        for e in iigs.events():
            print(e)
            if e[0] == 'key' and e[1] == 27:
                return

loop()
```

Click and type; Esc ends it. A loop that waits this way costs almost nothing while nothing happens.

Next: [Sound](#sound-pitches)

---

## Pitches {#sound-pitches}

The sound calls play the IIgs's Ensoniq chip. A pitch is an int in **hundredths of a hertz**: 44000 is A4 (440 Hz). The range is 2000-1000000; for `note()` and tracks, 0 is a rest.

| Note | C4 | D4 | E4 | F4 | G4 | A4 | B4 | C5 |
|---|---|---|---|---|---|---|---|---|
| Pitch | 26163 | 29366 | 32963 | 34923 | 39200 | 44000 | 49388 | 52325 |

Each octave doubles: C3 is 13081, C6 is 104650. A duration is in frames, 60 a second.

```python
import iigs
for p in [26163, 32963, 39200, 52325]:
    iigs.tone(p, 15)

```

Next: [Tones](#tone)

---

## Tones {#tone}

`iigs.tone(pitch, frames)` plays one pitch for `frames` and returns when it ends. Nothing else runs meanwhile.

```python
import iigs
iigs.tone(44000, 30)
iigs.tone(22000, 30)
```

Ctrl-C, or any error, stops the note at once.

For sound that plays while your program goes on, use the [voices](#voices).

Next: [Voices](#voices)

---

## Voices {#voices}

Eight voices, 0-7, play under your program.

- `iigs.note(v, pitch, frames=60)` sounds voice `v` now and stops it after `frames`, unless another `note()` renews it first. Pitch 0 is a rest.
- `iigs.instrument(v, wave='triangle', vol=192)` sets voice `v`'s wave and volume (0-255). The waves are `'sine'`, `'square'`, `'saw'`, `'triangle'`, or one of your [wavetables](#wavetable).

```python
import iigs
iigs.instrument(0, 'square', 120)
iigs.instrument(1, 'sine', 220)
iigs.note(0, 26163, 120)
iigs.note(1, 39200, 120)
```

The two notes sound together for two seconds while `>>>` comes back. A note plays on to its end even at `>>>`.

Next: [Wavetables](#wavetable)

---

## Wavetables {#wavetable}

`iigs.wavetable(name, samples)` makes a custom wave: `samples` is 256 ints, each 1-255 (128 is silence's middle). Then any voice can use `name` as its instrument.

```python
import iigs
w = [128 + (i % 64) * 2 for i in range(256)]
iigs.wavetable('buzz', w)
iigs.instrument(0, 'buzz', 160)
iigs.note(0, 22000, 60)
```

- A built-in wave's name (`sine`, `square`, `saw`, `triangle`) is a ValueError.
- Reusing a name replaces its samples, and voices using it change at once.
- You can have at most 8 custom waves.

Next: [Tracks](#tracks)

---

## Tracks {#tracks}

`iigs.play(track, v=0, loop=False)` plays a tune on voice `v` in the background: `track` is a list of `(pitch, frames)` pairs, pitch 0 a rest, at most 4,096 notes. `loop=True` repeats it.

- `iigs.playing(v=None)`: whether voice `v` (or any voice) is sounding a track or a note.
- `iigs.stop(v=None)`: silence voice `v`, or every voice.

```python
import iigs
tune = [(39200, 14), (0, 1), (39200, 14), (0, 1), (44000, 30), (39200, 30), (52325, 30), (49388, 60)]
iigs.instrument(0, 'square', 100)
def listen():
    iigs.play(tune)
    while iigs.playing(0):
        iigs.vbl()

listen()
```

Reaching `>>>` ends every track, so play from a program, or keep the line busy as `listen()` does. Tracks started one after another start together: each is timed from its own `play()` call.

Next: [Sound: the rules](#sound-rules)

---

## Sound: the rules {#sound-rules}

- An uncaught error, Ctrl-C, Pythia's KILL, `monitor()` and a reset silence every voice. A caught error, even a caught KeyboardInterrupt, doesn't.
- Some long operations hold the current note and let the tracks slip: building a big string or list with `*`, `sorted()` on a big list, compiling an import, and disk reads and writes.
- While `play()` copies a track (about a frame per 40 notes), the voices already playing pause.
- Once voices have played, `print('\a')` rings Threadsnake's own bell (440 Hz for 12 frames on voice 0), so music isn't cut off by it.
- Don't poke the sound chip ($C03C-$C03F) while voices play: their timing writes to the same registers.

`import sonata`, on the Examples disk in the [Disk Library](10-desktop#library), plays Mozart in two voices while a picture cycles and the mouse plays a third.

Next: [Memory](#peek-poke)

---

## peek and poke {#peek-poke}

Two builtins (no import needed) reach any address in the IIgs's 24-bit memory.

- `peek(address)`: the byte there, 0-255.
- `peek(address, n)`: a new bytearray of the `n` bytes from there.
- `poke(address, byte)`: write one byte.
- `poke(address, data)`: write a bytearray's or str's bytes, from there on.

```python
import iigs
iigs.shr(320)
line = bytearray(range(160))
for y in range(0, 200, 2):
    poke(0xE12000 + y * 160, line)

print(peek(0xE12000, 4))
iigs.wait(180)
iigs.text()
```

A block poke moves about 8 cycles a byte: a whole screen line from Python is far faster than 160 single pokes or plots.

Next: [Where you may poke](#memory-map)

---

## Where you may poke {#memory-map}

| Range | What |
|---|---|
| `$0400-$07FF` | the text screen |
| `$2000-$5FFF` | hi-res pages 1 and 2 |
| `$6000-$BFFF` | free for your data (bank 0) |
| `$C000-$CFFF` | the I/O page: hardware |
| `$E12000-$E19FFF` | super hi-res |

Don't poke zero page, `$0100-$03FF` and `$0800-$1FFF` (stacks, the input line, the VM's registers), or banks `$02` and up, below `$E0`: they hold Threadsnake's program, names, compiler and heap. A block poke there is refused with a ValueError naming the range; a single byte isn't checked, so be careful. Touch the I/O page only when you mean to drive hardware, and never `$C0C0-$C0CF` or `$C800-$CFFF` (the Pythia card).

Next: [Files](#files-paths)

---

## Paths {#files-paths}

`open()`, `import` and `os.listdir()` read ProDOS disks. A path starts at the **root** disk, with or without a leading `/`: `'notes.txt'` and `'/notes.txt'` are the same file, and `'data/scores.txt'` is in folder `data`.

The root is the 5.25" disk in slot 6 drive 1 if there is one, otherwise the first 3.5" drive with a disk, otherwise the first hard disk. It's chosen at the first disk access after a reset.

Every other disk is a **volume**, reached by its name: `'/DECK/deck/CARD.txt'` is a file on the disk named DECK. Volume names ignore case.

Names on the disk are Python's names, not ProDOS's: see [Disk names](#disk-names).

Next: [Writing files](#open-write)

---

## Writing files {#open-write}

`open(path, 'w')` makes or replaces a text file; `'a'` adds to its end. A new file is a ProDOS TXT file that ProDOS 8 and GS/OS read.

```python
f = open('notes.txt', 'w')
f.write('first line\n')
f.close()
with open('notes.txt', 'a') as f:
    f.write('second line\n')

print(open('notes.txt').read())
```

- Only one file can be open for writing at a time. A second is `OSError: only one file may be open for writing`.
- The file reaches the disk when you close or flush it, or when the program ends. Until then it doesn't exist, and a power cut leaves the old file whole.
- On a 5.25" disk, open plus close costs about 15 seconds: write everything in one go.

Next: [Reading files](#open-read)

---

## Reading files {#open-read}

`open(path)` (or mode `'r'`) reads a text file. Line ends come back as `'\n'`, whatever the disk holds.

```python
f = open('notes.txt')
print(f.read())
f.close()
with open('notes.txt') as f:
    for line in f:
        print('>', line.rstrip())

```

A file object has `read()`, `readline()`, `readlines()`, iteration by lines, `close()`, `closed`, `name`, `mode`, and works with `with`. The whole file is read when it's opened, and a file over 64 KB is a MemoryError.

Try it after [Writing files](#open-write) has made `notes.txt`.

Next: [File errors](#file-errors)

---

## File errors {#file-errors}

| Error | Why |
|---|---|
| `FileNotFoundError` | no such file, or no disk in the drive (reading) |
| `OSError: [Errno 19]` | no disk in any drive (writing, listing) |
| `OSError: [Errno 30]` | the disk is write-protected |
| `OSError: [Errno 28]` | the disk, or its folder, is full |
| `OSError: [Errno 21]` | that's a folder |
| `OSError: [Errno 13]` | the file is locked |
| `OSError: [Errno 5]` | the disk couldn't be read, or is damaged |
| `ValueError` | a mode other than `'r'`, `'w'`, `'a'` |

Swapping disks while a file is open for writing is an OSError, and nothing is written to the new disk.

Next: [Listing a disk](#os-listdir)

---

## Listing a disk {#os-listdir}

`os.listdir(path='/')` returns a folder's names, as `open()` and `import` take them. Give the path by position; `None` and `'.'` are the root.

```python
import os
print(os.listdir())
print(os.listdir('/'))
print(os.sep)
```

On a disk made by honeycrisp-disk, the names are the Python names. In a folder made by another ProDOS tool, they are the ProDOS names, in upper case. A file's path is an OSError.

`os` has only `sep` (`'/'`) and `listdir`.

Next: [Modules on disk](#import-disk)

---

## Modules on disk {#import-disk}

`import NAME` reads `NAME.py` from the disk, compiles it and runs it, by CPython's rules: a second import reuses `sys.modules`, `from m import *` follows `__all__`, and a folder with `__init__.py` is a package.

- `sys.path` starts as `['/']`. At the first disk access, it gains `'/NAME'` for each other volume, so modules on any disk import.
- A module's `__file__` is its path on the disk, such as `'/greet.py'`.
- Relative imports (`from . import x`) are a SyntaxError.
- A folder without `__init__.py` isn't a package.
- No `.pyc` is written: each import compiles again. A big library (like deck) takes a while.

```python
import sys
print(sys.path)
```

Next: [Saving programs](#save)

---

## Saving programs {#save}

`save(name, source=None)` writes `source` (a str), or else the program buffer that `run()` runs, as the module `name.py`. `name` is a module name, or a path such as `'/WORK/games/snake'`; `.py` is added.

```python
save('hello', "print('hello from the disk')\n")
import hello
```

Run a saved program with `import hello`. If it defines a `main()`, call `hello.main()`.

Saving uses `open(..., 'w')`, so everything on [Writing files](#open-write) applies. A program that can't fit is refused before anything is written. See [Threadsnake](40-threadsnake) for `run()` and the program buffer.

Next: [Disk names](#disk-names)

---

## Disk names {#disk-names}

ProDOS names are upper case, at most 15 letters, digits and dots. Python's aren't, so each folder made by honeycrisp-disk or written by Threadsnake holds a name map, a text file named **PYNAMES**:

```text
THREADSNAKE NAMES 1
my_lib.py MY.LIB.PY
_bisect.py BISECT.1.PY
```

- Where a folder has a map, it alone decides: names are Python's, and case counts.
- A folder without one (made in another ProDOS tool) is read by the default spelling, upper case with `_` as `.`, and case doesn't count. There, you can only make files whose name spells that way.
- `__init__.py` is `INIT.PY`.

So a disk is ordinary ProDOS that any ProDOS tool can copy.

Next: [Making a disk](#make-disk)

---

## Making a disk {#make-disk}

`honeycrisp-disk` turns a folder on your computer into a disk image, every subfolder included:

```sh
honeycrisp-disk myproject work.po
honeycrisp-disk myproject work.po --800k --name WORK
```

The first makes a 140K 5.25" disk, the second an 800K 3.5" one named WORK. `.py` and common text files (`.txt`, `.csv`, `.json`, `.md`, `.cfg`, `.ini`, `.dat`) become TXT files; the rest BIN. Names starting with `.`, and `__pycache__`, are left out.

- A disk's root holds at most 50 files and folders; any other folder, 830.
- A name with a space, a control character, or anything beyond ASCII can't go on a disk.

To put a disk in a drive, see [Using Honeycrisp](10-desktop).

Next: [Floppies](#floppies)

---

## Floppies {#floppies}

Threadsnake reads and writes three floppy drives, searched in this order: slot 6 drive 1 (5.25"), then the 3.5" drives 1 and 2. **Slot 6 drive 2 isn't read.**

| | 5.25" | 3.5" |
|---|---|---|
| Size | 140K | 800K |
| Speed | slow: a write and close about 15 s | faster |
| Swap noticed | at the next block written | at once |

- With no 5.25" disk, the first disk access waits about 3 seconds for the Disk II to give up, once per reset.
- The first read after power-on finds track 0 first: about 3 seconds.
- A disk put in after a failed `open()` is read without a reset.
- Ctrl-C stops a long read between blocks.

Next: [Hard disks](#hard-disks)

---

## Hard disks {#hard-disks}

With the Apple II SCSI Card and a hard disk ([The Machine](20-machine)), each ProDOS partition is a volume after the floppies, five at most. They join `sys.path` as `'/NAME'`, and with no floppy the first one is the root.

```python
import os, sys
print(os.listdir())
print(sys.path)
```

`sys.path` lists every volume by name; list one with `os.listdir('/NAME')`. Hard disks are written exactly as floppies are: `open(..., 'w')`, `'a'` and `save()`, with the same safety and the same errors. A locked image refuses every write with `OSError: [Errno 5]`.

Next: [Writing safely](#write-safety)

---

## Writing safely {#write-safety}

Threadsnake writes a change to new blocks first and swaps it in with one write, so a power cut between blocks leaves a disk ProDOS reads: each file as it was, or as it is now. The worst a cut does is leave some blocks marked used, which a disk check frees.

> Note: **Don't reset while the drive is writing.** A reset in the middle of a block can destroy that block, even a folder's, and lose every file in it. Real ProDOS has the same risk.

- Pythia's KILL finishes the block in flight and writes nothing after it.
- A file open for writing when you reset is abandoned: the old file stays.
- A damaged disk still reads as far as it can, but writing to it is refused with `OSError: [Errno 5]`.

Next: [Example programs](#examples)

---

## Example programs {#examples}

File › Disk Library… has an **Examples** disk ([Disk Library](10-desktop#library)). Put it in a drive and `import` one by name:

- **paint.py**: draw with the mouse; any key clears.
- **sprites.py**: eight compiled-sprite balls over a palette-cycled star field, 30 updates a second.
- **sonata.py**: Mozart's K.545 in two background voices over a cycling picture; hold the button to play a third voice.
- **show3200.py**: a 3200-colour rainbow; any key ends it.
- **deckdemo.py**: three [deck](60-deck) windows. Needs the deck disk in the other drive.
- **https.py**: a page over TLS. Needs [the modem](70-network#need) on and the deck disk in the other drive.

The library also has **Minesweeper**, a game built on [deck](60-deck), and **Bluesky** (see [Networking](70-network#demos)).

Back to [Contents](#contents)

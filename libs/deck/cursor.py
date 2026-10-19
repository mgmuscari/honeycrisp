"""deck.cursor: the mouse pointer, a compiled sprite with save-under.

A compiled sprite draws at a whole byte only, so the arrow is compiled
once per pixel phase (2 in 320, 4 in 640) and drawn at x floored to a
byte: its hotspot is exactly at (x, y) whatever x is. What it covers is
grabbed first and put back by hide(). deck.screen hides it before any
draw it would overlap, so that save-under never goes stale; the event
loop shows it again last in a frame that moved it.

There is one pointer: init() builds it (deck.start does), show(x, y)
puts it there, hide() takes it off, rect() is the box it covers (None
when hidden). Its state is module globals, not an object's: on the
machine an attribute costs ~8 times a global (measured).
"""
import iigs
from iigs import grab as _grab, blit as _blit, draw as _draw

from deck import screen

ARROW = (
    'X      ',
    'XX     ',
    'XoX    ',
    'XooX   ',
    'XoooX  ',
    'XooooX ',
    'XoooooX',
    'XooXXXX',
    'XoX    ',
    'XX     ',
)

# screen._cur: [shown, x0, y0, w, h, x, y] (the box, and the tip)
_st = screen._cur
_sprites = []
_saved = [None]
_mask = [1]      # the pixel phase's bits: 1 in 320, 3 in 640
_w = [0]
_h = [0]


def _pack(px, ppb):
    """Pixels (colour numbers, a row) packed as the screen packs them."""
    out = bytearray()
    bits = 8 // ppb
    for i in range(0, len(px), ppb):
        b = 0
        for k in range(ppb):
            b = b << bits | px[i + k]
        out.append(b)
    return out


def init(shape=ARROW, fg=None, outline=None):
    """Build the pointer for this mode: shape's rows ('X' outline, 'o'
    fill, ' ' clear), fg and outline colours (the FG and BG roles)."""
    hide()
    ppb = screen.PPB
    fg = screen.FG if fg is None else fg
    outline = screen.BG if outline is None else outline
    sw = len(shape[0])
    w = screen.snap_up(sw + ppb - 1)
    h = len(shape)
    del _sprites[:]
    for p in range(ppb):
        data = bytearray()
        mask = bytearray()
        for row in shape:
            px = [0] * w
            mk = [0] * w
            for c in range(sw):
                ch = row[c]
                if ch != ' ':
                    px[p + c] = outline if ch == 'X' else fg
                    mk[p + c] = 1
            data += _pack(px, ppb)
            mask += _pack(mk, ppb)
        _sprites.append(iigs.sprite(w, h, data, mask=mask))
    _mask[0] = ppb - 1
    _w[0] = w
    _h[0] = h
    _st[3] = w
    _st[4] = h
    screen._hide[0] = hide


def show(x, y):
    """Draw the pointer with its tip at (x, y) (moving it if shown)."""
    st = _st
    w = _w[0]
    h = _h[0]
    if st[0]:
        _blit(st[1], st[2], w, h, _saved[0])
    p = x & _mask[0]
    bx = x - p
    _saved[0] = _grab(bx, y, w, h)
    _draw(_sprites[p], bx, y)
    st[0] = True
    st[1] = bx
    st[2] = y
    st[5] = x
    st[6] = y


def hide():
    """Take the pointer off, putting back what it covered."""
    st = _st
    if st[0]:
        _blit(st[1], st[2], _w[0], _h[0], _saved[0])
        st[0] = False


def shown():
    """Whether the pointer is on the screen."""
    return _st[0]


def rect():
    """The box the pointer covers, or None when hidden."""
    st = _st
    return (st[1], st[2], st[3], st[4]) if st[0] else None


def ready():
    """Whether init() has built the pointer."""
    return len(_sprites) > 0


def off():
    """Hide the pointer and forget it (deck.start(pointer=False))."""
    hide()
    del _sprites[:]
    screen._hide[0] = None

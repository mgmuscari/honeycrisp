"""deck.cursor: the mouse pointer, a compiled sprite with save-under.

A compiled sprite draws at a whole byte only, so the arrow is compiled
once per pixel phase (2 in 320, 4 in 640) and drawn at x floored to a
byte: its hotspot is exactly at (x, y) whatever x is. What it covers is
grabbed first and put back by hide(). deck.screen hides it before any
draw it would overlap, so that save-under never goes stale; the event
loop shows it again last in each frame.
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


class Cursor:
    """The pointer: show(x, y) puts it there (its tip at x, y), hide()
    takes it off. rect is the box it covers, None when hidden."""

    def __init__(self, shape=ARROW, fg=None, outline=None):
        ppb = screen.PPB
        fg = screen.FG if fg is None else fg
        outline = screen.BG if outline is None else outline
        sw = len(shape[0])
        self.w = screen.snap_up(sw + ppb - 1)
        self.h = len(shape)
        self.ppb = ppb
        self.sprites = []
        for p in range(ppb):
            data = bytearray()
            mask = bytearray()
            for row in shape:
                px = [0] * self.w
                mk = [0] * self.w
                for c in range(sw):
                    ch = row[c]
                    if ch != ' ':
                        px[p + c] = outline if ch == 'X' else fg
                        mk[p + c] = 1
                data += _pack(px, ppb)
                mask += _pack(mk, ppb)
            self.sprites.append(iigs.sprite(self.w, self.h, data, mask=mask))
        self.rect = None
        self.saved = None
        self.at = None

    def show(self, x, y):
        """Draw the pointer with its tip at (x, y) (moving it if shown)."""
        if self.rect is not None:
            self.hide()
        p = x % self.ppb
        bx = x - p
        self.saved = _grab(bx, y, self.w, self.h)
        _draw(self.sprites[p], bx, y)
        self.rect = (bx, y, self.w, self.h)
        self.at = (x, y)

    def hide(self):
        """Take the pointer off, putting back what it covered."""
        r = self.rect
        if r is not None:
            _blit(r[0], r[1], r[2], r[3], self.saved)
            self.rect = None

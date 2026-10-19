"""deck.screen: the screen deck draws on.

start(mode, theme) turns super hi-res on (320 or 640) with a theme's
colours. Code names colour roles, DESK BG FG ACCENT DIM WARN OK (this
module's, set by start), never colour numbers.

Rectangles are (x, y, w, h) tuples. Layers (windows, menus) stack
bottom to top; the one rule of drawing:

  A draw reaches the screen only where no layer above its own covers
  it. Covered while running, it is skipped and its layer marked stale;
  while repainting (begin_repaint .. end_repaint) it is clipped, and
  the layers above keep their bytes.

So whatever a layer above holds (a save-under, a window) is never
drawn over. Layers' x and w are whole bytes (2 pixels in 320, 4 in
640), as blit and copy need.
"""
import iigs
from iigs import fill as _fill, text_at as _text_at, blit as _blit, grab as _grab, rect as _rect

from deck import theme as _theme

MODE = 320
W = 320
H = 200
PPB = 2
THEME = 'neon'
DESK = 0
BG = 1
FG = 2
ACCENT = 3
DIM = 4
WARN = 5
OK = 6
MAX_DIRTY = 8

_layers = []
_dirty = []
_repainting = [False]
_direct = [False]
# Layers nothing above covers anywhere: begin()'s answer for any box in
# them, kept until the stack or a layer's place changes (moved()).
_free = {}
_nclip = [False]   # wm.expose holds the native clip: draw straight
# The pointer (deck.cursor's): [shown, x0, y0, w, h, x, y], and its hide.
_cur = [False, 0, 0, 0, 0, 0, 0]
_hide = [None]


def start(mode=320, theme='neon'):
    """Super hi-res on in mode (320 or 640), cleared to the desk colour,
    palette 0 holding theme's colours; sets the role names."""
    global MODE, W, PPB, THEME, DESK, BG, FG, ACCENT, DIM, WARN, OK
    if mode not in (320, 640):
        raise ValueError('mode must be 320 or 640')
    cols = _theme.colors(theme, mode)
    iigs.shr(mode)
    for i in range(16):
        iigs.palette(0, i, cols[i])
    MODE, W, PPB, THEME = mode, mode, 2 if mode == 320 else 4, theme
    ix = _theme.INDEX[mode]
    DESK, BG, FG, ACCENT = ix['desk'], ix['bg'], ix['fg'], ix['accent']
    DIM, WARN, OK = ix['dim'], ix['warn'], ix['ok']
    del _layers[:]
    del _dirty[:]
    _free.clear()
    _repainting[0] = False


def role(name):
    """The colour number of role name ('fg', 'accent' ...) in this mode."""
    return _theme.INDEX[MODE][name]


def snap(x):
    """x down to a whole byte (blit's and copy's x)."""
    return x - x % PPB


def snap_up(x):
    """x up to a whole byte."""
    return x + (-x) % PPB


# ---- rectangles ------------------------------------------------------------

def inter(a, b):
    """The overlap of rectangles a and b, or None."""
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    # (no min()/max(): a builtin call costs more than these lines, measured)
    x0 = ax if ax > bx else bx
    x1 = ax + aw
    t = bx + bw
    if t < x1:
        x1 = t
    if x1 <= x0:
        return None
    y0 = ay if ay > by else by
    y1 = ay + ah
    t = by + bh
    if t < y1:
        y1 = t
    if y1 <= y0:
        return None
    return (x0, y0, x1 - x0, y1 - y0)


def union(a, b):
    """The smallest rectangle holding a and b."""
    x0 = min(a[0], b[0])
    y0 = min(a[1], b[1])
    return (x0, y0, max(a[0] + a[2], b[0] + b[2]) - x0, max(a[1] + a[3], b[1] + b[3]) - y0)


def subtract(a, b):
    """a less b, as a list of up to 4 rectangles (above, below, left, right)."""
    i = inter(a, b)
    if i is None:
        return [a]
    ax, ay, aw, ah = a
    ix, iy, iw, ih = i
    out = []
    if iy > ay:
        out.append((ax, ay, aw, iy - ay))
    if iy + ih < ay + ah:
        out.append((ax, iy + ih, aw, ay + ah - iy - ih))
    if ix > ax:
        out.append((ax, iy, ix - ax, ih))
    if ix + iw < ax + aw:
        out.append((ix + iw, iy, ax + aw - ix - iw, ih))
    return out


def contains(r, x, y):
    """Whether point (x, y) is in rectangle r."""
    return r[0] <= x < r[0] + r[2] and r[1] <= y < r[1] + r[3]


def dirty(r):
    """Mark rectangle r as needing a repaint (merged with what touches it)."""
    while True:
        for i in range(len(_dirty)):
            d = _dirty[i]
            if inter((d[0] - 1, d[1] - 1, d[2] + 2, d[3] + 2), r) is not None:
                r = union(d, r)
                del _dirty[i]
                break
        else:
            break
    _dirty.append(r)
    if len(_dirty) > MAX_DIRTY:
        u = _dirty[0]
        for d in _dirty:
            u = union(u, d)
        _dirty[:] = [u]


def take_dirty():
    """The dirty rectangles, and forget them."""
    out = _dirty[:]
    del _dirty[:]
    return out


# ---- layers ------------------------------------------------------------------

class Layer:
    """Something that stacks over the desktop and covers what's below:
    a window, a menu. Its x and w snap out to whole bytes."""

    def __init__(self, rect):
        self.rect = (0, 0, 0, 0)
        self.stale = False
        self.place(rect)

    def place(self, rect):
        """Set the layer's rectangle (x and w snapped out to bytes)."""
        x, y, w, h = rect
        x0 = snap(x)
        self.rect = (x0, y, snap_up(x + w) - x0, h)
        _free.clear()


def moved():
    """A layer's place changed (set its rect directly): forget which
    layers are uncovered."""
    _free.clear()


def push(layer):
    """Put layer on top."""
    _free.clear()
    if layer in _layers:
        _layers.remove(layer)
    _layers.append(layer)


def pull(layer):
    """Take layer out of the stack."""
    _free.clear()
    if layer in _layers:
        _layers.remove(layer)


def raise_(layer):
    """Bring layer to the top."""
    push(layer)


def layers():
    """The layers, bottom to top (a new list)."""
    return _layers[:]


def covers(layer):
    """The rectangles of the layers above layer (None: the desktop, under
    every layer)."""
    i = 0 if layer is None else _layers.index(layer) + 1
    return [l.rect for l in _layers[i:]]


def free(layer, r):
    """Whether layer may write rectangle r's bytes directly (by copy):
    nothing above it meets r. The pointer, if over r, is taken off."""
    _cursor_off(r)
    return not _over(layer, r)


def begin(layer, r):
    """Start drawing layer's rectangle r (a widget's redraw): its covers
    and the pointer are checked once here, not at each draw. True if
    nothing above meets r: then until end() each draw goes straight to
    its native (each draw must stay within r)."""
    if _nclip[0]:
        return True    # (inside wm.expose: the native clip holds)
    cu = _cur
    if cu[0] and cu[1] < r[0] + r[2] and r[0] < cu[1] + cu[3] and cu[2] < r[1] + r[3] and r[1] < cu[2] + cu[4]:
        _hide[0]()
    if _layers and _layers[-1] is layer:
        _direct[0] = True
        return True
    f = _free.get(layer)
    if f is None:
        # (once until the stack changes: is any of layer covered at all?)
        f = layer is not None and not _over(layer, layer.rect)
        _free[layer] = f
    if f:
        _direct[0] = True
        return True
    d = not _over(layer, r)
    _direct[0] = d
    return d


def end():
    """End begin()'s drawing."""
    if not _nclip[0]:
        _direct[0] = False


def begin_repaint():
    """From here to end_repaint, covered draws are clipped, not skipped."""
    _repainting[0] = True


def end_repaint():
    _repainting[0] = False


def repainting():
    return _repainting[0]


def _over(layer, r):
    """The rectangles above layer that overlap r (empty: draw freely).
    (Inline tests, no inter() calls: a window under another pays this on
    every draw; measured, a clock's progress bar spent most of its 2.5
    frames here.)"""
    lay = _layers
    n = len(lay)
    i = 0
    if layer is not None:
        while i < n and lay[i] is not layer:
            i += 1
        i += 1
    rx, ry, rw, rh = r
    rx1 = rx + rw
    ry1 = ry + rh
    out = []
    while i < n:
        lx, ly, lw, lh = lay[i].rect
        lx1 = lx + lw
        ly1 = ly + lh
        if lx < rx1 and rx < lx1 and ly < ry1 and ry < ly1:
            out.append((lx if lx > rx else rx, ly if ly > ry else ry,
                        (lx1 if lx1 < rx1 else rx1) - (lx if lx > rx else rx),
                        (ly1 if ly1 < ry1 else ry1) - (ly if ly > ry else ry)))
        i += 1
    return out


def _cursor_off(r):
    cu = _cur
    if cu[0] and cu[1] < r[0] + r[2] and r[0] < cu[1] + cu[3] and cu[2] < r[1] + r[3] and r[1] < cu[2] + cu[4]:
        _hide[0]()


def _clipped(layer, r, draw):
    """draw() (which paints within r) where layer's covers allow it."""
    _cursor_off(r)
    over = _over(layer, r)
    if not over:
        draw()
        return
    if not _repainting[0]:
        if layer is not None:
            layer.stale = True
        return
    for o in over:
        if o == r:
            return
    # Clip by restoring: the covered parts' bytes (whole bytes, inside
    # their covers, whose edges are whole bytes), put back after the draw.
    saved = []
    for o in over:
        x0 = snap(o[0])
        w = snap_up(o[0] + o[2]) - x0
        saved.append((x0, o[1], w, o[3], _grab(x0, o[1], w, o[3])))
    draw()
    for i in range(len(saved) - 1, -1, -1):
        s = saved[i]
        _blit(s[0], s[1], s[2], s[3], s[4])


# ---- drawing -------------------------------------------------------------------

def fill(x, y, w, h, c, layer=None):
    """Fill the w x h box at (x, y) with colour c, as layer's (None: the
    desktop's) under the drawing rule."""
    if w <= 0 or h <= 0:
        return
    if _direct[0]:
        _fill(x, y, x + w - 1, y + h - 1, c)
        return
    cu = _cur
    if cu[0] and cu[1] < x + w and x < cu[1] + cu[3] and cu[2] < y + h and y < cu[2] + cu[4]:
        _hide[0]()
    if not _layers or _layers[-1] is layer:
        _fill(x, y, x + w - 1, y + h - 1, c)
        return
    r = (x, y, w, h)
    over = _over(layer, r)
    if not over:
        _fill(x, y, x + w - 1, y + h - 1, c)
        return
    if not _repainting[0]:
        if layer is not None:
            layer.stale = True
        return
    parts = [r]
    for o in over:
        nxt = []
        for p in parts:
            nxt.extend(subtract(p, o))
        parts = nxt
    for p in parts:
        _fill(p[0], p[1], p[0] + p[2] - 1, p[1] + p[3] - 1, c)


def frame(x, y, w, h, c, layer=None):
    """The 1-pixel outline of the w x h box at (x, y), in colour c."""
    if w <= 0 or h <= 0:
        return
    if _direct[0] or not _cur[0] and (not _layers or _layers[-1] is layer):
        # one native, not four fills (measured: 1.7 frames to ~0.3)
        _rect(x, y, x + w - 1, y + h - 1, c)
        return
    fill(x, y, w, 1, c, layer)
    fill(x, y + h - 1, w, 1, c, layer)
    fill(x, y + 1, 1, h - 2, c, layer)
    fill(x + w - 1, y + 1, 1, h - 2, c, layer)


def text_size(s, font=None):
    """(w, h) of s drawn in font (None: the built-in 8x8)."""
    h = 8 if font is None else len(font) // 95
    lines = s.split('\n')
    return (8 * max([len(l) for l in lines]), h * len(lines))


def text(x, y, s, fg, bg=None, font=None, layer=None):
    """Draw s at (x, y) in fg on bg (None: see-through), in font (None:
    the built-in), as layer's under the drawing rule; x after s."""
    if _direct[0]:
        return _text_at(x, y, s, fg, bg, font)
    if '\n' in s:
        w, h = text_size(s, font)
    else:
        w = len(s) << 3
        h = 8 if font is None else len(font) // 95
    cu = _cur
    if cu[0] and cu[1] < x + w and x < cu[1] + cu[3] and cu[2] < y + h and y < cu[2] + cu[4]:
        _hide[0]()
    if not _layers or _layers[-1] is layer:
        return _text_at(x, y, s, fg, bg, font)
    r = (x, y, w, h)
    over = _over(layer, r)
    if not over:
        return _text_at(x, y, s, fg, bg, font)
    _clipped(layer, r, lambda: _text_at(x, y, s, fg, bg, font))
    return x + w


def blit(x, y, w, h, data, key=None, layer=None):
    """blit data's w x h pixels at (x, y) (x and w whole bytes), as
    layer's under the drawing rule."""
    if _direct[0]:
        _blit(x, y, w, h, data, key)
        return
    _clipped(layer, (x, y, w, h), lambda: _blit(x, y, w, h, data, key))

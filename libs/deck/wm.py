"""deck.wm: windows.

Window(title, x, y, w, h) opens a window on top, focused. Windows stack
(deck.screen's layers): the top one has the focus and an accent title
bar. Drag one by its title bar, close it with the box at the bar's
left. A window holds children (deck.widgets'), placed in its content
area, whose origin is content_origin().

Nothing is saved under a window: what a raise, close or move uncovers is
repainted (expose), the desk and then each window there, bottom to top,
under deck.screen's drawing rule. A drag moves the window's bytes with
iigs.copy and repaints only the strips it uncovers.
"""
import iigs
from iigs import copy as _copy, fill as _fill, grab as _grab, blit as _blit, rect as _rect, vbl as _vbl, text_at as _text_at

# The ROM's clip and xor rect (main 89317cf): with them the outline is an
# xor rect drawn twice, and an exposure is clipped natively.
_NATIVE = hasattr(iigs, 'clip')
SYNC = True        # a drag's outline moves just after vbl() (no tearing)
_clip = iigs.clip if _NATIVE else None

from deck import screen

TITLE_H = 10   # the title bar's rows, under the top border
INSET_X = 4    # the content's x from the window's (whole bytes in 640 too)
INSET_Y = 12   # the content's y from the window's

_drag = [None]  # (window, dx, dy): the pointer's offset in the window


class Window(screen.Layer):
    """A window: title, then its outer box (x, y, w, h) in pixels; x and
    w snap out to whole bytes. on_close (if given) is called when it is
    closed. It opens at once unless show=False."""

    def __init__(self, title, x, y, w, h, on_close=None, closable=True, show=True):
        screen.Layer.__init__(self, (x, y, w, h))
        self.title = title
        self.children = []
        self.focus = None
        self.on_close = on_close
        self.closable = closable
        self.shown = False
        if show:
            self.open()

    # ---- geometry ----------------------------------------------------------

    def content_origin(self):
        """The screen point children's (0, 0) is at."""
        return (self.rect[0] + INSET_X, self.rect[1] + INSET_Y)

    def content_rect(self):
        """The content area (x, y, w, h) on the screen."""
        x, y, w, h = self.rect
        return (x + 1, y + TITLE_H + 1, w - 2, h - TITLE_H - 2)

    def part_at(self, x, y):
        """What of the window is at screen (x, y): 'close', 'title',
        'content', or None (outside it)."""
        rx, ry, rw, rh = self.rect
        if not (rx <= x < rx + rw and ry <= y < ry + rh):
            return None
        if y < ry + TITLE_H + 1:
            if self.closable and x < rx + 12:
                return 'close'
            return 'title'
        return 'content'

    def child_at(self, x, y):
        """The child under screen (x, y), topmost first, or None."""
        ox, oy = self.content_origin()
        x -= ox
        y -= oy
        for i in range(len(self.children) - 1, -1, -1):
            c = self.children[i]
            if c.x <= x < c.x + c.w and c.y <= y < c.y + c.h:
                return c
        return None

    # ---- children ----------------------------------------------------------

    def add(self, child):
        """Put child in the window (and draw it); returns child."""
        child.win = self
        if not hasattr(child, 'stale'):
            child.stale = False
        self.children.append(child)
        if self.shown:
            self.redraw(child)
        return child

    def remove(self, child):
        """Take child out, painting the content behind it."""
        if child in self.children:
            self.children.remove(child)
            if self.focus is child:
                self.focus = None
            if self.shown:
                ox, oy = self.content_origin()
                self.fill(child.x, child.y, child.w, child.h, screen.BG)

    def set_focus(self, child):
        """Give child (one of this window's, or None) the keys; tells the
        old and new focus with on_focus(False/True) if they have it."""
        old = self.focus
        if old is child:
            return
        self.focus = child
        if old is not None and hasattr(old, 'on_focus'):
            old.on_focus(False)
        if child is not None and hasattr(child, 'on_focus'):
            child.on_focus(True)

    def next_focus(self):
        """Move the focus to the next focusable child (Tab), round."""
        f = [c for c in self.children if getattr(c, 'focusable', False)]
        if not f:
            return
        i = f.index(self.focus) + 1 if self.focus in f else 0
        self.set_focus(f[i % len(f)])

    def redraw(self, child):
        """Draw child now, under the drawing rule (covered: it waits,
        stale, until the window is exposed)."""
        if not self.shown:
            return
        r = self.rect
        if screen.begin(self, (r[0] + INSET_X + child.x, r[1] + INSET_Y + child.y, child.w, child.h)):
            child.paint()
            screen.end()
            return
        was = self.stale
        self.stale = False
        child.paint()
        child.stale = self.stale
        self.stale = was or self.stale

    # Drawing for children, in content coordinates, as this window's.

    def fill(self, x, y, w, h, c):
        ox, oy = self.content_origin()
        screen.fill(ox + x, oy + y, w, h, c, self)

    def frame(self, x, y, w, h, c):
        ox, oy = self.content_origin()
        screen.frame(ox + x, oy + y, w, h, c, self)

    def text(self, x, y, s, fg, bg=None, font=None):
        ox, oy = self.content_origin()
        return screen.text(ox + x, oy + y, s, fg, bg, font, self) - ox

    def blit(self, x, y, w, h, data, key=None):
        ox, oy = self.content_origin()
        screen.blit(ox + x, oy + y, w, h, data, key, self)

    # ---- painting ----------------------------------------------------------

    def paint_frame(self, within=None, content=True):
        """The border, title bar and (content) the empty content area,
        where they meet within, if given."""
        x, y, w, h = self.rect
        lay = screen._layers
        if screen._nclip[0] or within is None and lay and lay[-1] is self:
            # Nothing covers it (it is on top, or wm.expose holds the
            # native clip): its natives straight, no per-part checks
            # (each Python line costs ~1% of a frame; measured, this path
            # is several frames cheaper for a 180 x 120 window).
            screen._cursor_off(self.rect)
            edge = screen.ACCENT if lay[-1] is self else screen.DIM
            r1 = x + w - 1
            _rect(x, y, r1, y + h - 1, edge)
            _fill(x + 1, y + 1, r1 - 1, y + TITLE_H - 1, edge)
            _fill(x + 1, y + TITLE_H, r1 - 1, y + TITLE_H, edge)
            if content:
                _fill(x + 1, y + TITLE_H + 1, r1 - 1, y + h - 2, screen.BG)
            bg = screen.BG
            if self.closable:
                _rect(x + 3, y + 2, x + 9, y + 8, bg)
            room = (w - 16) >> 3
            if room > 0:
                _text_at(x + 14, y + 1, self.title[:room], bg, None, None)
            return
        top = screen.layers()
        focused = top and top[-1] is self
        edge = screen.ACCENT if focused else screen.DIM
        bar = screen.ACCENT if focused else screen.DIM
        parts = (
            ((x, y, w, 1), edge), ((x, y + h - 1, w, 1), edge),
            ((x, y + 1, 1, h - 2), edge), ((x + w - 1, y + 1, 1, h - 2), edge),
            ((x + 1, y + 1, w - 2, TITLE_H - 1), bar), ((x + 1, y + TITLE_H, w - 2, 1), edge),
        )
        if content:
            parts = parts + ((self.content_rect(), screen.BG),)
        # The layers above, once: a part none of them meets is filled
        # directly (the measured cost of the drawing rule's checks is most
        # of an exposure's).
        lay = screen._layers
        above = lay[lay.index(self) + 1:] if self in lay else []
        if screen._nclip[0]:
            # (the native clip limits every fill to the exposed box)
            within = None
        for r, c in parts:
            px, py, pw, ph = r
            if within is not None:
                wx, wy, ww, wh = within
                if px >= wx + ww or wx >= px + pw or py >= wy + wh or wy >= py + ph:
                    continue
                if px < wx:
                    pw -= wx - px
                    px = wx
                if py < wy:
                    ph -= wy - py
                    py = wy
                if px + pw > wx + ww:
                    pw = wx + ww - px
                if py + ph > wy + wh:
                    ph = wy + wh - py
            screen._cursor_off((px, py, pw, ph))
            free = True
            if free:
                for l in above:
                    lx, ly, lw, lh = l.rect
                    if lx < px + pw and px < lx + lw and ly < py + ph and py < ly + lh:
                        free = False
                        break
            if free:
                _fill(px, py, px + pw - 1, py + ph - 1, c)
            else:
                screen.fill(px, py, pw, ph, c, self)
        bar_r = (x + 1, y + 1, w - 2, 8)
        if within is None or screen.inter(bar_r, within) is not None:
            if self.closable:
                screen.frame(x + 3, y + 2, 7, 7, screen.BG, self)
            room = (w - 16) // 8
            if room > 0:
                screen.text(x + 14, y + 1, self.title[:room], screen.BG, None, None, self)

    def paint(self, within=None):
        """The whole window, or (within given) what of it meets within,
        and every stale child."""
        self.paint_frame(within)
        ox, oy = self.content_origin()
        for c in self.children:
            if within is None or c.stale or screen.inter((ox + c.x, oy + c.y, c.w, c.h), within) is not None:
                self.stale = False
                c.paint()
                c.stale = self.stale
        self.stale = False
        for c in self.children:
            if c.stale:
                self.stale = True

    # ---- the stack ---------------------------------------------------------

    def open(self):
        """Show the window on top, focused."""
        was = focused()
        screen.push(self)
        self.shown = True
        if was is not None and was is not self:
            _refocus(was)
        self.paint()

    def close(self):
        """Take the window off the screen; what it covered is repainted.
        Calls on_close."""
        if not self.shown:
            return
        r = self.rect
        screen.pull(self)
        self.shown = False
        expose(r)
        top = focused()
        if top is not None:
            _refocus(top)
        if self.on_close is not None:
            self.on_close()


def windows():
    """The open windows, bottom to top."""
    return [l for l in screen.layers() if isinstance(l, Window)]


def focused():
    """The top window, or None."""
    w = windows()
    return w[-1] if w else None


def window_at(x, y):
    """The topmost window at screen (x, y), or None."""
    w = windows()
    for i in range(len(w) - 1, -1, -1):
        if screen.contains(w[i].rect, x, y):
            return w[i]
    return None


def raise_(win):
    """Bring win to the top (focused), painted whole."""
    top = focused()
    if top is win:
        return
    screen.raise_(win)
    if top is not None:
        _refocus(top)
    win.paint()


def _refocus(win):
    """Repaint win's border and title bar (its focus changed), clipped
    by the windows above it."""
    screen.begin_repaint()
    win.paint_frame(None, False)
    screen.end_repaint()


def desktop():
    """Paint the whole desk (under every window)."""
    screen.begin_repaint()
    screen.fill(0, 0, screen.W, screen.H, screen.DESK)
    screen.end_repaint()


def expose(r):
    """Repaint rectangle r: the desk, then each layer meeting r, bottom to
    top. With iigs.clip: the clip set to r and each draw straight to its
    native (painter's order: the layers above paint over the ones below,
    all inside r); else each clipped in Python by those above it."""
    if _NATIVE:
        x, y, w, h = r
        old = _clip(x, y, x + w - 1, y + h - 1)
        screen._cursor_off(r)
        screen._direct[0] = True
        screen._nclip[0] = True
        _fill(x, y, x + w - 1, y + h - 1, screen.DESK)
        for l in screen._layers:
            lr = l.rect
            if lr[0] < x + w and x < lr[0] + lr[2] and lr[1] < y + h and y < lr[1] + lr[3]:
                l.paint(r)
        screen._nclip[0] = False
        screen._direct[0] = False
        _clip(*old)
        return
    screen.begin_repaint()
    screen.fill(r[0], r[1], r[2], r[3], screen.DESK)
    for l in screen.layers():
        if screen.inter(l.rect, r) is not None or l.stale:
            l.paint(r)
    screen.end_repaint()


# ---- dragging ------------------------------------------------------------------
#
# The outline drag (Maddy, 2026-10-19; as GS/OS does): while dragging, an
# outline of the window follows the pointer, and the window moves once,
# on release. The outline is drawn with save-under of its four edges
# (a native XOR outline would be cheaper: mailbox #13 (deck-impl)).

# _drag[0]: None, or [win, offx, offy, maxx, maxy, xmask, x, y, w, h]
# (x, y: the outline's place); _ol: the outline's saved edges, or None.
_drag = [None]
_ol = [None]


def drag_start(win, x, y):
    """Start dragging win by the point (x, y): raise it and draw its
    outline."""
    raise_(win)
    wx, wy, w, h = win.rect
    _drag[0] = [win, x - wx, y - wy, screen.W - w, screen.H - h,
                ~(screen.PPB - 1), wx, wy, w, h]
    draw_outline()


def dragging():
    """The window being dragged, or None."""
    d = _drag[0]
    return None if d is None else d[0]


def outline():
    """The drag's outline (x, y, w, h), or None."""
    d = _drag[0]
    return None if d is None else (d[6], d[7], d[8], d[9])


def drag_to(x, y):
    """Move the outline so the point the window was taken by is at
    (x, y) (x snapped to a byte, the outline kept on the screen)."""
    d = _drag[0]
    if d is None:
        return
    nx = x - d[1]
    if nx > d[3]:
        nx = d[3]
    elif nx < 0:
        nx = 0
    nx = nx & d[5]
    ny = y - d[2]
    if ny > d[4]:
        ny = d[4]
    elif ny < 0:
        ny = 0
    if nx != d[6] or ny != d[7]:
        if _NATIVE and _ol[0] is not None:
            # the new outline drawn, then the old erased, back to back
            # after the vertical blank: xor is order-free, so the result
            # is the same, and no moment shows no outline (the verifier's
            # flicker: a frame with it erased and not yet redrawn; one
            # xor rect outlasts the blank, so erasing first always showed
            # one). The pointer is off first, the loop's (it shows it
            # again after).
            ox = d[6]
            oy = d[7]
            w1 = d[8] - 1
            h1 = d[9] - 1
            c = screen.FG
            if screen._cur[0]:
                screen._hide[0]()
            if SYNC:
                _vbl()
            _rect(nx, ny, nx + w1, ny + h1, c, True)
            _rect(ox, oy, ox + w1, oy + h1, c, True)
            d[6] = nx
            d[7] = ny
            _ol[0] = (nx, ny, d[8], d[9])
            return
        erase_outline()
        d[6] = nx
        d[7] = ny
        draw_outline()


def drag_end():
    """End the drag: the outline off, the window moved to it."""
    d = _drag[0]
    if d is None:
        return
    erase_outline()
    _drag[0] = None
    move(d[0], d[6], d[7])


def draw_outline():
    """Draw the drag's outline: an xor rect (drawn again, it is gone),
    or, without the ROM's xor, four fills with their bytes saved."""
    d = _drag[0]
    if d is None or _ol[0] is not None:
        return
    x = d[6]
    y = d[7]
    w = d[8]
    h = d[9]
    if _NATIVE:
        screen._cursor_off((x, y, w, h))
        _rect(x, y, x + w - 1, y + h - 1, screen.FG, True)
        _ol[0] = (x, y, w, h)
        return
    b = screen.PPB
    screen._cursor_off((x, y, w, h))
    _ol[0] = (x, y, w, h, _grab(x, y, w, 1), _grab(x, y + h - 1, w, 1),
              _grab(x, y + 1, b, h - 2), _grab(x + w - b, y + 1, b, h - 2))
    c = screen.FG
    _fill(x, y, x + w - 1, y, c)
    _fill(x, y + h - 1, x + w - 1, y + h - 1, c)
    _fill(x, y + 1, x, y + h - 2, c)
    _fill(x + w - 1, y + 1, x + w - 1, y + h - 2, c)


def erase_outline():
    """Put back what the outline covered."""
    o = _ol[0]
    if o is None:
        return
    x, y, w, h = o[0], o[1], o[2], o[3]
    screen._cursor_off((x, y, w, h))
    if _NATIVE:
        _rect(x, y, x + w - 1, y + h - 1, screen.FG, True)
        _ol[0] = None
        return
    b = screen.PPB
    _blit(x, y, w, 1, o[4])
    _blit(x, y + h - 1, w, 1, o[5])
    _blit(x, y + 1, b, h - 2, o[6])
    _blit(x + w - b, y + 1, b, h - 2, o[7])
    _ol[0] = None


def move(win, nx, ny):
    """Move the top window win to (nx, ny) (x a whole byte): its bytes by
    copy, then the strips it uncovered repainted (a fill over the bare
    desk, else expose)."""
    ox, oy, w, h = win.rect
    dx = nx - ox
    dy = ny - oy
    if dx == 0 and dy == 0:
        return
    screen._cursor_off((ox, oy, w, h))
    screen._cursor_off((nx, ny, w, h))
    _copy(ox, oy, ox + w - 1, oy + h - 1, dx, dy)
    win.rect = (nx, ny, w, h)
    screen.moved()
    below = [l.rect for l in screen._layers if l is not win]
    desk = screen.DESK
    # the rows left (the old width), then the columns left (on the rows
    # the window still spans)
    if dy:
        if dy > 0:
            sy = oy
            sh = dy if dy < h else h
        else:
            sh = -dy if -dy < h else h
            sy = oy + h - sh
        _strip(below, ox, sy, w, sh, desk)
    if dx:
        if dy > 0:
            sy = ny
            sh = oy + h - ny
        else:
            sy = oy
            sh = ny + h - oy
        if sh > 0:
            if dx > 0:
                sx = ox
                sw = dx if dx < w else w
            else:
                sw = -dx if -dx < w else w
                sx = ox + w - sw
            _strip(below, sx, sy, sw, sh, desk)


def _strip(below, rx, ry, rw, rh, desk):
    """Repaint a strip the top window uncovered: a fill if no other layer
    meets it, else expose."""
    for r in below:
        if r[0] < rx + rw and rx < r[0] + r[2] and r[1] < ry + rh and ry < r[1] + r[3]:
            expose((rx, ry, rw, rh))
            return
    _fill(rx, ry, rx + rw - 1, ry + rh - 1, desk)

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
from iigs import copy as _copy, fill as _fill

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
            free = screen.cursor is None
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
    top, each clipped by those above it."""
    screen.begin_repaint()
    screen.fill(r[0], r[1], r[2], r[3], screen.DESK)
    for l in screen.layers():
        if screen.inter(l.rect, r) is not None or l.stale:
            l.paint(r)
    screen.end_repaint()


# ---- dragging ------------------------------------------------------------------

def drag_start(win, x, y):
    """Start dragging win by the point (x, y) (raising it)."""
    raise_(win)
    _drag[0] = (win, x - win.rect[0], y - win.rect[1])


def dragging():
    """The window being dragged, or None."""
    d = _drag[0]
    return None if d is None else d[0]


def drag_to(x, y):
    """Move the dragged window so the point it was taken by is at (x, y)
    (x snapped to a byte, the window kept on the screen)."""
    d = _drag[0]
    if d is None:
        return
    win = d[0]
    r = win.rect
    nx = x - d[1]
    ny = y - d[2]
    t = screen.W - r[2]
    if nx > t:
        nx = t
    if nx < 0:
        nx = 0
    t = screen.H - r[3]
    if ny > t:
        ny = t
    if ny < 0:
        ny = 0
    move(win, nx - nx % screen.PPB, ny)


def drag_end():
    _drag[0] = None


def move(win, nx, ny):
    """Move the top window win to (nx, ny) (x a whole byte): its bytes by
    copy, then the strips it uncovered repainted (over the bare desk, a
    fill each; else expose)."""
    ox, oy, w, h = win.rect
    dx = nx - ox
    dy = ny - oy
    if dx == 0 and dy == 0:
        return
    c = screen.cursor
    if c is not None and c.rect is not None:
        c.hide()
    _copy(ox, oy, ox + w - 1, oy + h - 1, dx, dy)
    win.rect = (nx, ny, w, h)
    # The uncovered strips: the rows the window left (its old width), and
    # the columns it left on the rows it still spans.
    strips = []
    if dy > 0:
        strips.append((ox, oy, w, dy if dy < h else h))
    elif dy < 0:
        k = -dy if -dy < h else h
        strips.append((ox, oy + h - k, w, k))
    y0 = oy if oy > ny else ny
    y1 = oy + h if oy < ny else ny + h
    if y1 > y0:
        if dx > 0:
            strips.append((ox, y0, dx if dx < w else w, y1 - y0))
        elif dx < 0:
            k = -dx if -dx < w else w
            strips.append((ox + w - k, y0, k, y1 - y0))
    below = screen._layers
    n = len(below) - 1
    for r in strips:
        rx, ry, rw, rh = r
        bare = True
        for i in range(n):
            lx, ly, lw, lh = below[i].rect
            if lx < rx + rw and rx < lx + lw and ly < ry + rh and ry < ly + lh:
                bare = False
                break
        if bare:
            _fill(rx, ry, rx + rw - 1, ry + rh - 1, screen.DESK)
        else:
            expose(r)

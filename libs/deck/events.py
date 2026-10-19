"""deck.events: the loop's input, dispatch and timers.

Input comes as iigs.events() gives it, a frame's worth at a time:
('down', x, y) and ('up', x, y) at the button's edges, ('key', code,
mods), ('dropped', n). Where the ROM has no iigs.events yet, an adapter
reads mouse() and the $C000 latch once a frame into the same events
(it can lose a click held for less than a frame, and the first of two
keys typed inside one: the native can't).

Dispatch:
- a press on a window raises it; on its title bar it drags it; on its
  close box (released there) it closes it; on a child, the child gets
  on_down(x, y), the moves, and on_up(x, y, inside), in its window's
  content coordinates, and the focus if it is focusable;
- a key goes to the focused window's focused child (on_key(code, mods),
  True if taken), then to the handlers of on_key(f), last first; Tab
  moves the focus; Esc, if nothing took it, ends deck.run();
- a modal grab (a menu) gets every press, move and key first:
  grab(obj) / release().

Timers: every(n, f) and after(n, f) call f after n frames (ticks);
cancel() stops one. A late timer fires once, then keeps its period from
its deadline. ticks() is 30 bits and wraps (~207 days); due() compares
across the wrap.

step() runs one frame of all this; deck.run() loops it.
"""
import iigs
from iigs import mouse as _mouse, ticks as _ticks, vbl as _vbl

from deck import screen, wm, cursor

MASK = 0x3FFFFFFF
HALF = 0x20000000
TAB = 9
ESC = 27

_native = [hasattr(iigs, 'events')]
_wait = [hasattr(iigs, 'wait')]
# (bound once: a module attribute's lookup each step costs more than this)
_events = iigs.events if _native[0] else None
_sleep = iigs.wait if _wait[0] else None
_idle = [0]        # frames since anything happened
IDLE_AFTER = 0     # frames of quiet before the loop sleeps longer
IDLE_WAIT = 30     # then it sleeps up to this many frames at a time
# (iigs.wait wakes on a pointer move as on an event (main 6feb552), so
# a long sleep still follows the pointer: no busy spell is needed)
DRAG_POINTER = True  # the pointer shown during a window's drag
_btn = [False]
_last = [-1, -1]
_press = [None]        # the child pressed, or ('close', window)
_grab = [None]         # a modal grab (a menu): gets presses first
_keys = []             # on_key handlers
_timers = []           # by deadline, soonest first
_dropped = [0]
_running = [False]
_sprites = cursor._sprites  # (empty: no pointer)


def use_adapter(on):
    """Read mouse() and $C000 (True) instead of iigs.events (False, the
    default when the ROM has it). For tests."""
    _native[0] = hasattr(iigs, 'events') and not on


def capture(on):
    """Start (True) or stop (False) taking input."""
    if _native[0]:
        iigs.events(on)
    _btn[0] = _mouse()[2]


def poll():
    """The events since the last poll (a list, as iigs.events gives)."""
    if _native[0]:
        return iigs.events()
    return _adapt(_mouse())


def _adapt(m):
    out = []
    if m[2] != _btn[0]:
        _btn[0] = m[2]
        out.append(('down' if m[2] else 'up', m[0], m[1]))
    k = peek(0xC000)
    if k > 127 and k != 0x83:      # a Ctrl-C stays for KeyboardInterrupt
        poke(0xC010, 0)
        out.append(('key', k & 127, peek(0xC025) & 0xC3))
    return out


def dropped():
    """How many events the ROM's queue dropped, all told."""
    return _dropped[0]


def on_key(f):
    """Call f(code, mods) for a key no focused child took; f returns True
    if it took it. The last added is asked first."""
    _keys.insert(0, f)
    return f


def grab(obj):
    """Send every press to obj.on_down(x, y) and on_up(x, y) (screen
    coordinates) and moves to obj.on_move(x, y), till release()."""
    _grab[0] = obj


def release():
    _grab[0] = None


# ---- timers ---------------------------------------------------------------

def due(now, at):
    """Whether tick at has come by tick now (across the 30-bit wrap)."""
    return ((now - at) & MASK) < HALF


class Timer:
    """A pending call; cancel() stops it. (Its state is a list, [at,
    period, f, live], kept in the timers' queue: on the machine a list
    index costs half an attribute's lookup, and a clock fires each
    second.)"""

    def __init__(self, n, f, period):
        self.r = [(_ticks() + n) & MASK, period, f, True]
        _add(self.r)

    def cancel(self):
        r = self.r
        r[3] = False
        if r in _timers:
            _timers.remove(r)


def _add(r):
    if not _timers:
        _timers.append(r)
        return
    now = _ticks()
    d = (r[0] - now) & MASK
    i = 0
    n = len(_timers)
    while i < n and ((_timers[i][0] - now) & MASK) <= d:
        i += 1
    _timers.insert(i, r)


def every(n, f):
    """Call f() every n frames (n >= 1); a Timer."""
    return Timer(n, f, n if n > 0 else 1)


def after(n, f):
    """Call f() once, n frames from now; a Timer."""
    return Timer(n, f, 0)


def _fire(now):
    while _timers and ((now - _timers[0][0]) & MASK) < HALF:
        r = _timers.pop(0)
        r[2]()
        p = r[1]
        if p and r[3]:
            at = (r[0] + p) & MASK
            while ((now - at) & MASK) < HALF:
                at = (at + p) & MASK
            r[0] = at
            _add(r)


# ---- dispatch ---------------------------------------------------------------

def _rel(win, x, y):
    ox, oy = win.content_origin()
    return x - ox, y - oy


def _down(x, y):
    g = _grab[0]
    if g is not None:
        g.on_down(x, y)
        return
    # (written inline, not through wm.window_at, part_at and child_at: a
    # press shows within a few frames only if finding its target is
    # cheap; each Python call costs ~1/10 of a frame on the machine)
    lay = screen._layers
    i = len(lay) - 1
    w = None
    while i >= 0:
        l = lay[i]
        r = l.rect
        if r[0] <= x < r[0] + r[2] and r[1] <= y < r[1] + r[3]:
            if isinstance(l, wm.Window):
                w = l
            break
        i -= 1
    if w is None:
        return
    if lay[-1] is not w:
        wm.raise_(w)
    if y < r[1] + wm.TITLE_H + 1:
        if w.closable and x < r[0] + 12:
            _press[0] = ('close', w)
        else:
            wm.drag_start(w, x, y)
        return
    rx = x - r[0] - wm.INSET_X
    ry = y - r[1] - wm.INSET_Y
    kids = w.children
    k = len(kids) - 1
    while k >= 0:
        c = kids[k]
        cx = c.x
        cy = c.y
        if cx <= rx < cx + c.w and cy <= ry < cy + c.h:
            break
        k -= 1
    else:
        return
    _press[0] = c
    # the press shows first, then the focus moves (the verifier: a
    # focus change's repaint before it held the press back 8 frames)
    if hasattr(c, 'on_down'):
        c.on_down(rx, ry)
    if getattr(c, 'focusable', False):
        w.set_focus(c)


def _up(x, y):
    g = _grab[0]
    if g is not None:
        g.on_up(x, y)
        return
    if wm.dragging() is not None:
        wm.drag_end()
        return
    p = _press[0]
    _press[0] = None
    if p is None:
        return
    if type(p) is tuple:
        w = p[1]
        if w.shown and w.part_at(x, y) == 'close':
            w.close()
        return
    w = p.win
    if hasattr(p, 'on_up'):
        rx, ry = _rel(w, x, y)
        inside = p.x <= rx < p.x + p.w and p.y <= ry < p.y + p.h and wm.window_at(x, y) is w
        p.on_up(rx, ry, inside)


def _move(x, y):
    g = _grab[0]
    if g is not None:
        if hasattr(g, 'on_move'):
            g.on_move(x, y)
        return
    if wm._drag[0] is not None:
        wm.drag_to(x, y)
        return
    p = _press[0]
    if p is not None and type(p) is not tuple and hasattr(p, 'on_move'):
        rx, ry = _rel(p.win, x, y)
        p.on_move(rx, ry)


def _key(code, mods):
    g = _grab[0]
    if g is not None and hasattr(g, 'on_key') and g.on_key(code, mods):
        return
    w = wm.focused()
    if w is not None:
        if code == TAB:
            w.next_focus()
            return
        f = w.focus
        if f is not None and f.on_key(code, mods):
            return
    for h in _keys:
        if h(code, mods):
            return
    if code == ESC:
        _running[0] = False


def dispatch(e):
    """Act on one event (as poll() gives)."""
    k = e[0]
    if k == 'down':
        _down(e[1], e[2])
    elif k == 'up':
        _up(e[1], e[2])
    elif k == 'key':
        _key(e[1], e[2])
    elif k == 'dropped':
        _dropped[0] += e[1]


def step():
    """One frame: the input, the pointer's move, the timers due, the
    cursor last; with nothing to do, sleep (iigs.wait: an event wakes
    it at once) a frame, or after IDLE_AFTER quiet frames IDLE_WAIT of
    them. (Idle, it is a few lines: each Python line costs ~1% of a frame
    on the machine.)"""
    m = _mouse()
    if _native[0]:
        evs = _events()
    elif m[2] != _btn[0] or peek(0xC000) > 127:
        evs = _adapt(m)
    else:
        evs = None
    t = _timers
    moved = m[0] != _last[0] or m[1] != _last[1]
    if evs or moved or t and ((_ticks() - t[0][0]) & MASK) < HALF:
        # (no wait after work: it would round each busy step up to whole
        # frames; an idle step waits). Only input restarts the busy
        # spell: a timer's firing (a clock) leaves the loop asleep.
        if evs or moved:
            _idle[0] = 0
        _work(m, evs)
    elif not _wait[0]:
        _vbl()
    else:
        q = _idle[0]
        if q < IDLE_AFTER:
            # lately busy: a frame at a time (the pointer follows); an
            # event (a click, a key) ends the wait at once
            _idle[0] = q + 1
            _sleep(1)
            return
        # quiet: sleep IDLE_WAIT frames, or to the next timer, whichever
        # is sooner; an event or a pointer move ends it at once
        n = IDLE_WAIT
        if t:
            k = (t[0][0] - _ticks()) & MASK
            if k < n:
                n = k if k > 0 else 1
        _sleep(n)


def _work(m, evs):
    x = m[0]
    y = m[1]
    if x != _last[0] or y != _last[1]:
        _last[0] = x
        _last[1] = y
        cursor.hide()
        if wm._drag[0] is not None:
            wm.drag_to(x, y)
        else:
            _move(x, y)
    if evs:
        for e in evs:
            dispatch(e)
    if _timers:
        now = _ticks()
        if ((now - _timers[0][0]) & MASK) < HALF:
            _fire(now)
    # the pointer last: shown again if a move or a draw under it took it
    # off (deck.screen hides it for a draw it overlaps)
    if not screen._cur[0] and _running[0] and _sprites and (DRAG_POINTER or wm._drag[0] is None):
        cursor.show(_last[0], _last[1])


def run(text=True):
    """Loop step() until Esc (nobody took it) or quit(); then, if text,
    back to the text screen."""
    _running[0] = True
    capture(True)
    if _sprites:
        m = _mouse()
        _last[0] = m[0]
        _last[1] = m[1]
        cursor.show(m[0], m[1])
    try:
        while _running[0]:
            step()
    finally:
        _running[0] = False
        capture(False)
        cursor.hide()
        if text:
            iigs.text()


def quit():
    """End run() after this frame."""
    _running[0] = False


def reset():
    """Forget handlers, timers, grabs and presses (deck.start's)."""
    _idle[0] = 0
    del _keys[:]
    del _timers[:]
    _grab[0] = None
    _press[0] = None
    _dropped[0] = 0
    _last[0] = -1
    _last[1] = -1

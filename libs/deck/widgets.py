"""deck.widgets: the bricks a window holds.

    w = deck.Window('UPLINK', 20, 20, 200, 100)
    log = w.add(Label('idle', 4, 4))
    w.add(TextInput(4, 20, 180, on_enter=lambda s: log.set('> ' + s)))
    w.add(Button('PING', 4, 40, on_click=lambda: log.set('pong')))

Each takes its place (x, y) in its window's content, in pixels, and
draws itself in the colour roles (deck.screen's). A change redraws only
the widget, under the drawing rule (covered, it waits until exposed).
Keys reach the focused widget (Tab moves the focus, a click gives it).

Label(text, x, y), Button(label, x, y, on_click), TextInput(x, y, w,
text, on_enter, on_change), Checkbox(label, x, y, checked, on_change),
ProgressBar(x, y, w, value, max), Panel(x, y, w, h, title).
"""
from deck import screen, wm

IX = wm.INSET_X
IY = wm.INSET_Y
RETURN = 13
DELETE = 127
LEFT = 8
RIGHT = 21
SPACE = 32


class Widget:
    """The base: a box (x, y, w, h) in a window's content. paint() draws
    it; redraw() draws it now under the drawing rule."""
    focusable = False

    def __init__(self, x, y, w, h):
        self.x = x
        self.y = y
        self.w = w
        self.h = h
        self.win = None
        self.stale = False

    def redraw(self):
        """Draw it now (if it is in a shown window)."""
        win = self.win
        if win is not None:
            win.redraw(self)

    def paint(self):
        pass

    def at(self):
        """Its top left on the screen."""
        r = self.win.rect
        return (r[0] + IX + self.x, r[1] + IY + self.y)


class Label(Widget):
    """Text, one line. set(text) changes it; the box grows with longer
    text up to its window's edge (or stays w wide, if given); what
    doesn't fit is cut."""

    def __init__(self, text, x, y, fg=None, bg=None, font=None, w=None):
        h = 8 if font is None else len(font) // 95
        Widget.__init__(self, x, y, w if w is not None else 8 * len(text), h)
        self.grows = w is None
        self.text = text
        self.fg = fg
        self.bg = bg
        self.font = font

    def set(self, text):
        """Show text instead (redrawn at once)."""
        if text != self.text:
            self.text = text
            n = 8 * len(text)
            if self.grows and n > self.w:
                win = self.win
                most = n if win is None else win.rect[2] - IX - 2 - self.x
                self.w = n if n < most else most
            self.redraw()

    def paint(self):
        win = self.win
        r = win.rect
        n = self.w // 8
        s = self.text[:n]
        if len(s) < n:
            s = s + ' ' * (n - len(s))
        fg = screen.FG if self.fg is None else self.fg
        bg = screen.BG if self.bg is None else self.bg
        screen.text(r[0] + IX + self.x, r[1] + IY + self.y, s, fg, bg, self.font, win)


class Button(Widget):
    """A button: label in a box; on_click() when released over it. It
    shows pressed while the button is held over it. Space or Return
    clicks it when it has the focus."""
    focusable = True

    def __init__(self, label, x, y, on_click=None, w=None):
        Widget.__init__(self, x, y, w if w is not None else 8 * len(label) + 8, 12)
        self.label = label
        self.on_click = on_click
        self.pressed = False
        self.focused = False

    def paint(self):
        win = self.win
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        w = self.w
        if self.pressed:
            face, ink, edge = screen.ACCENT, screen.BG, screen.ACCENT
        else:
            face, ink = screen.BG, screen.FG
            edge = screen.ACCENT if self.focused else screen.DIM
        screen.fill(x, y, w, 12, edge, win)
        screen.fill(x + 1, y + 1, w - 2, 10, face, win)
        screen.text(x + (w - 8 * len(self.label)) // 2, y + 2, self.label, ink, None, None, win)

    def on_down(self, x, y):
        if not self.pressed:
            self.pressed = True
            _face(self, screen.ACCENT, screen.BG)

    def on_move(self, x, y):
        p = 0 <= x < self.w and 0 <= y < self.h
        if p != self.pressed:
            self.pressed = p
            if p:
                _face(self, screen.ACCENT, screen.BG)
            else:
                _face(self, screen.BG, screen.FG)

    def on_up(self, x, y, inside):
        if self.pressed:
            self.pressed = False
            _face(self, screen.BG, screen.FG)
        if inside and self.on_click is not None:
            self.on_click()

    def on_key(self, code, mods):
        if code == SPACE or code == RETURN:
            if self.on_click is not None:
                self.on_click()
            return True
        return False

    def on_focus(self, on):
        self.focused = on
        self.redraw()


def _face(b, face, ink):
    """A button's face and label in face and ink: a press's redraw. (A
    module function, reading each attribute once: on the machine an
    instance attribute costs ~2.2K cycles and its name ~230 a letter.)"""
    win = b.win
    if win is None or not win.shown:
        return
    r = win.rect
    x = r[0] + IX + b.x
    y = r[1] + IY + b.y
    w = b.w
    lab = b.label
    screen.fill(x + 1, y + 1, w - 2, 10, face, win)
    screen.text(x + ((w - (len(lab) << 3)) >> 1), y + 2, lab, ink, None, None, win)


class TextInput(Widget):
    """A line of typed text, w pixels wide (8 a character). Keys: what
    prints is inserted at the caret, Delete takes the one before it, the
    arrows move it, Return calls on_enter(text). on_change(text) after
    each edit. set(text) replaces it. Longer text scrolls."""
    focusable = True

    def __init__(self, x, y, w, text='', on_enter=None, on_change=None, max=255):
        Widget.__init__(self, x, y, w, 10)
        self.text = text
        self.caret = len(text)
        self.view = 0
        self.cells = (w - 4) // 8
        self.on_enter = on_enter
        self.on_change = on_change
        self.max = max
        self.focused = False

    def set(self, text):
        """Replace the text (the caret at its end)."""
        self.text = text
        self.caret = len(text)
        self._scroll()
        self.redraw()

    def _scroll(self):
        n = self.cells - 1
        if self.caret < self.view:
            self.view = self.caret
        elif self.caret > self.view + n:
            self.view = self.caret - n

    def paint(self):
        win = self.win
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        screen.fill(x, y, self.w, 10, screen.ACCENT if self.focused else screen.DIM, win)
        self._cells(x, y, self.view)

    def _cells(self, x, y, i):
        """Draw the characters from text index i to the box's end, and
        the caret (an inverse cell)."""
        win = self.win
        n = self.cells
        v = self.view
        s = self.text[i:v + n]
        s = s + ' ' * (v + n - i - len(s))
        fg = screen.FG
        bg = screen.BG
        cx = x + 2 + 8 * (i - v)
        screen.text(cx, y + 1, s, fg, bg, None, win)
        if self.focused:
            k = self.caret
            if i <= k < v + n:
                ch = self.text[k] if k < len(self.text) else ' '
                screen.text(x + 2 + 8 * (k - v), y + 1, ch, bg, fg, None, win)

    def _edited(self, i):
        # redraw from text index i on (the whole box if it scrolled)
        v = self.view
        self._scroll()
        win = self.win
        if win is not None and win.shown:
            r = win.rect
            x = r[0] + IX + self.x
            y = r[1] + IY + self.y
            was = win.stale
            win.stale = False
            self._cells(x, y, i if self.view == v and i >= v else self.view)
            self.stale = self.stale or win.stale
            win.stale = was or win.stale
        if self.on_change is not None:
            self.on_change(self.text)

    def on_key(self, code, mods):
        t = self.text
        k = self.caret
        if 32 <= code < 127 and not mods & 0x82:
            n = len(t)
            if n >= self.max:
                return True
            ch = chr(code)
            v = self.view
            win = self.win
            if k == n and k - v < self.cells - 1 and self.on_change is None and win is not None and win.shown:
                # the common case, typing at the end in view: the
                # character, then the caret's cell after it
                self.text = t + ch
                self.caret = k + 1
                r = win.rect
                x = r[0] + IX + self.x + 2 + ((k - v) << 3)
                y = r[1] + IY + self.y + 1
                fg = screen.FG
                bg = screen.BG
                screen.text(x, y, ch, fg, bg, None, win)
                if self.focused:
                    screen.text(x + 8, y, ' ', bg, fg, None, win)
                return True
            self.text = t[:k] + ch + t[k:]
            self.caret = k + 1
            self._edited(k)
        elif code == DELETE:
            if k > 0:
                self.text = t[:k - 1] + t[k:]
                self.caret = k - 1
                self._edited(k - 1)
        elif code == LEFT:
            if k > 0:
                self.caret = k - 1
                self._edited(k - 1)
        elif code == RIGHT:
            if k < len(t):
                self.caret = k + 1
                self._edited(k)
        elif code == RETURN:
            if self.on_enter is not None:
                self.on_enter(t)
        else:
            return False
        return True

    def on_focus(self, on):
        self.focused = on
        self.redraw()


class Checkbox(Widget):
    """A box and a label; a click (or Space, focused) turns it over and
    calls on_change(checked)."""
    focusable = True

    def __init__(self, label, x, y, checked=False, on_change=None):
        Widget.__init__(self, x, y, 12 + 8 * len(label), 8)
        self.label = label
        self.checked = checked
        self.on_change = on_change

    def paint(self):
        win = self.win
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        screen.fill(x, y, 8, 8, screen.DIM, win)
        screen.fill(x + 1, y + 1, 6, 6, screen.ACCENT if self.checked else screen.BG, win)
        screen.text(x + 12, y, self.label, screen.FG, screen.BG, None, win)

    def toggle(self):
        """Turn it over (and tell on_change)."""
        self.checked = not self.checked
        win = self.win
        if win is not None and win.shown:
            r = win.rect
            screen.fill(r[0] + IX + self.x + 1, r[1] + IY + self.y + 1, 6, 6, screen.ACCENT if self.checked else screen.BG, win)
        if self.on_change is not None:
            self.on_change(self.checked)

    def on_up(self, x, y, inside):
        if inside:
            self.toggle()

    def on_key(self, code, mods):
        if code == SPACE:
            self.toggle()
            return True
        return False


class ProgressBar(Widget):
    """A bar filled value/max of the way; set(value) moves it, drawing
    only the part that changed."""

    def __init__(self, x, y, w, value=0, max=100, h=8):
        Widget.__init__(self, x, y, w, h)
        self.max = max if max > 0 else 1
        self.value = 0
        self.value = self._clamp(value)

    def _clamp(self, v):
        return 0 if v < 0 else self.max if v > self.max else v

    def _px(self, v):
        return (self.w - 2) * v // self.max

    def paint(self):
        win = self.win
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        p = self._px(self.value)
        screen.frame(x, y, self.w, self.h, screen.DIM, win)
        screen.fill(x + 1, y + 1, p, self.h - 2, screen.ACCENT, win)
        screen.fill(x + 1 + p, y + 1, self.w - 2 - p, self.h - 2, screen.BG, win)

    def set(self, value):
        """Show value (clamped to 0..max)."""
        v = self._clamp(value)
        a = self._px(self.value)
        b = self._px(v)
        self.value = v
        win = self.win
        if a == b or win is None or not win.shown:
            return
        r = win.rect
        x = r[0] + IX + self.x + 1
        y = r[1] + IY + self.y + 1
        if b > a:
            screen.fill(x + a, y, b - a, self.h - 2, screen.ACCENT, win)
        else:
            screen.fill(x + b, y, a - b, self.h - 2, screen.BG, win)


class Panel(Widget):
    """A framed box with an optional title, to group widgets: add(w)
    places w at (w.x, w.y) inside the panel and puts it in the window."""

    def __init__(self, x, y, w, h, title=None):
        Widget.__init__(self, x, y, w, h)
        self.title = title

    def inner(self):
        """The panel's inside (x, y, w, h) in its window's content."""
        top = 10 if self.title else 3
        return (self.x + 3, self.y + top, self.w - 6, self.h - top - 3)

    def add(self, w):
        """Put w in the panel (its x, y from the panel's inside); w."""
        i = self.inner()
        w.x += i[0]
        w.y += i[1]
        return self.win.add(w)

    def paint(self):
        win = self.win
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        t = 4 if self.title else 0
        screen.frame(x, y + t, self.w, self.h - t, screen.DIM, win)
        if self.title:
            screen.text(x + 6, y, ' ' + self.title + ' ', screen.FG, screen.BG, None, win)

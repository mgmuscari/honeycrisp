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
ProgressBar(x, y, w, value, max), Panel(x, y, w, h, title),
ListView(x, y, w, rows, items, on_select), Menu(items, on_pick) (opened
with open(x, y) anywhere), MenuButton(label, x, y, items, on_pick).
"""
from iigs import copy as iigs_copy, grab as iigs_grab, blit as iigs_blit

from deck import screen, wm, events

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
        if text == self.text:
            return
        self.text = text
        n = len(text)
        w = self.w
        if n << 3 > w and self.grows:
            win = self.win
            most = n << 3 if win is None else win.rect[2] - IX - 2 - self.x
            w = n << 3 if n << 3 < most else most
            self.w = w
        win = self.win
        if win is None or not win.shown:
            return
        # (straight to the screen when nothing covers it: a clock's label
        # once a second, measured; else the drawing rule's redraw)
        r = win.rect
        x = r[0] + IX + self.x
        y = r[1] + IY + self.y
        if screen.begin(win, (x, y, w, self.h)):
            k = w >> 3
            s = text + ' ' * (k - n) if n < k else text[:k]
            fg = self.fg
            bg = self.bg
            screen.text(x, y, s, screen.FG if fg is None else fg, screen.BG if bg is None else bg, self.font, win)
            screen.end()
        else:
            screen.end()
            win.redraw(self)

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
        # the edge alone shows the focus (not the face and label)
        self.focused = on
        win = self.win
        if win is None or not win.shown or self.pressed:
            return
        x, y = self.at()
        screen.begin(win, (x, y, self.w, 12))
        screen.frame(x, y, self.w, 12, screen.ACCENT if on else screen.DIM, win)
        screen.end()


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
    screen.begin(win, (x, y, w, 12))
    screen.fill(x + 1, y + 1, w - 2, 10, face, win)
    screen.text(x + ((w - (len(lab) << 3)) >> 1), y + 2, lab, ink, None, None, win)
    screen.end()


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
                screen.begin(win, (x, y, 16, 8))
                screen.text(x, y, ch, fg, bg, None, win)
                if self.focused:
                    screen.text(x + 8, y, ' ', bg, fg, None, win)
                screen.end()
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
        # the border and the caret's cell alone show the focus
        self.focused = on
        win = self.win
        if win is None or not win.shown:
            return
        x, y = self.at()
        w = self.w
        c = screen.ACCENT if on else screen.DIM
        e = x + 2 + (self.cells << 3)
        screen.begin(win, (x, y, w, 10))
        # what paint() shows of the box around the cells: its outline,
        # the column inside its left edge, and what's right of the cells
        screen.frame(x, y, w, 10, c, win)
        screen.fill(x + 1, y + 1, 1, 8, c, win)
        screen.fill(e, y + 1, x + w - 1 - e, 8, c, win)
        k = self.caret
        v = self.view
        if v <= k < v + self.cells:
            t = self.text
            ch = t[k] if k < len(t) else ' '
            fg = screen.FG
            bg = screen.BG
            if on:
                fg, bg = bg, fg
            screen.text(x + 2 + ((k - v) << 3), y + 1, ch, fg, bg, None, win)
        screen.end()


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
        m = self.max
        v = 0 if value < 0 else m if value > m else value
        w2 = self.w - 2
        a = w2 * self.value // m
        b = w2 * v // m
        self.value = v
        win = self.win
        if a == b or win is None or not win.shown:
            return
        # (one cover check, then the fill straight: a clock's bar, once a
        # second; measured 2.5 frames through the methods and the rule)
        r = win.rect
        x = r[0] + IX + self.x + 1
        y = r[1] + IY + self.y + 1
        h = self.h - 2
        if b > a:
            box = (x + a, y, b - a, h)
            c = screen.ACCENT
        else:
            box = (x + b, y, a - b, h)
            c = screen.BG
        if screen.begin(win, box):
            screen.fill(box[0], box[1], box[2], h, c, win)
        else:
            screen.end()
            screen.fill(box[0], box[1], box[2], h, c, win)
        screen.end()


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


ROW = 9  # a list's or menu's row: 8 rows of text and 1 of space
UP = 11
DOWN = 10
ESC = 27


class ListView(Widget):
    """A list of strings, `rows` of them shown, one selected (accent).
    A click selects (and on_select(i, item) on its release over it);
    the up and down arrows move the selection, scrolling (by copy, a row
    at a time), Return calls on_select. x and w are kept to 4 pixels (a
    whole byte in both modes, for copy)."""
    focusable = True

    def __init__(self, x, y, w, rows, items=(), on_select=None):
        Widget.__init__(self, x & ~3, y, (w + 3) & ~3, rows * ROW + 3)
        self.rows = rows
        self.items = list(items)
        self.on_select = on_select
        self.top = 0
        self.selected = 0 if self.items else -1

    def set_items(self, items):
        """Show items instead (the first selected)."""
        self.items = list(items)
        self.top = 0
        self.selected = 0 if self.items else -1
        self.redraw()

    def paint(self):
        win = self.win
        x, y = self.at()
        screen.frame(x, y, self.w, self.h, screen.DIM, win)
        screen.fill(x + 1, y + 1, self.w - 2, self.h - 2, screen.BG, win)
        for r in range(self.rows):
            self._row(x, y, self.top + r)

    def _row(self, x, y, i):
        """Draw item i's row (if it is in view)."""
        r = i - self.top
        if r < 0 or r >= self.rows:
            return
        n = (self.w - 4) >> 3
        s = self.items[i] if 0 <= i < len(self.items) else ''
        s = s[:n] + ' ' * (n - len(s[:n]))
        if i == self.selected:
            fg, bg = screen.BG, screen.ACCENT
        else:
            fg, bg = screen.FG, screen.BG
        screen.text(x + 2, y + 2 + r * ROW, s, fg, bg, None, self.win)

    def select(self, i):
        """Select item i (clamped), scrolling it into view."""
        n = len(self.items)
        if n == 0:
            return
        i = 0 if i < 0 else n - 1 if i >= n else i
        old = self.selected
        if i == old:
            return
        self.selected = i
        win = self.win
        if win is None or not win.shown:
            return
        x, y = self.at()
        top = self.top
        rows = self.rows
        if i < top:
            nt = i
        elif i >= top + rows:
            nt = i - rows + 1
        else:
            self._row(x, y, old)
            self._row(x, y, i)
            return
        self.top = nt
        d = nt - top
        body = (x, y + 2, self.w, rows * ROW)
        if (d == 1 or d == -1) and screen.free(win, body):
            # one row: move the others by copy, draw the old and new rows
            if d == 1:
                iigs_copy(x, y + 2 + ROW, x + self.w - 1, y + 1 + rows * ROW, 0, -ROW)
            else:
                iigs_copy(x, y + 2, x + self.w - 1, y + 1 + (rows - 1) * ROW, 0, ROW)
            self._row(x, y, old)
            self._row(x, y, i)
        else:
            for r in range(rows):
                self._row(x, y, nt + r)

    def on_down(self, x, y):
        r = (y - 2) // ROW
        if 0 <= r < self.rows:
            self.select(self.top + r)

    def on_up(self, x, y, inside):
        if inside and self.on_select is not None and self.selected >= 0:
            self.on_select(self.selected, self.items[self.selected])

    def on_key(self, code, mods):
        if code == DOWN:
            self.select(self.selected + 1)
        elif code == UP:
            self.select(self.selected - 1)
        elif code == RETURN:
            if self.on_select is not None and self.selected >= 0:
                self.on_select(self.selected, self.items[self.selected])
        else:
            return False
        return True


class Menu(screen.Layer):
    """A pop-up list of choices: open(x, y) shows it on top of
    everything, saving what it covers, and takes the mouse and keys
    until it closes. on_pick(i, item) is called for the item released
    over (or chosen with the arrows and Return); a press outside, or
    Esc, closes it with nothing picked. Closing puts back what it
    covered (repainting there, if something under it changed)."""

    def __init__(self, items, on_pick=None):
        self.items = list(items)
        self.on_pick = on_pick
        w = 8 * max([len(s) for s in self.items] + [1]) + 8
        screen.Layer.__init__(self, (0, 0, w, ROW * len(self.items) + 3))
        self.shown = False
        self.hot = -1
        self.saved = None

    def open(self, x, y):
        """Show the menu with its top left at (x, y) (kept on the
        screen), on top, taking the input."""
        if self.shown:
            self.close()
        w, h = self.rect[2], self.rect[3]
        x = x if x + w <= screen.W else screen.W - w
        y = y if y + h <= screen.H else screen.H - h
        self.place((0 if x < 0 else x, 0 if y < 0 else y, w, h))
        r = self.rect
        screen._cursor_off(r)
        self.saved = iigs_grab(r[0], r[1], r[2], r[3])
        screen.push(self)
        self.shown = True
        self.hot = -1
        self.paint()
        events.grab(self)

    def close(self):
        """Take the menu off, putting back what it covered."""
        if not self.shown:
            return
        r = self.rect
        screen.pull(self)
        self.shown = False
        if events._grab[0] is self:
            events.release()
        screen._cursor_off(r)
        iigs_blit(r[0], r[1], r[2], r[3], self.saved)
        self.saved = None
        for l in screen.layers():
            if l.stale and screen.inter(l.rect, r) is not None:
                wm.expose(r)
                break

    def paint(self, within=None):
        r = self.rect
        screen.begin(self, r)
        screen.frame(r[0], r[1], r[2], r[3], screen.DIM, self)
        screen.fill(r[0] + 1, r[1] + 1, r[2] - 2, 1, screen.BG, self)
        for i in range(len(self.items)):
            self._row(i)
        screen.end()

    def _row(self, i):
        # a row: its background (the item's 9 rows, the inside's width),
        # then its text
        r = self.rect
        y = r[1] + 2 + i * ROW
        if i == self.hot:
            fg = screen.BG
            screen.fill(r[0] + 1, y, r[2] - 2, ROW, screen.ACCENT, self)
        else:
            fg = screen.FG
            screen.fill(r[0] + 1, y, r[2] - 2, ROW, screen.BG, self)
        screen.text(r[0] + 2, y, self.items[i], fg, None, None, self)

    def item_at(self, x, y):
        """The item index at screen (x, y), or -1."""
        r = self.rect
        if not (r[0] <= x < r[0] + r[2]):
            return -1
        i = (y - r[1] - 2) // ROW
        return i if 0 <= i < len(self.items) and y >= r[1] + 2 else -1

    def _hot(self, i):
        if i != self.hot:
            old = self.hot
            self.hot = i
            screen.begin(self, self.rect)
            if old >= 0:
                self._row(old)
            if i >= 0:
                self._row(i)
            screen.end()

    def _pick(self, i):
        self.close()
        if self.on_pick is not None:
            self.on_pick(i, self.items[i])

    def on_down(self, x, y):
        if not screen.contains(self.rect, x, y):
            self.close()
        else:
            self._hot(self.item_at(x, y))

    def on_move(self, x, y):
        self._hot(self.item_at(x, y))

    def on_up(self, x, y):
        i = self.item_at(x, y)
        if i >= 0:
            self._pick(i)

    def on_key(self, code, mods):
        n = len(self.items)
        if code == DOWN:
            self._hot(0 if self.hot < 0 else (self.hot + 1) % n)
        elif code == UP:
            self._hot(n - 1 if self.hot <= 0 else self.hot - 1)
        elif code == RETURN:
            if self.hot >= 0:
                self._pick(self.hot)
        elif code == ESC:
            self.close()
        return True


class MenuButton(Button):
    """A button that opens a Menu of items under itself; on_pick(i, item)
    as Menu's."""

    def __init__(self, label, x, y, items, on_pick=None, w=None):
        Button.__init__(self, label, x, y, None, w)
        self.menu = Menu(items, on_pick)

    def on_down(self, x, y):
        bx, by = self.at()
        self.menu.open(bx, by + self.h)

    def on_key(self, code, mods):
        if code == SPACE or code == RETURN or code == DOWN:
            bx, by = self.at()
            self.menu.open(bx, by + self.h)
            return True
        return False

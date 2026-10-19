"""A fake `iigs` for CPython: a byte-exact model of the super hi-res
screen ($E1:2000-$E1:9FFF: pixels, SCBs, palettes) and of the natives
deck uses, so the library's tests run under CPython quickly.

It is the ROM's behaviour as its own pins state it (src/rom.rs: ShrRef,
text_model, the blit/grab/copy/mask models). tests/threadsnake_deck.rs
runs every case on CPython (this) and on the machine, and compares their
output and their screens byte for byte: where this model is wrong, that
comparison says so.

It also puts peek and poke in builtins (the machine's own builtins):
the screen reads and writes this model; $C000/$C010 are the keyboard's
one-byte latch, which the test presses with key(); anything else is a plain dict of bytes.

Test hooks (not on the machine; a case that uses them is CPython-only):
key(c), set_mouse(x, y, down), MEM (the $E1 bank's model, a bytearray
of 0x10000), frames (the vbl count).
"""
import builtins
import os

MEM = bytearray(0x10000)  # bank $E1: pixels at $2000, SCBs $9D00, palettes $9E00
PIX = 0x2000
SCB = 0x9D00
PAL = 0x9E00
_other = {}
_strobe = [0]
_mouse = [0, 0, False]
frames = [0]
_on = [False]

PAL320 = [0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00,
          0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF]
PAL640 = [0x000, 0x00F, 0xF70, 0xFFF] * 4


def _font8():
    here = os.environ.get('DECK_REPO') or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..')
    with open(os.path.join(here, 'src', 'font.txt')) as f:
        rows = [l for l in f.read().split('\n') if l.strip() and not l.startswith('//')]
    glyphs = [[0] * 8 for _ in range(96)]
    for r, line in enumerate(rows):
        band, row = r // 7, r % 7
        for i, cell in enumerate(line.split()):
            bits = 0
            for ch in cell:
                bits = bits << 1 | (ch == '#')
            glyphs[band * 16 + i][row] = bits
    return bytes(glyphs[g][r] << 2 & 0xFF for g in range(95) for r in range(8))


FONT8 = _font8()


def _int(v):
    if isinstance(v, bool) or not isinstance(v, int):
        raise TypeError("'%s' object cannot be interpreted as an integer" % type(v).__name__)
    return v


def _m640(y):
    return MEM[SCB + min(max(y, 0), 199)] & 0x80 != 0


def _color(c, y0, y1):
    c = _int(c)
    if not 0 <= c < 16:
        raise ValueError('color must be in range(0, 16)')
    if c > 3:
        for y in range(max(min(y0, y1), 0), min(max(y0, y1), 199) + 1):
            if MEM[SCB + y] & 0x80:
                raise ValueError('color must be in range(0, 4)')
        if max(y0, y1) < 0 and MEM[SCB] & 0x80 or min(y0, y1) > 199 and MEM[SCB + 199] & 0x80:
            raise ValueError('color must be in range(0, 4)')
    return c


def _put(x, y, c):
    if not 0 <= y < 200:
        return
    row = PIX + y * 160
    if MEM[SCB + y] & 0x80:
        if not 0 <= x < 640:
            return
        b, sh = row + x // 4, 6 - 2 * (x & 3)
        MEM[b] = MEM[b] & ~(3 << sh) & 0xFF | (c & 3) << sh
    else:
        if not 0 <= x < 320:
            return
        b = row + x // 2
        MEM[b] = MEM[b] & 0x0F | c << 4 if x & 1 == 0 else MEM[b] & 0xF0 | c


def _get(x, y):
    row = PIX + y * 160
    if MEM[SCB + y] & 0x80:
        return MEM[row + x // 4] >> (6 - 2 * (x & 3)) & 3
    b = MEM[row + x // 2]
    return b >> 4 if x & 1 == 0 else b & 15


# ---- the natives ---------------------------------------------------------

def shr(mode=320, clear=True):
    if mode not in (320, 640):
        raise ValueError('mode must be 320 or 640')
    _on[0] = True
    if clear:
        MEM[PIX:PIX + 32000] = bytes(32000)
        v = 0x80 if mode == 640 else 0
        MEM[SCB:SCB + 200] = bytes([v]) * 200
        for i, c in enumerate(PAL640 if mode == 640 else PAL320):
            MEM[PAL + 2 * i] = c & 0xFF
            MEM[PAL + 2 * i + 1] = c >> 8
    else:
        for y in range(200):
            MEM[SCB + y] = MEM[SCB + y] & 0x7F | (0x80 if mode == 640 else 0)


def text():
    _on[0] = False


def palette(n, i, rgb):
    if not 0 <= n < 16:
        raise ValueError('palette must be in range(0, 16)')
    if not 0 <= i < 16:
        raise ValueError('entry must be in range(0, 16)')
    if not 0 <= rgb < 0x1000:
        raise ValueError('color must be in range(0, 0x1000)')
    a = PAL + 32 * n + 2 * i
    MEM[a] = rgb & 0xFF
    MEM[a + 1] = rgb >> 8


def scb(y, v):
    if not 0 <= y < 200:
        raise ValueError('line must be in range(0, 200)')
    if not 0 <= v < 256:
        raise ValueError('byte must be in range(0, 256)')
    MEM[SCB + y] = v


def clear(c=0):
    c = _color(c, 0, 199)
    for y in range(200):
        v = c * 0x55 if MEM[SCB + y] & 0x80 else c * 0x11
        MEM[PIX + y * 160:PIX + y * 160 + 160] = bytes([v]) * 160


def plot(x, y, c):
    c = _color(c, y, y)
    _put(x, y, c)


def pixel(x, y):
    if not (0 <= y < 200 and 0 <= x < (640 if MEM[SCB + y] & 0x80 else 320)):
        raise ValueError('pixel is off the screen')
    return _get(x, y)


def line(x0, y0, x1, y1, c):
    c = _color(c, y0, y1)
    dx, sx = abs(x1 - x0), 1 if x0 < x1 else -1
    dy, sy = -abs(y1 - y0), 1 if y0 < y1 else -1
    err = dx + dy
    while True:
        _put(x0, y0, c)
        if x0 == x1 and y0 == y1:
            break
        e2 = 2 * err
        if e2 >= dy:
            err += dy
            x0 += sx
        if e2 <= dx:
            err += dx
            y0 += sy


def fill(x0, y0, x1, y1, c):
    c = _color(c, y0, y1)
    for y in range(max(min(y0, y1), 0), min(max(y0, y1), 199) + 1):
        for x in range(max(min(x0, x1), 0), min(max(x0, x1), 639) + 1):
            _put(x, y, c)


def rect(x0, y0, x1, y1, c):
    c = _color(c, y0, y1)
    for x in range(min(x0, x1), max(x0, x1) + 1):
        _put(x, y0, c)
        _put(x, y1, c)
    for y in range(min(y0, y1), max(y0, y1) + 1):
        _put(x0, y, c)
        _put(x1, y, c)


def _bytes(v, who, what='data'):
    if isinstance(v, str):
        return bytes(ord(ch) for ch in v)
    if isinstance(v, (bytes, bytearray)):
        return bytes(v)
    raise TypeError("%s's %s must be a bytearray or str, not %s" % (who, what, type(v).__name__))


def _box(x, y, w, h, who):
    m640 = _m640(y)
    ppb = 4 if m640 else 2
    if x % ppb or w % ppb:
        raise ValueError("%s's x and w must be %s" % (who, 'multiples of 4 on a 640 line' if m640 else 'even on a 320 line'))
    if not (0 <= w < 32768 and 0 <= h < 32768):
        raise ValueError("%s's w and h must be in range(0, 32768)" % who)
    return ppb


def _pixels_of(b, ppb):
    """The pixels of one packed byte, left first."""
    if ppb == 2:
        return (b >> 4, b & 15)
    return (b >> 6, b >> 4 & 3, b >> 2 & 3, b & 3)


def _blit(x, y, w, h, data, key, mask):
    ppb = _box(x, y, w, h, 'blit')
    bw = w // ppb
    if len(data) < bw * h:  # (more is fine: the ROM reads what it needs)
        raise ValueError("blit's data has %d bytes; it needs %d" % (len(data), bw * h))
    if key is not None and not 0 <= key < 16:
        raise ValueError('color must be in range(0, 16)')
    bits = 8 // ppb
    for r in range(h):
        ty = y + r
        if not 0 <= ty < 200:
            continue
        for k in range(bw):
            tc = x // ppb + k
            if not 0 <= tc < 160:
                continue
            a = PIX + ty * 160 + tc
            d = data[r * bw + k]
            if key is None and mask is None:
                MEM[a] = d
                continue
            out = MEM[a]
            dp = _pixels_of(d, ppb)
            mp = _pixels_of(mask[r * bw + k], ppb) if mask is not None else None
            for i in range(ppb):
                show = mp[i] != 0 if mp is not None else dp[i] != key
                if show:
                    sh = (ppb - 1 - i) * bits
                    out = out & ~(((1 << bits) - 1) << sh) & 0xFF | dp[i] << sh
            MEM[a] = out


def blit(x, y, w, h, data, key=None):
    _blit(x, y, w, h, _bytes(data, 'blit'), key, None)


def grab(x, y, w, h):
    ppb = _box(x, y, w, h, 'grab')
    bw = w // ppb
    out = bytearray(bw * h)
    for r in range(h):
        ty = y + r
        if not 0 <= ty < 200:
            continue
        for k in range(bw):
            tc = x // ppb + k
            if 0 <= tc < 160:
                out[r * bw + k] = MEM[PIX + ty * 160 + tc]
    return out


def copy(x0, y0, x1, y1, dx, dy):
    for v in (x0, y0, x1, y1, dx, dy):
        if not -4096 <= v < 4096:
            raise ValueError('coordinate must be in range(-4096, 4096)')
    xa, xb = min(x0, x1), max(x0, x1)
    ya, yb = min(y0, y1), max(y0, y1)
    ppb = 4 if _m640(ya) else 2
    if xa % ppb or (xb + 1) % ppb or dx % ppb:
        raise ValueError("copy's x0, x1 + 1 and dx must be %s" % ('multiples of 4 on a 640 line' if ppb == 4 else 'even on a 320 line'))
    c0, c1, bdx = xa // ppb, (xb + 1) // ppb, dx // ppb
    before = bytes(MEM[PIX:PIX + 32000])
    for y in range(ya, yb + 1):
        ty = y + dy
        if not (0 <= y < 200 and 0 <= ty < 200):
            continue
        for c in range(c0, c1):
            tc = c + bdx
            if 0 <= c < 160 and 0 <= tc < 160:
                MEM[PIX + ty * 160 + tc] = before[y * 160 + c]


def font():
    return bytearray(FONT8)


def text_at(x, y, s, fg=15, bg=None, font=None):
    if not isinstance(s, (str, bytes, bytearray)):
        raise TypeError("text_at's s must be a str or bytearray, not %s" % type(s).__name__)
    f = FONT8 if font is None else _bytes(font, 'text_at', 'font')
    if len(f) == 0 or len(f) % 95:
        raise ValueError("text_at's font has %d bytes; it needs a multiple of 95" % len(f))
    h = len(f) // 95
    m640 = _m640(y)
    if m640 and fg == 15:
        fg = 3  # the default's 640 colour (src/rom.rs's 640 cases)
    lim = 4 if m640 else 16
    if not 0 <= fg < lim or bg is not None and not 0 <= bg < lim:
        raise ValueError('color must be in range(0, %d)' % lim)
    sb = _bytes(s, 'text_at', 's')
    px, py = x, y
    for c in sb:
        if c == 10:
            px, py = x, py + h
            continue
        g = c - 32 if 32 <= c < 127 else 0
        for r in range(h):
            bits = f[g * h + r]
            for i in range(8):
                if bits & (0x80 >> i):
                    _put640(px + i, py + r, fg, m640)
                elif bg is not None:
                    _put640(px + i, py + r, bg, m640)
        px += 8
    return px


def _put640(x, y, c, m640):
    """text_at's put: the cell packs as line y's mode (the call's line)."""
    if not 0 <= y < 200:
        return
    row = PIX + y * 160
    if m640:
        if not 0 <= x < 640:
            return
        b, sh = row + x // 4, 6 - 2 * (x & 3)
        MEM[b] = MEM[b] & ~(3 << sh) & 0xFF | (c & 3) << sh
    else:
        if not 0 <= x < 320:
            return
        b = row + x // 2
        MEM[b] = MEM[b] & 0x0F | c << 4 if x & 1 == 0 else MEM[b] & 0xF0 | c


class _Sprite:
    def __init__(self, w, h, data, key, mask):
        self.w, self.h, self.data, self.key, self.mask = w, h, data, key, mask


def sprite(w, h, data, key=None, mask=None):
    if key is not None and mask is not None:
        raise ValueError('sprite takes key or mask, not both')
    d = _bytes(data, 'sprite')
    m = None if mask is None else _bytes(mask, 'sprite', 'mask')
    if m is not None and len(m) != len(d):
        raise ValueError("sprite's mask has %d bytes; it needs %d" % (len(m), len(d)))
    return _Sprite(w, h, d, key, m)


def draw(s, x, y):
    _blit(x, y, s.w, s.h, s.data, s.key, s.mask)


def vbl():
    frames[0] += 1


def ticks():
    return frames[0]


def mouse():
    return (_mouse[0], _mouse[1], _mouse[2])


_queue = []
_capture = [False]


def events(on=None):
    """iigs.events (feature/iigs-events, lead #L4): True clears the queue
    and starts capture, False stops it, None returns the queue (a list of
    ('down'|'up', x, y), ('key', code, mods), ('dropped', n)) and empties
    it. Here the test fills the queue with inject()."""
    if on is None:
        out = _queue[:]
        del _queue[:]
        return out
    _capture[0] = bool(on)
    del _queue[:]
    return None


def wait(n):
    """iigs.wait(frames) (main 2bb0847): sleep until an event is queued
    (capturing) or n frames pass; True if events wait. Here the test
    fills the queue, so a wait with nothing queued lets the frames pass."""
    if _capture[0] and _queue:
        return True
    frames[0] += n
    return False


# ---- the clip (main 89317cf: iigs.clip; src/rom.rs clip_merge) ---------

FULL = (0, 0, 639, 199)
_clip = [FULL]


def clip(*a):
    """clip(x0, y0, x1, y1): drawing from now on changes only pixels in
    that box (inclusive, intersected with the screen); clip() or
    clip(None): the whole screen. Returns the clip before, a tuple; an
    empty one is (0, 0, -1, -1)."""
    old = _clip[0]
    if len(a) == 0 or len(a) == 1 and a[0] is None:
        _clip[0] = FULL
        return old
    if len(a) != 4:
        raise TypeError('clip expected 4 arguments, got %d' % len(a))
    x0, y0, x1, y1 = [_int(v) for v in a]
    x0, x1 = min(x0, x1), max(x0, x1)
    y0, y1 = min(y0, y1), max(y0, y1)
    x0, y0, x1, y1 = max(x0, 0), max(y0, 0), min(x1, 639), min(y1, 199)
    _clip[0] = (x0, y0, x1, y1) if x0 <= x1 and y0 <= y1 else (0, 0, -1, -1)
    return old


def _clipped(draw):
    """Run draw() (an unclipped native); keep its pixels inside the clip
    only, each line in its own mode (clip_merge)."""
    c = _clip[0]
    if c == FULL:
        return draw()
    before = bytes(MEM[PIX:PIX + 32000])
    out = draw()
    after = bytes(MEM[PIX:PIX + 32000])
    MEM[PIX:PIX + 32000] = before
    x0, y0, x1, y1 = c
    for y in range(max(y0, 0), min(y1, 199) + 1):
        m640 = MEM[SCB + y] & 0x80
        ppb = 4 if m640 else 2
        hi = min(x1, 639 if m640 else 319)
        for x in range(max(x0, 0), hi + 1):
            b = y * 160 + x // ppb
            if m640:
                mask = 0xC0 >> (2 * (x & 3))
            else:
                mask = 0xF0 if x & 1 == 0 else 0x0F
            MEM[PIX + b] = MEM[PIX + b] & ~mask & 0xFF | after[b] & mask
    return out


def _with_clip(f):
    def g(*a, **k):
        return _clipped(lambda: f(*a, **k))
    g.__name__ = f.__name__
    g.__doc__ = f.__doc__
    return g


def _xor_rect(x0, y0, x1, y1, c):
    xa, xb, ya, yb = min(x0, x1), max(x0, x1), min(y0, y1), max(y0, y1)
    pts = []
    for x in range(xa, xb + 1):
        pts.append((x, ya))
        if yb != ya:
            pts.append((x, yb))
    for y in range(ya + 1, yb):
        pts.append((xa, y))
        if xb != xa:
            pts.append((xb, y))
    for x, y in pts:
        if not 0 <= y < 200:
            continue
        row = PIX + y * 160
        if MEM[SCB + y] & 0x80:
            if 0 <= x < 640:
                MEM[row + x // 4] ^= (c & 3) << (6 - 2 * (x & 3))
        elif 0 <= x < 320:
            MEM[row + x // 2] ^= c << 4 if x & 1 == 0 else c


_plain_rect = rect


def rect(x0, y0, x1, y1, c, xor=False):
    c = _color(c, y0, y1)
    if xor:
        _xor_rect(x0, y0, x1, y1, c)
    else:
        _plain_rect(x0, y0, x1, y1, c)


_plain_clear = clear


def clear(c=0):
    """Fills the clip (the whole screen without one)."""
    c = _color(c, 0, 199)
    for y in range(200):
        v = c * 0x55 if MEM[SCB + y] & 0x80 else c * 0x11
        MEM[PIX + y * 160:PIX + y * 160 + 160] = bytes([v]) * 160


for _n in ('plot', 'line', 'fill', 'rect', 'clear', 'blit', 'copy', 'text_at', 'draw'):
    globals()[_n] = _with_clip(globals()[_n])


# ---- test hooks (CPython only) ------------------------------------------

def inject(e):
    """Queue event e for events() (while capturing), and keep mouse() in
    step with a 'down' or 'up' (its x, y and button)."""
    if e[0] in ('down', 'up'):
        set_mouse(e[1], e[2], e[0] == 'down')
    if _capture[0]:
        _queue.append(e)

def key(c):
    """Press a key (an int or a one-character str): $C000 latches it,
    over any key not yet read, as the machine's one-byte latch does
    (verifier #8 (deck): no queue, so a burst between reads loses keys)."""
    _strobe[0] = 0x80 | (ord(c) if isinstance(c, str) else c)


def set_mouse(x, y, down=False):
    _mouse[0], _mouse[1], _mouse[2] = x, y, down


# ---- peek and poke --------------------------------------------------------

def _rd(a):
    if 0xE10000 <= a <= 0xE1FFFF:
        return MEM[a - 0xE10000]
    if a == 0xC000:
        return _strobe[0]
    if a == 0xC010:
        _strobe[0] &= 0x7F
        return 0
    return _other.get(a, 0)


def peek(address, n=None):
    if n is None:
        return _rd(address)
    return bytearray(_rd(address + i) for i in range(n))


def poke(address, v):
    if isinstance(v, int):
        v = [v]
    elif isinstance(v, str):
        v = [ord(c) for c in v]
    for i, b in enumerate(v):
        a = address + i
        if 0xE10000 <= a <= 0xE1FFFF:
            MEM[a - 0xE10000] = b
        elif a == 0xC010:
            _strobe[0] &= 0x7F
        else:
            _other[a] = b


builtins.peek = peek
builtins.poke = poke


def _dump():
    out = os.environ.get('DECK_SCREEN_OUT')
    if out:
        with open(out, 'wb') as f:
            f.write(bytes(MEM[0x2000:0xA000]))


import atexit
atexit.register(_dump)

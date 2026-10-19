"""deck.font: type faces for text, built from iigs.font().

A face is what iigs.text_at's font= takes: 95 glyphs (' '..'~') of h
bytes, a byte a row, bit 7 the leftmost pixel; every glyph is 8 pixels
wide. None means the built-in 8x8 face (thin(), 1-pixel strokes).
Faces are built once, when first asked for, and kept.
"""
import iigs

_faces = {}


def thin():
    """The built-in face: 8 rows, 1-pixel strokes (a new copy)."""
    return iigs.font()


def bold():
    """The built-in face with every stroke 2 pixels wide (8 rows)."""
    f = _faces.get('bold')
    if f is None:
        f = iigs.font()
        for i in range(len(f)):
            r = f[i]
            f[i] = r | r >> 1
        _faces['bold'] = f
    return f


def display():
    """A 12-row display face: the built-in's 7 rows drawn taller, bold."""
    f = _faces.get('display')
    if f is None:
        src = bold()
        # each of the 12 rows shows source row ROWS[k] (row 7 is blank)
        rows = (0, 0, 1, 1, 2, 3, 3, 4, 5, 5, 6, 7)
        f = bytearray(95 * 12)
        for g in range(95):
            s = g * 8
            d = g * 12
            for k in range(12):
                f[d + k] = src[s + rows[k]]
        _faces['display'] = f
    return f


def height(face=None):
    """The rows of face (None: the built-in, 8)."""
    return 8 if face is None else len(face) // 95


def measure(s, face=None):
    """(w, h) in pixels of s drawn in face: 8 a character, the longest
    line's; h a line's rows times the lines."""
    if s == '':
        return (0, height(face))
    lines = s.split('\n')
    return (8 * max([len(l) for l in lines]), height(face) * len(lines))

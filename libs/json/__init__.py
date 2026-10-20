"""json: JSON to and from Threadsnake values (a CPython subset)."""
# loads and dumps. Strings are bytes here: a \uXXXX escape (surrogate pairs
# too) becomes its UTF-8 bytes, and dumps writes non-ASCII bytes as they are
# (CPython escapes them). There are no floats: a number with a fraction or
# an exponent loads as its text, a str. Inside strings the scan is str.find
# (native), so a long text costs little; it's the punctuation that's Python.


class JSONDecodeError(ValueError):
    pass


_WS = ' \t\n\r'
_ESC = {'"': '"', '\\': '\\', '/': '/', 'b': '\b', 'f': '\f', 'n': '\n', 'r': '\r', 't': '\t'}
_NUM = '-+0123456789.eE'


def _utf8(cp):
    if cp < 0x80:
        return chr(cp)
    if cp < 0x800:
        return chr(0xC0 | (cp >> 6)) + chr(0x80 | (cp & 0x3F))
    if cp < 0x10000:
        return chr(0xE0 | (cp >> 12)) + chr(0x80 | ((cp >> 6) & 0x3F)) + chr(0x80 | (cp & 0x3F))
    return chr(0xF0 | (cp >> 18)) + chr(0x80 | ((cp >> 12) & 0x3F)) + chr(0x80 | ((cp >> 6) & 0x3F)) + chr(0x80 | (cp & 0x3F))


def _bad(what, i):
    raise JSONDecodeError(what + ': char ' + str(i))


def _skip(s, i):
    n = len(s)
    while i < n and s[i] in _WS:
        i += 1
    return i


def _string(s, i):
    # s[i] is the opening quote.
    out = []
    i += 1
    while True:
        q = s.find('"', i)
        if q < 0:
            _bad('Unterminated string', i)
        b = s.find('\\', i, q)
        if b < 0:
            out.append(s[i:q])
            return ''.join(out), q + 1
        out.append(s[i:b])
        c = s[b + 1:b + 2]
        if c == 'u':
            try:
                cp = int(s[b + 2:b + 6], 16)
            except ValueError:
                _bad('Invalid \\uXXXX escape', b)
            i = b + 6
            if 0xD800 <= cp < 0xDC00 and s[i:i + 2] == '\\u':
                try:
                    lo = int(s[i + 2:i + 6], 16)
                except ValueError:
                    lo = 0
                if 0xDC00 <= lo < 0xE000:
                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00)
                    i += 6
            out.append(_utf8(cp))
        elif c in _ESC:
            out.append(_ESC[c])
            i = b + 2
        else:
            _bad('Invalid \\escape', b)
        # The quote found may have been escaped: look again from here.


def _value(s, i):
    i = _skip(s, i)
    c = s[i:i + 1]
    if c == '"':
        return _string(s, i)
    if c == '{':
        d = {}
        i = _skip(s, i + 1)
        if s[i:i + 1] == '}':
            return d, i + 1
        while True:
            i = _skip(s, i)
            if s[i:i + 1] != '"':
                _bad('Expecting property name enclosed in double quotes', i)
            k, i = _string(s, i)
            i = _skip(s, i)
            if s[i:i + 1] != ':':
                _bad("Expecting ':' delimiter", i)
            v, i = _value(s, i + 1)
            d[k] = v
            i = _skip(s, i)
            c = s[i:i + 1]
            if c == '}':
                return d, i + 1
            if c != ',':
                _bad("Expecting ',' delimiter", i)
            i += 1
    if c == '[':
        a = []
        i = _skip(s, i + 1)
        if s[i:i + 1] == ']':
            return a, i + 1
        while True:
            v, i = _value(s, i)
            a.append(v)
            i = _skip(s, i)
            c = s[i:i + 1]
            if c == ']':
                return a, i + 1
            if c != ',':
                _bad("Expecting ',' delimiter", i)
            i += 1
    if s.startswith('true', i):
        return True, i + 4
    if s.startswith('false', i):
        return False, i + 5
    if s.startswith('null', i):
        return None, i + 4
    j = i
    n = len(s)
    while j < n and s[j] in _NUM:
        j += 1
    if j == i:
        _bad('Expecting value', i)
    t = s[i:j]
    if '.' in t or 'e' in t or 'E' in t:
        return t, j
    try:
        return int(t), j
    except ValueError:
        _bad('Expecting value', i)


def loads(s):
    """The value the JSON text s (a str or bytearray) holds."""
    if not isinstance(s, str):
        s = ''.join([chr(b) for b in s])
    v, i = _value(s, 0)
    i = _skip(s, i)
    if i != len(s):
        _bad('Extra data', i)
    return v


def _quote(s):
    s = s.replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n').replace('\r', '\\r').replace('\t', '\\t')
    for c in s:
        if ord(c) < 32:
            out = []
            for d in s:
                out.append('\\u00' + '0123456789abcdef'[ord(d) >> 4] + '0123456789abcdef'[ord(d) & 15] if ord(d) < 32 else d)
            return '"' + ''.join(out) + '"'
    return '"' + s + '"'


def _dump(o, out):
    if o is None:
        out.append('null')
    elif o is True:
        out.append('true')
    elif o is False:
        out.append('false')
    elif isinstance(o, int):
        out.append(str(o))
    elif isinstance(o, str):
        out.append(_quote(o))
    elif isinstance(o, (list, tuple)):
        out.append('[')
        first = True
        for v in o:
            if not first:
                out.append(', ')
            first = False
            _dump(v, out)
        out.append(']')
    elif isinstance(o, dict):
        out.append('{')
        first = True
        for k in o:
            if not first:
                out.append(', ')
            first = False
            if isinstance(k, str):
                out.append(_quote(k))
            elif k is True or k is False or k is None or isinstance(k, int):
                out.append('"' + ('true' if k is True else 'false' if k is False else 'null' if k is None else str(k)) + '"')
            else:
                raise TypeError('keys must be str, int, bool or None, not ' + type(k).__name__)
            out.append(': ')
            _dump(o[k], out)
        out.append('}')
    else:
        raise TypeError('Object of type ' + type(o).__name__ + ' is not JSON serializable')


def dumps(obj):
    """obj as JSON text (CPython's default separators)."""
    out = []
    _dump(obj, out)
    return ''.join(out)

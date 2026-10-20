"""json: JSON to and from Threadsnake values (a CPython subset)."""
# loads and dumps. Strings are bytes here: a \uXXXX escape (surrogate pairs
# too) becomes its UTF-8 bytes, and dumps writes non-ASCII bytes as they are
# (CPython escapes them). There are no floats: a number with a fraction or
# an exponent loads as its text, a str. loads splits the text at its quotes
# (native), then one loop walks the tokens: long strings cost little, and
# each token is seen once.


class JSONDecodeError(ValueError):
    pass


_WS = ' \t\n\r'
_ESC = {'"': '"', '\\': '\\', '/': '/', 'b': '\b', 'f': '\f', 'n': '\n', 'r': '\r', 't': '\t'}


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


def _unescape(t, parts, k):
    # A string's contents with a backslash in them (the quotes are gone).
    out = []
    i = 0
    while True:
        b = t.find('\\', i)
        if b < 0:
            out.append(t[i:])
            return ''.join(out)
        out.append(t[i:b])
        c = t[b + 1:b + 2]
        if c == 'u':
            try:
                cp = int(t[b + 2:b + 6], 16)
            except ValueError:
                _bad('Invalid \\uXXXX escape', _at(parts, k, b))
            i = b + 6
            if 0xD800 <= cp < 0xDC00 and t[i:i + 2] == '\\u':
                try:
                    lo = int(t[i + 2:i + 6], 16)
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
            _bad('Invalid \\escape', _at(parts, k, b))


# What the parser expects next: a value (<= _VAL_END), a key (>= _KEY).
_VAL, _VAL_END, _NEXT, _COLON, _DONE, _KEY, _KEY_END = 0, 1, 2, 3, 4, 5, 6
_STOP = ',]} \t\n\r'


def _at(parts, k, i):
    # Where piece k's character i is in the text (for an error).
    return sum([len(parts[j]) + 1 for j in range(k)]) + i


def _fail(parts, k, i, want):
    if want == _DONE:
        what = 'Extra data'
    elif want == _NEXT:
        what = "Expecting ',' delimiter"
    elif want == _COLON:
        what = "Expecting ':' delimiter"
    elif want >= _KEY:
        what = 'Expecting property name enclosed in double quotes'
    else:
        what = 'Expecting value'
    _bad(what, _at(parts, k, i))


def loads(s):
    """The value the JSON text s (a str or bytearray) holds."""
    if not isinstance(s, str):
        s = ''.join([chr(b) for b in s])
    # Split at the quotes (native). An escaped quote isn't one: first a \\
    # pair becomes \x01\x01, then \" becomes \x02\x02 (raw control characters
    # can't be in JSON text, and the lengths stay, so positions do too).
    bs = '\\' in s
    if bs:
        parts = s.replace('\\\\', '\x01\x01').replace('\\"', '\x02\x02').split('"')
    else:
        parts = s.split('"')
    n = len(parts)
    if n % 2 == 0:
        _bad('Unterminated string', len(s))
    # One loop, a stack of open containers. Natives (split, find, in,
    # slices) do the scanning; Python sees each token once. The pieces come
    # in pairs: what's between strings, then a string.
    stack = []
    top = None
    inlist = False
    key = None
    root = None
    want = _VAL
    k = 0
    while True:
        seg = parts[k]
        if seg:
            i = 0
            m = len(seg)
            while i < m:
                c = seg[i]
                if c == ',':
                    if want != _NEXT:
                        _fail(parts, k, i, _VAL)
                    want = _VAL if inlist else _KEY
                    i += 1
                    continue
                if c == ':':
                    if want != _COLON:
                        _fail(parts, k, i, want)
                    want = _VAL
                    i += 1
                    continue
                if c == '{' or c == '[':
                    if want > _VAL_END:
                        _fail(parts, k, i, want)
                    stack.append((top, inlist, key))
                    if c == '{':
                        top = {}
                        inlist = False
                        want = _KEY_END
                    else:
                        top = []
                        inlist = True
                        want = _VAL_END
                    i += 1
                    continue
                if c == '}' or c == ']':
                    if top is None or (c == ']') != inlist or not (want == _NEXT or want == (_VAL_END if inlist else _KEY_END)):
                        _fail(parts, k, i, _VAL if want == _NEXT else want)
                    v = top
                    top, inlist, key = stack.pop()
                    i += 1
                elif c in _WS:
                    i += 1
                    continue
                elif want > _VAL_END:
                    _fail(parts, k, i, want)
                else:
                    j = i + 1
                    while j < m and seg[j] not in _STOP:
                        j += 1
                    t = seg[i:j]
                    if t == 'true':
                        v = True
                    elif t == 'false':
                        v = False
                    elif t == 'null':
                        v = None
                    elif '.' in t or 'e' in t or 'E' in t:
                        v = t
                    else:
                        try:
                            v = int(t)
                        except ValueError:
                            _fail(parts, k, i, _VAL)
                    i = j
                # A value is complete: v.
                if inlist:
                    top.append(v)
                    want = _NEXT
                elif top is None:
                    root = v
                    want = _DONE
                else:
                    top[key] = v
                    want = _NEXT
        k += 1
        if k == n:
            break
        v = parts[k]
        if bs:
            if '\x01' in v or '\x02' in v:
                v = v.replace('\x01\x01', '\\\\').replace('\x02\x02', '\\"')
            if '\\' in v:
                v = _unescape(v, parts, k)
        if want >= _KEY:
            key = v
            want = _COLON
        elif want > _VAL_END:
            _fail(parts, k - 1, len(parts[k - 1]), want)
        elif inlist:
            top.append(v)
            want = _NEXT
        elif top is None:
            root = v
            want = _DONE
        else:
            top[key] = v
            want = _NEXT
        k += 1
    if want != _DONE:
        _bad('Expecting value', len(s))
    return root


def _quote(s):
    s = s.replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n').replace('\r', '\\r').replace('\t', '\\t')
    for c in s:
        if ord(c) < 32:
            out = []
            for d in s:
                out.append('\\u00' + '0123456789abcdef'[ord(d) >> 4] + '0123456789abcdef'[ord(d) & 15] if ord(d) < 32 else d)
            return '"' + ''.join(out) + '"'
    return '"' + s + '"'


def _key(k):
    if isinstance(k, str):
        return _quote(k)
    if k is True:
        return '"true"'
    if k is False:
        return '"false"'
    if k is None:
        return '"null"'
    if isinstance(k, int):
        return '"' + str(k) + '"'
    raise TypeError('keys must be str, int, bool or None, not ' + type(k).__name__)


def _dump(o):
    # Each container joins its own items once, so no list is much longer
    # than its container and one big str is made, not three. The collector
    # doesn't move objects: after churn, a long list or str wants one free
    # piece that size (deviations, "Memory is the IIgs's").
    if o is None:
        return 'null'
    if o is True:
        return 'true'
    if o is False:
        return 'false'
    if isinstance(o, int):
        return str(o)
    if isinstance(o, str):
        return _quote(o)
    if isinstance(o, (list, tuple)):
        parts = ['[']
        for v in o:
            if len(parts) > 1:
                parts.append(', ')
            parts.append(_dump(v))
        parts.append(']')
        return ''.join(parts)
    if isinstance(o, dict):
        parts = ['{']
        for k in o:
            if len(parts) > 1:
                parts.append(', ')
            parts.append(_key(k) + ': ' + _dump(o[k]))
        parts.append('}')
        return ''.join(parts)
    raise TypeError('Object of type ' + type(o).__name__ + ' is not JSON serializable')


def dumps(obj):
    """obj as JSON text (CPython's default separators)."""
    return _dump(obj)

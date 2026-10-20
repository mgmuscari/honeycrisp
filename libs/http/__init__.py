"""http: HTTPS requests from Threadsnake through the modem (get, post)."""
# Each request is one fetch-mode call (ATDT https://host): on the desktop the
# modem's own client makes it, on the web the page's fetch, so the same
# program runs on both. Responses are capped at 65,000 bytes (a str's most).
#
# Credentials (mailbox #L10, #L11): an agent attached to the machine is
# shown the screen and each global's repr, so a password typed at >>> or
# kept in a plain str goes to its model. Type it into getpass(), which
# doesn't echo it and returns a Secret, and keep a login's token inside a
# Session; their reprs hide what they hold. Never write one to a disk.
import socket as _socket
import json as _json

# A str holds at most about 64 KB here (deviations), so a response (its
# head included) is cut off there; the modem's own cap is 1 MB.
MAX_RESPONSE = 65000


class HTTPError(OSError):
    pass


class Secret:
    """A value kept out of reprs: an app password, a token."""

    def __init__(self, value):
        self._value = value

    def __repr__(self):
        return '<secret>'

    def __str__(self):
        return self.__repr__()

    def reveal(self):
        return self._value


def getpass(prompt='Password: '):
    """CPython's getpass: read a line from the keyboard without echoing it.
    Returns a Secret, never a plain str."""
    print(prompt, end='')
    got = []
    while True:
        k = peek(0xC000)
        if k < 128:
            continue
        poke(0xC010, 0)
        k = k & 127
        if k == 13:
            break
        if k == 8 or k == 127:
            if got:
                got.pop()
        elif k >= 32:
            got.append(chr(k))
    print('')
    return Secret(''.join(got))


def _reveal(v):
    return v.reveal() if isinstance(v, Secret) else v


def ascii(b):
    """b (UTF-8) for the text screen: curly quotes, dashes, an ellipsis, a
    no-break space and a bullet as ASCII; each other non-ASCII char '?'.
    About a second a kilobyte: use it on what you print, not a whole body."""
    return _ascii(b)


# Typographic punctuation, as UTF-8, and its ASCII look-alike.
_LOOKALIKE = (('\xe2\x80\x98', "'"), ('\xe2\x80\x99', "'"), ('\xe2\x80\x9c', '"'), ('\xe2\x80\x9d', '"'),
              ('\xe2\x80\x93', '-'), ('\xe2\x80\x94', '-'), ('\xe2\x80\xa6', '...'), ('\xc2\xa0', ' '),
              ('\xe2\x80\xa2', '*'))


def _ascii(b):
    # UTF-8 to the text screen's ASCII: typographic punctuation as its
    # look-alike (native replaces), then each other non-ASCII character '?'.
    if '\xe2' in b or '\xc2' in b:
        for u, a in _LOOKALIKE:
            b = b.replace(u, a)
    out = []
    i = 0
    n = len(b)
    while i < n:
        j = i
        while j < n and ord(b[j]) < 128:
            j += 1
        out.append(b[i:j])
        if j >= n:
            break
        out.append('?')
        j += 1
        while j < n and 128 <= ord(b[j]) < 192:
            j += 1
        i = j
    return ''.join(out)


class Response:
    """status (int), reason, headers (a dict, names lower case), content (the
    body's bytes, a str), text (non-ASCII as '?'), json(), url."""

    def __init__(self, status, reason, headers, content, url):
        self.status = status
        self.reason = reason
        self.headers = headers
        self.content = content
        self.url = url
        self._text = None

    def __repr__(self):
        return '<Response ' + str(self.status) + '>'

    @property
    def text(self):
        # Made on first use, then kept: it's about a second a kilobyte.
        if self._text is None:
            self._text = _ascii(self.content)
        return self._text

    @property
    def ok(self):
        return 200 <= self.status < 300

    def json(self):
        return _json.loads(self.content)


def _split(url):
    if not url.startswith('https://'):
        raise ValueError('http: https:// URLs only, not ' + url)
    rest = url[8:]
    k = rest.find('/')
    auth, path = (rest, '/') if k < 0 else (rest[:k], rest[k:])
    port = 443
    if ':' in auth:
        auth, p = auth.split(':', 1)
        port = int(p)
    return auth, port, path


def request(method, url, data=None, json=None, headers=None, timeout=60):
    """One request, its Response. data: a str or bytearray body; json: a
    value sent as JSON. Header values may be Secrets."""
    host, port, path = _split(url)
    body = ''
    hdrs = [('Accept', '*/*'), ('User-Agent', 'Honeycrisp (Apple IIgs)')]
    if json is not None:
        body = _json.dumps(json)
        hdrs.append(('Content-Type', 'application/json'))
    elif data is not None:
        body = data if isinstance(data, str) else ''.join([chr(b) for b in data])
    if headers:
        for k in headers:
            hdrs.append((k, _reveal(headers[k])))
    lines = [method + ' ' + path + ' HTTP/1.1']
    for k, v in hdrs:
        lines.append(k + ': ' + str(v))
    if body or method in ('POST', 'PUT', 'PATCH'):
        lines.append('Content-Length: ' + str(len(body)))
    req = '\r\n'.join(lines) + '\r\n\r\n' + body
    s = _socket.socket()
    s.settimeout(timeout)
    s._dial((host, port), 'https://')
    try:
        s.sendall(req)
        parts = []
        total = 0
        while True:
            x = s.recv(256)
            if not x:
                break
            parts.append(x)
            total += len(x)
            if total > MAX_RESPONSE:
                raise HTTPError('the response is over 65,000 bytes, more than a str holds here')
    finally:
        s.close()
    got = ''.join(parts)
    if not got.startswith('HTTP/'):
        # The modem said NO CARRIER: ATI's LAST line says why (on the web,
        # the browser's refusal; on the desktop, what went wrong).
        raise HTTPError(_socket._reason())
    head, _, rest = got.partition('\r\n\r\n')
    first = head.split('\r\n')
    st = first[0].split(' ', 2)
    hd = {}
    for line in first[1:]:
        k, _, v = line.partition(':')
        hd[k.strip().lower()] = v.strip()
    n = int(hd.get('content-length', str(len(rest))))
    return Response(int(st[1]), st[2] if len(st) > 2 else '', hd, rest[:n], hd.get('x-honeycrisp-final-url', url))


def get(url, headers=None, timeout=60):
    """GET url: a Response."""
    return request('GET', url, headers=headers, timeout=timeout)


def post(url, data=None, json=None, headers=None, timeout=60):
    """POST url with data (a str or bytearray) or json (a value): a Response."""
    return request('POST', url, data=data, json=json, headers=headers, timeout=timeout)


class Session:
    """Requests to one service with headers it adds (a token among them,
    kept hidden): get(path), post(path, data=None, json=None)."""

    def __init__(self, base, headers=None):
        self.base = base.rstrip('/')
        self._headers = headers or {}

    def __repr__(self):
        return '<Session ' + self.base + ', credentials hidden>'

    def _h(self, extra):
        h = dict(self._headers)
        if extra:
            for k in extra:
                h[k] = extra[k]
        return h

    def get(self, path, headers=None, timeout=60):
        return get(self.base + path, headers=self._h(headers), timeout=timeout)

    def post(self, path, data=None, json=None, headers=None, timeout=60):
        return post(self.base + path, data=data, json=json, headers=self._h(headers), timeout=timeout)


def login(service, identifier, password):
    """Log in to an AT Protocol service (Bluesky: https://bsky.social) with an
    app password (a Secret, from getpass): a Session that sends its token,
    hidden. The password and the token are never in a plain variable."""
    r = post(service.rstrip('/') + '/xrpc/com.atproto.server.createSession', json={'identifier': identifier, 'password': _reveal(password)})
    if r.status != 200:
        raise HTTPError('login refused: ' + str(r.status) + ' ' + r.text[:120])
    tok = r.json()['accessJwt']
    r = None
    return Session(service, {'Authorization': Secret('Bearer ' + tok)})

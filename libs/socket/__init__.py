"""socket: TCP from the IIgs, a CPython subset over the modem port."""
# The modem (Honeycrisp's, on the SCC's channel A) does the dialling and,
# for ssl, the TLS: this drives it with Hayes AT commands through
# iigs.serial(data, n, ticks), and reads its line through peek/poke of
# channel A's command register ($C039). One connection at a time: one modem.
#
# Deviations (docs/threadsnake-deviations.md): recv returns a str (a str is
# bytes here); timeouts are whole seconds; a second open socket's connect
# is OSError [Errno 16] (socket.hangup() frees a line a dead program held).
import iigs

AF_INET = 2
SOCK_STREAM = 1
SHUT_RD = 0
SHUT_WR = 1
SHUT_RDWR = 2
error = OSError
timeout = TimeoutError


class ConnectionRefusedError(OSError):
    pass


class BrokenPipeError(OSError):
    pass


_CMD = 0xC039
_owner = None
_said = []
_RESULTS = ('OK', 'CONNECT', 'NO CARRIER', 'ERROR', 'BUSY', 'NO ANSWER')


def _wr(reg, v):
    poke(_CMD, reg)
    poke(_CMD, v)


def _setup():
    # Channel A as the modem wants it: x16 clock, 8 bits, 1 stop bit,
    # 57,600 baud from the 3.6864 MHz crystal (TC 0), no interrupts, DTR and
    # RTS up; and RR0 live: no status sources, and the latch a carrier
    # change left (WR15's reset value watches DCD) let go (WR0's Reset
    # Ext/Status, twice, as the Z8530 manual asks).
    for reg, v in ((1, 0), (15, 0), (4, 0x44), (3, 0xC1), (11, 0x50), (12, 0), (13, 0), (14, 0x01)):
        _wr(reg, v)
    poke(_CMD, 0x10)
    poke(_CMD, 0x10)
    _dtr(True)


def _dtr(on):
    _wr(5, 0xEA if on else 0x6A)


def _carrier():
    return peek(_CMD) & 8 != 0


def _result(wait):
    # The modem's next result line, waiting up to `wait` frames; other lines
    # (an echo, ATI's text) are kept in _said.
    global _said
    _said = []
    text = ''
    t0 = iigs.ticks()
    while iigs.ticks() - t0 < wait:
        text = text + iigs.serial('', 64, 30)
        while '\r\n' in text:
            line, text = text.split('\r\n', 1)
            for r in _RESULTS:
                if line.startswith(r):
                    return line, text
            if line:
                _said.append(line)
    return None, text


def _at(cmd, wait=120):
    iigs.serial('AT' + cmd + '\r', 0, 0)
    return _result(wait)


def _reason():
    _at('I')
    for line in _said:
        if line.startswith('LAST: '):
            return line[6:]
    return 'no reason given'


def hangup():
    """Hang the modem up, whoever holds it (a program that died with a socket open)."""
    global _owner
    if _owner is not None:
        _owner._closed = True
        _owner = None
    _dtr(False)
    _result(30)
    _at('H')
    _dtr(True)


class socket:
    """A TCP socket (AF_INET, SOCK_STREAM) on the modem."""

    def __init__(self, family=AF_INET, type=SOCK_STREAM, proto=0):
        if family != AF_INET or type != SOCK_STREAM:
            raise OSError('[Errno 97] only AF_INET, SOCK_STREAM')
        self._timeout = None
        self._buf = ''
        self._closed = False
        self._up = False
        self._eof = False
        self._host = None

    def settimeout(self, value):
        if value is not None and value < 0:
            raise ValueError('Timeout value out of range')
        self._timeout = value

    def gettimeout(self):
        return self._timeout

    def setblocking(self, flag):
        self._timeout = None if flag else 0

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def connect(self, address):
        self._dial(address, '')

    def _dial(self, address, scheme):
        global _owner
        if self._closed:
            raise OSError('[Errno 9] Bad file descriptor')
        if _carrier():
            # A call is up. Another open socket's: busy. No live owner (the
            # program that made it is gone, or closed it badly): stale, so
            # it's hung up here (mailbox #3, modem-reviewer).
            if _owner is not None and _owner is not self and not _owner._closed:
                raise OSError('[Errno 16] the modem is busy: one connection at a time (socket.hangup() frees it)')
            hangup()
        host, port = address
        _setup()
        r, rest = _at('Z', 60)
        if r is None:
            raise OSError('[Errno 19] no modem: turn it on (the launcher\'s Network, the page\'s Modem)')
        wait = 30 if self._timeout is None else max(1, min(self._timeout, 255))
        _at('E0V1Q0&D1S2=128S7=' + str(wait))
        _owner = self
        r, rest = _at('DT' + scheme + host + ':' + str(port), wait * 60 + 120)
        if r is not None and r.startswith('CONNECT'):
            self._up = True
            self._host = host
            self._buf = rest
            return
        _owner = None
        if r == 'BUSY':
            raise ConnectionRefusedError('[Errno 111] Connection refused')
        if r == 'NO ANSWER' or r is None:
            raise TimeoutError('timed out')
        if r == 'ERROR':
            raise OSError('[Errno 22] bad address: ' + host + ':' + str(port))
        raise OSError(_reason())

    def _check(self):
        if self._closed:
            raise OSError('[Errno 9] Bad file descriptor')
        if not self._up:
            raise OSError('[Errno 57] Socket is not connected')

    def sendall(self, data):
        self._check()
        if not _carrier():
            raise BrokenPipeError('[Errno 32] Broken pipe')
        iigs.serial(data, 0, 0)

    def send(self, data):
        self.sendall(data)
        return len(data)

    def recv(self, bufsize):
        self._check()
        if bufsize < 0:
            raise ValueError('negative buffersize in recv')
        if not self._eof and not _carrier():
            self._buf = self._ended(self._buf)
        if self._buf:
            out = self._buf[:bufsize]
            self._buf = self._buf[bufsize:]
            return out
        if self._eof or bufsize == 0:
            return ''
        if self._timeout is None:
            left = -1
        else:
            left = self._timeout * 60
        while True:
            if left < 0:
                wait = 600
            else:
                wait = min(left, 32767)
            got = iigs.serial('', bufsize, wait)
            if got:
                if not _carrier():
                    self._buf = self._ended(got)
                    return self.recv(bufsize)
                return got
            if not _carrier():
                return self._ended('')
            if left >= 0:
                left = left - wait
                if left <= 0:
                    raise TimeoutError('timed out')

    def _ended(self, got):
        # The far end hung up: what's left, less the modem's NO CARRIER.
        while True:
            more = iigs.serial('', 256, 10)
            if not more:
                break
            got = got + more
        self._eof = True
        end = '\r\nNO CARRIER\r\n'
        if got.endswith(end):
            got = got[:-len(end)]
        return got

    def _starttls(self, host, verify):
        # ssl's wrap_socket: command mode (DTR down, &D1), AT+TLS, back online.
        # Nothing from before the TLS boundary may come out after it (#L6):
        # bytes pending here (buffered, or arriving as the line drops to
        # command mode) refuse the wrap, as CPython refuses to wrap a socket
        # with data pending, and the call is hung up.
        global _owner
        self._check()
        _dtr(False)
        r, rest = _result(60)
        pending = self._buf or rest or _said
        self._buf = ''
        _dtr(True)
        if pending:
            _at('H')
            self._up = False
            self._closed = True
            _owner = None
            return 'plaintext arrived before the TLS handshake: refused'
        r, rest = _at('+TLS=' + host + ('' if verify else ',0'), 60 * 60)
        if r is not None and r.startswith('CONNECT'):
            self._buf = rest
            return
        self._up = False
        self._closed = True
        _owner = None
        return _reason() if r is not None else 'TLS handshake timed out'

    def shutdown(self, how):
        self._check()

    def close(self):
        global _owner
        if self._closed:
            return
        self._closed = True
        if _owner is self:
            _owner = None
            if _carrier():
                _dtr(False)
                _result(60)
                _at('H')
            _dtr(True)

    def fileno(self):
        return -1 if self._closed else 3


def create_connection(address, timeout=None, source_address=None):
    """Connect to (host, port) and return the socket."""
    s = socket()
    s.settimeout(timeout)
    s.connect(address)
    return s

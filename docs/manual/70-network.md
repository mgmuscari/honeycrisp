# Networking

Reaching the internet from Threadsnake through the modem: http, json, socket and ssl.

---

## Contents {#contents}

Threadsnake reaches the network through the machine's modem. Four libraries on the library disk do the work: `http` and `json` for web APIs, `socket` and `ssl` for anything else.

### Getting ready
- [What you need](#need)
- [When the modem is off](#modem-off)
- [Desktop and web](#desktop-web)

### http
- [Getting a page](#http-get) · [The response](#response)
- [Text on the screen](#ascii)
- [Sending data](#http-post) · [Headers and other methods](#headers)
- [Limits](#http-limits)
- [On the web: CORS](#cors)

### Passwords and tokens
- [What an agent can see](#credentials)
- [getpass and login](#login) · [Session and Secret](#session)

### json
- [Reading JSON](#json-loads) · [Writing JSON](#json-dumps)

### socket and ssl
- [A connection](#socket) · [Sockets in detail](#socket-details)
- [TLS with ssl](#ssl) · [Under the hood](#serial)
- [The demos](#demos)

---

## What you need {#need}

Two things:

1. **The modem, turned on.** It's off until you turn it on: in the launcher, the **Network** row; on the web, **Machine › Modem…**; from the command line, `--modem`. See [the modem](20-machine) for setting it up and what it lets programs reach.
2. **The library disk** in a drive. It's the deck library's disk (volume `DECK`), and it holds `socket`, `ssl`, `json` and `http` too:
   - in the launcher, check **Library disk in drive 2**;
   - on the web, put **deck** from the disk library in a drive;
   - from a shell, make one with `honeycrisp-disk --deck lib.po`.

Then:

```python
import http
```

Each library has a card on the disk: `/DECK/http/CARD.txt`, `/DECK/json/CARD.txt`, `/DECK/socket/CARD.txt`.

Next: [When the modem is off](#modem-off)

---

## When the modem is off {#modem-off}

With the modem off, every call fails at once:

```text
>>> r = http.get('https://example.com/')
OSError: [Errno 19] no modem: turn it on (the launcher's Network, the page's Modem)
```

`socket` says the same. Turn the modem on, then try again.

Without the library disk, `import http` is a `ModuleNotFoundError`.

Next: [Desktop and web](#desktop-web)

---

## Desktop and web {#desktop-web}

The same program runs on both, but the requests travel differently.

| | Desktop | Web |
|---|---|---|
| `http` | the modem's own HTTPS client | the page's `fetch` |
| `socket`, `ssl` | the modem dials directly | through `honeycrisp-relay`, which you run |
| TLS | done by Honeycrisp | done by Honeycrisp, in the page |

On the web:
- `http` needs no relay, but the site must allow web pages to call it (**CORS**). See [On the web: CORS](#cors).
- `socket` needs the relay running beside your browser, and its token pasted into Machine › Modem…. See [the modem](20-machine).

Every call is logged with where it went: on the desktop in the machine's log, on the web in **Modem Log**.

Next: [Getting a page](#http-get)

---

## Getting a page {#http-get}

`http.get(url)` makes one HTTPS request and returns a response:

```python
import http
r = http.get('https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor=bsky.app')
r.status
p = r.json()
print(http.ascii(p['displayName']), p['followersCount'])
```

URLs must start with `https://`. Plain `http://` is a `ValueError`.

The call returns when the whole answer is in.

`timeout=` sets the wait in whole seconds; the default is 60.

Next: [The response](#response)

---

## The response {#response}

A response has:

| | |
|---|---|
| `r.status` | the status, an int (200) |
| `r.reason` | its text (`OK`) |
| `r.ok` | True for 200-299 |
| `r.headers` | a dict, names in lower case |
| `r.content` | the body, as it came (UTF-8 bytes in a str) |
| `r.text` | the body for the text screen; see [Text on the screen](#ascii) |
| `r.json()` | the body read as JSON |
| `r.url` | where the request ended, after redirects |

For example, `r.headers['content-type']` is the body's type.

Redirects are followed, at most five.

Next: [Text on the screen](#ascii)

---

## Text on the screen {#ascii}

Threadsnake's strings are bytes, and the screen shows only ASCII. Web text is UTF-8.

`r.text` and `http.ascii(s)` turn UTF-8 into something readable:
- curly quotes become `'` and `"`;
- en and em dashes become `-`;
- `…` becomes `...`, a no-break space a space, `•` a `*`;
- every other non-ASCII character becomes `?`.

They take about **a second a kilobyte**. So for a big JSON answer, don't print `r.text`: use `r.json()`, then `http.ascii()` only the strings you print.

```python
import http
print(http.ascii('caf\xc3\xa9 \xe2\x80\x94 ok'))
```

prints `caf? - ok`.

Next: [Sending data](#http-post)

---

## Sending data {#http-post}

`http.post(url, json=value)` sends a value as JSON:

```python
import http
r = http.post('https://example.com/api', json={'name': 'Apple IIgs', 'year': 1986})
```

The `Content-Type: application/json` header goes with it.

To send text or bytes of your own, use `data=` and say what it is:

```python
import http
r = http.post('https://example.com/api', data='hello', headers={'Content-Type': 'text/plain'})
```

`data` can be a str or a bytearray.

Next: [Headers and other methods](#headers)

---

## Headers and other methods {#headers}

`headers=` adds headers to any request:

```python
import http
r = http.get('https://example.com/', headers={'Accept-Language': 'en'})
```

Every request also sends `Accept: */*` and `User-Agent: Honeycrisp (Apple IIgs)`.

For PUT, PATCH, DELETE and the rest, use `http.request`:

```python
import http
r = http.request('DELETE', 'https://example.com/thing/1')
```

It takes the same `data`, `json`, `headers` and `timeout` as `post`.

Some headers are dropped by the modem and logged: those a web page may not set (Cookie, Host, Origin and the like). A header value can be a `Secret`; see [Session and Secret](#session).

Next: [Limits](#http-limits)

---

## Limits {#http-limits}

- **One request a call.** Each `get` or `post` opens, asks, reads and hangs up.
- **Answers up to 65,000 bytes**, headers included: a str's most. A longer answer is an `http.HTTPError`. Ask APIs for less, for example `limit=5`.
- **Bodies you send** up to 64 KB.
- **HTTPS only.**
- **One connection at a time**, since there's one modem.
- **Slow to read:** Threadsnake takes the answer in 256 bytes at a time, in Python.

`http.HTTPError` is an `OSError`. Its message says what went wrong, from the modem's own reason when the call failed.

Next: [On the web: CORS](#cors)

---

## On the web: CORS {#cors}

On the web, the browser makes each `http` request, and it asks the site first whether a web page may read the answer. Sites that serve public APIs often allow it (Bluesky's do). Many others don't.

When the browser refuses, `http` raises `HTTPError` with the reason the browser gives: that it refused or couldn't reach the site (CORS, network or certificate; it doesn't say which).

> Note: CORS withholds the **answer**, not the request. A plain GET, or a POST with a text body, still reaches the server, which may act on it. So a refused POST may still have happened.

Also on the web:
- requests carry no cookies, no referrer and no cache;
- the Refuse list sees only the first host, since the browser follows redirects itself;
- a host with a pinned certificate refuses `https://` calls.

The desktop has none of these limits.

Next: [What an agent can see](#credentials)

---

## What an agent can see {#credentials}

When a [Pythia](80-pythia) agent is attached, its model is shown **the screen and the repr of every global**. So:

- a password you type at `>>>` is on the screen, and goes to the model;
- a token kept in a plain str variable goes to the model;
- a password written to a disk can be read back by anyone with the disk.

**Never type a password as a literal at `>>>`.** Use `http.getpass()`, which doesn't echo it, and keep logins in a `Session`. Their reprs hide what they hold.

An agent's own code can still use or reveal a credential if it chooses to: it has full control of the machine. If that matters, detach the agent before you log in. It can't type into `getpass`, but what you type into `input()` shows on the text screen, which it reads. Don't use `input()` for a secret.

Next: [getpass and login](#login)

---

## getpass and login {#login}

`http.getpass(prompt)` reads a line from the keyboard without showing it, and returns a `Secret`, never a plain str:

```python
import http
pw = http.getpass('App password: ')
```

It reads the real keyboard only, so an agent can't type into it.

`http.login(service, handle, password)` logs in to an AT Protocol service such as Bluesky, and returns a `Session` that sends the login's token, hidden:

```python
import http
s = http.login('https://bsky.social', 'you.bsky.social', pw)
r = s.get('/xrpc/app.bsky.feed.getTimeline?limit=5')
```

Use an **app password** from your Bluesky settings, not your main one. A refused login is an `HTTPError` with the status.

Next: [Session and Secret](#session)

---

## Session and Secret {#session}

A `Session` holds a base URL and headers, and adds them to each request. Its paths are relative to the base:

```python
import http
key = http.getpass('API key: ')
```

Type the key and Return, then:

```python
import http
s = http.Session('https://example.com/api', {'Authorization': key})
r = s.get('/items')
```

- `s.get(path, headers=None, timeout=60)` and `s.post(path, data=None, json=None, headers=None, timeout=60)`.
- Its repr is `<Session https://example.com/api, credentials hidden>`.

A `Secret` wraps a value. Its repr and `str()` are `<secret>`. A header value that is a `Secret` is sent as its value. `x.reveal()` gives the value back; anything that calls it can show it.

```python
import http
http.Secret('hunter2')
```

shows `<secret>`.

Next: [Reading JSON](#json-loads)

---

## Reading JSON {#json-loads}

```python
import json
d = json.loads('{"name": "IIgs", "ram": [256, 1024], "ok": true, "x": null}')
d['ram'][1]
```

`json.loads` gives dicts, lists, strs, ints, `True`, `False` and `None`, as CPython's does, except:

- **No floats.** A number with a fraction or an exponent, like `1.5` or `2e3`, loads as its text: the str `'1.5'`.
- **Strings are bytes.** `é` escapes become UTF-8 bytes (`'\xc3\xa9'`), surrogate pairs too.

Bad JSON raises `json.JSONDecodeError`, a `ValueError`, with where it went wrong:

```python
import json
json.loads('{"a": }')
```

Next: [Writing JSON](#json-dumps)

---

## Writing JSON {#json-dumps}

```python
import json
json.dumps({'a': [1, True, None], 'b': 'hi'})
```

gives `'{"a": [1, true, null], "b": "hi"}'`, spaced as CPython's.

- `dumps` takes only the object: no `indent`, `sort_keys` or `separators`.
- Non-ASCII bytes are written as they are, not escaped as `\u` (CPython escapes them).
- Keys must be str, int, bool or None. Other values are a `TypeError`.

Strings are scanned natively, but the rest is Python running on a 2.8 MHz machine. Keep documents to a few KB.

Next: [A connection](#socket)

---

## A connection {#socket}

`socket` and `ssl` follow CPython's, for one TCP connection at a time. This fetches a page over verified TLS:

```python
import socket, ssl
s = socket.create_connection(('example.com', 443), timeout=30)
s = ssl.create_default_context().wrap_socket(s, server_hostname='example.com')
s.sendall('GET / HTTP/1.0\r\nHost: example.com\r\n\r\n')
print(s.recv(256))
s.close()
```

`connect` takes a host name; the modem looks it up.

A `with` block closes the socket for you:

```python
import socket
with socket.create_connection(('example.com', 80)) as s:
    s.sendall('HEAD / HTTP/1.0\r\n\r\n')
    print(s.recv(256))

```

Next: [Sockets in detail](#socket-details)

---

## Sockets in detail {#socket-details}

Where they differ from CPython:

- `recv(n)` returns a **str** (strs are bytes here), at most 256 bytes a call. `''` means the other end has closed.
- `sendall` and `send` take a str or a bytearray.
- **Timeouts are whole seconds.** `settimeout(None)` waits for ever.
- **One connection at a time.** A second socket's `connect` is `OSError [Errno 16]`. If a program died holding the line, `socket.hangup()` frees it.
- Only TCP, dialling out: no `bind`, `listen`, `accept`, UDP or `makefile`.

Errors: `socket.ConnectionRefusedError` (an `OSError`; not a builtin here), `TimeoutError` (also `socket.timeout`), and `OSError`. Their text carries `[Errno N]`, but there's no `errno` attribute.

Next: [TLS with ssl](#ssl)

---

## TLS with ssl {#ssl}

`ssl.create_default_context()` checks the server's certificate and its name. `wrap_socket` upgrades the socket **in place** and returns the same one; Honeycrisp does the TLS handshake, not Threadsnake.

To skip the check, for a test server:

```python
import ssl
ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE
```

The machine logs every unchecked connection.

A bad certificate is `ssl.SSLCertVerificationError`; other TLS failures are `ssl.SSLError`. Both are `OSError`s.

Bytes that arrive before the handshake are refused: wrap a socket before reading from it.

To trust one self-signed server for good, pin its certificate in the modem's settings; see [the modem](20-machine).

Next: [Under the hood](#serial)

---

## Under the hood {#serial}

The libraries are plain Python on the disk. They drive a Hayes modem on the modem port with AT commands, through one built-in:

`iigs.serial(data, n, ticks)` sends `data`, then returns up to `n` bytes, waiting up to `ticks` frames (60 a second) for the first.

The modem's "phone number" is a host and port:

- `ATDT host:port` dials plain TCP;
- `ATDT tls://host:port` dials with TLS;
- `ATDT https://host` makes one HTTP request (what `http` uses).

You can talk to it yourself, for a telnet BBS for example. The full command list is in `docs/modem.md` in the source.

Next: [The demos](#demos)

---

## The demos {#demos}

Two demos are in the [Disk Library](10-desktop#library):

- **`https.py`**, on the **Examples** disk, fetches example.com over verified TLS, using `socket` and `ssl`, and shows the status, a few headers, the page's title and its size.
- **`bsky.py`**, the **Bluesky** disk, shows Bluesky's own profile and its five latest posts, from the public API with no login, using `http`. It takes about half a minute.

Put that disk in drive 1 and the deck disk (it also carries `socket`, `ssl`, `http` and `json`) in drive 2, turn the modem on, then type `import https` or `import bsky`.

Back to [Contents](#contents)

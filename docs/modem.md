# The modem

Honeycrisp has a Hayes modem on the IIgs's modem port (SCC channel A). The
"phone number" is a host and port, and the modem dials it over TCP. With it,
a Threadsnake program can use `socket` and `ssl`. HTTPS works: the modem
does the TLS for the guest. It's dial-out only, and it's **off unless you
turn it on** (design: `docs/design/honeycrisp-modem.md`).

## Turning it on

- **Desktop:** in the launcher, the machine's **Network** row has
  "Modem on the modem port". From the command line, use `honeycrisp --modem`.
  Every call is logged to the machine's log (stderr): where it went (the
  address it reached), how it went, and the bytes each way.
- **Web:** **Machine › Modem…**. The switch is for this visit only and is
  never saved. TCP goes through your own relay (below). The same window
  lists this visit's calls, takes a "Refuse" list (as the desktop's),
  and pins a certificate for a host. The page checks the destination
  before it opens anything (audit F3); a `ws(s)://` name the browser
  resolves is noted in the log, since where it points can't be checked.

What an enabled modem means: programs on the machine, an agent's included,
can reach anything the computer can: **this computer, your LAN and your
tailnet**, as well as the internet (Maddy's call, mailbox #L1/#L2). The
protection is that the modem is off by default and every call is logged
with the address it reached. To keep some places out, list them:
`--modem-deny ip[/prefix][:port],…` (the launcher's "Refuse"; the page's
"Refuse" in Machine › Modem…), e.g. `100.64.0.0/10` for the tailnet. The
list is checked on the resolved address, so an entry is an address, not a
name: to keep the modem off this computer, list both `127.0.0.1` and `::1`
(`localhost` resolves to `::1` on most systems).

## From Threadsnake: socket and ssl

Put the library disk in drive 2. In the launcher that's "Library disk in
drive 2". Anywhere else, use `honeycrisp-disk --deck lib.po`. It holds `deck`,
`socket` and `ssl`, and the card `/DECK/socket/CARD.txt` lists the calls.

```python
import socket, ssl
s = socket.create_connection(('example.com', 443), timeout=30)
s = ssl.create_default_context().wrap_socket(s, server_hostname='example.com')
s.sendall('GET / HTTP/1.0\r\nHost: example.com\r\n\r\n')
print(s.recv(256))
s.close()
```

These differ from CPython (`docs/threadsnake-deviations.md`, "socket and ssl"):
- `recv` returns a `str` (Threadsnake's bytes), at most 256 bytes a call.
- Timeouts are whole seconds.
- One connection at a time. `socket.hangup()` frees a line that a dead
  program held.
- `wrap_socket` upgrades the socket in place.

Underneath is one ROM native, `iigs.serial(data, n, ticks)`. It sends
`data`, then returns up to n bytes, waiting up to `ticks` frames for the
first.

**The demo:** `honeycrisp-disk examples/modem_demo net.po`. Put net.po in
drive 1 and the library disk in drive 2, turn the modem on, then type
`import https`. It fetches example.com over verified TLS and shows the
status, a few headers, the title and the size.

## HTTPS without a relay: fetch mode, json and http

`ATDT https://host[:port]` is one HTTP request a call, on the desktop and
on the web alike. The guest writes one HTTP/1.1 request and gets back
`HTTP/1.1 <status> <reason>`, the headers, a Content-Length and the body,
then NO CARRIER.

- **Executors.** On the web the page's `fetch` makes the request, so no
  relay is needed. It sends no cookies, no referrer and no cache, and the
  site must allow web pages (CORS); Bluesky's APIs do. On the desktop the
  modem's own HTTP/1.1 client makes it over verified TLS.
- **What the modem changes.**
  - Headers a page may not set (Cookie, Host, Origin and the rest) are
    dropped and logged.
  - Bodies are capped: 64 KB up, 1 MB down (and Threadsnake's `http`
    holds 65,000 bytes, a str's most).
  - Redirects are followed (at most 5), and `X-Honeycrisp-Final-URL` says
    where they ended.
  - Each call is logged with its method, path and status.
- **On the web:**
  - The deny list sees only the first host, since the browser follows
    redirects itself (the final URL is logged).
  - A refusal is NO CARRIER, and ATI gives the reason "the browser
    refused or couldn't reach it (CORS, network or certificate; it
    doesn't say which)". `http` raises it as an `HTTPError`.
  - **CORS withholds the answer, not the request.** A simple request
    (GET, or POST with a plain-text body) reaches the server even when
    the browser then refuses the page the answer, so a refused POST may
    still have taken effect. Only a request that needs a preflight
    (custom headers, a JSON body) is stopped before it's sent.
  - A pinned host refuses `https://`, because the browser can't use the
    pin.

From Threadsnake, the library disk's `json` and `http` do this for you
(cards: `/DECK/json/CARD.txt`, `/DECK/http/CARD.txt`):

```python
import http
r = http.get('https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor=bsky.app')
p = r.json()
print(http.ascii(p['displayName']), p['followersCount'])
```

- `r.text` is the body for the ASCII screen: curly quotes, dashes, an
  ellipsis, a no-break space and a bullet become their ASCII look-alikes,
  and every other non-ASCII character is `?`. `r.content` keeps the
  bytes. Both `.text` and `http.ascii` take about a second a kilobyte, so `json()` a big body and
  convert only what you print.
- **Credentials.** An attached agent's model is shown the screen and every
  global's repr. Type a password into `http.getpass()`, which doesn't echo
  it and returns a `Secret`, and keep the login in the `Session`
  `http.login` returns. The agent's code can still use either, so
  detach it before logging in if that matters.

**The demo:** `examples/modem_demo/bsky.py`. On the same disk as
`https.py`, type `import bsky` to see Bluesky's own profile and its five
latest posts, from the public API with no login. It takes about half a
minute.

## AT commands

| Command | Does |
|---|---|
| `ATDT host[:port]` | Dial over TCP (port 23 by default). `ATD"host:port"` and `ATDP` work too. Spaces and quotes are dropped. |
| `ATDT https://host[:port]` | Fetch mode: one HTTP request a call, desktop and web (above). |
| `ATDT tls://host[:port]` | Dial with TLS done by Honeycrisp (port 443 by default). `,0` after it skips the certificate check for this call, and the log says so. |
| `ATDT wss://…` | (web) A WebSocket service, directly. |
| `AT+TLS=host[,0]` | Upgrade the call that's up, from command mode. CONNECT once it's secured; otherwise NO CARRIER and a hang-up. Plaintext that arrived before the upgrade is discarded, never delivered after it. |
| `ATH`, `ATO`, `+++` | Hang up, back online, and the guarded escape (S12 guard time; S2 > 127 turns it off). |
| `ATZ`, `AT&F` | Defaults. |
| `ATE`, `ATV`, `ATQ` | Echo, verbose or numeric results, quiet. |
| `ATI` | Identity, plus `LAST:` with the reason the last call failed (`certificate: …`, `TLS: …`, refused, no route). |
| `ATS0`–`ATS12` | `ATSn=v`, `ATSn?`. S7 is the carrier wait in seconds. |
| `AT&C`, `AT&D0`–`3` | DCD follows carrier; what DTR dropping does (&D2: hang up; &D1: command mode with the call up). |
| `ATNET1` | The telnet filter (as tcpser has it), for telnet BBSes. |

Results are OK, CONNECT n (the SCC's rate), NO CARRIER, ERROR, BUSY
(refused) and NO ANSWER (S7 ran out). `ATA` is ERROR, because the modem only
dials out. A machine reset hangs the modem up from the host, whatever &D
says.

## TLS

The modem does the handshake: natively on the desktop (rustls with ring),
and inside the WASM on the web (rustls with rustls-rustcrypto,
=0.0.2-alpha, a known risk for the /audit). Certificates are checked
against the webpki roots. A pinned host (`--modem-pin host=cert.pem`, for a
self-signed server) trusts exactly that certificate for that name and
nothing else. The plaintext exists only between the guest and Honeycrisp:
the network, and on the web the relay, carry ciphertext for a TLS call.
Plain `ATDT host:port` calls are plaintext to everything on the way.

## The web relay

Pages can't open TCP, so on the web the modem dials through
**honeycrisp-relay**, a small WebSocket-to-TCP pipe run beside the browser.

- **Start it:** the launcher's **Web relay** panel (Start, Copy token, Stop),
  or `honeycrisp-relay`. It listens on `ws://127.0.0.1:6502`, the page's
  default; another relay URL is typed for the visit and never saved.
- **The token:** made at first run and kept owner-only beside the launcher's
  settings. Paste it into Machine › Modem… at each visit: the page holds it
  in memory and never stores it (the published origin hosts other pages,
  and browser storage is origin-wide; audit F4). The page sends it in its
  first message, never in a URL, and it never enters the emulator's core.
  `honeycrisp-relay --print-token` prints it.
- **Chrome asks first.** A public page (the published one) may reach this
  computer only with your permission (local network access). **Test Relay**
  makes the request from a click, so the prompt can appear. The page then
  tells apart "the browser blocks this page", "no relay running" and "the
  relay refused the token".
- **Anywhere but localhost** needs `--cert`/`--key` (it then serves `wss://`)
  and an `--allow host:port,…` list, or it won't start. Other flags:
  `--origin URL`, `--deny LIST` (as `--modem-deny`), `--max-conns N`.

## Tests

- Rust, all localhost: `cargo test --release --lib modem relay` and
  `cargo test --release --test threadsnake_socket` and `--test
  threadsnake_http`. The socket and json tests each include a CPython
  oracle: one program on python3 and on the machine. The http tests run
  the shipped Bluesky demo against a localhost server.
- The page: `node --test web/tests/` (with `RELAY=` the relay binary).
- The browser end to end: build first (`scripts/build-web.sh`, plus
  `cargo build --release --bin honeycrisp-relay --bin honeycrisp-disk`), then
  run `node scripts/web-modem-e2e.mjs`, which uses localhost servers only. Its
  `--live` mode runs the demo against example.com instead.
  `node scripts/web-fetch-e2e.mjs` checks fetch mode in the page against
  localhost servers: no cookie, no referrer, a CORS refusal (which
  still reaches the server) and `http`'s error carrying the reason. Its `--live`
  mode runs the Bluesky demo.

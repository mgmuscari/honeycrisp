# Honeycrisp modem: Hayes AT, TCP, PPP and a socket API

**Status:** DRAFT, for Maddy's review · **Weight:** Hard (network-facing:
an inbound port, a relay, guest code with network access) · **Test
command:** per-unit pins plus the global lints (Maddy's rule), gate.sh at
part boundaries, then `/audit` on the relay, guest TLS and the PPP
NAT.

## Situation

Maddy, 2026-10-19: "supporting a hayes modem protocol for tcp/ip over a
driver bridge in honeycrisp? for both desktop and web." Her decisions:
modem and PPP together; the web reaches TCP through a small relay that is
part of Honeycrisp itself; Threadsnake gets a CPython `socket` subset; and
"the relay will need to handle TLS" (Part 2b).

What exists:
- **The serial chip.** `src/scc.rs`, the Z8530 SCC behind both DIN-8
  ports: register protocol, interrupts, baud-rate generator, loopback,
  and host-side `tx` and `rx` queues ("printer/modem stand-in").
- **The missing modem lines.** DCD and CTS are held high, and DTR and RTS
  (WR5) are ignored, so nothing yet can show carrier or hang up on DTR.
- **The model to follow.** The Pythia card's split: one core in the
  `honeycrisp` lib, a desktop backend with threads (`http.rs`), and a web
  backend driven by the page (`link.rs`, where JS does the I/O and the
  wasm side exchanges bytes through queues).

## Proposal

### Part 1. A Hayes modem on the modem port (core, both platforms)

`src/modem.rs`, attached to SCC channel A (the modem port), between the
SCC's `tx`/`rx` and a transport.

- **Command mode:**
  - **Calls:** `AT` and `A/`; `ATDT`/`ATDP host:port`, also
    `ATD"host:port"`; `ATH` and `ATO` (`ATA`, answering, is a later unit).
  - **Setup:** `ATZ`, `AT&F`; E0/E1 (echo), V0/V1 (verbose), Q0/Q1 (quiet);
    `ATI` (an identity line).
  - **S-registers:** 0 (auto-answer rings), 1 (ring count), 2 (the escape
    character), 7 (carrier wait), 12 (guard time).
  - **Result codes:** OK, CONNECT n (n is the SCC's baud), RING,
    NO CARRIER, ERROR, NO ANSWER, BUSY (refused).
- **Online mode:** bytes pass through, paced at the SCC's configured baud.
  The guarded `+++` escape goes to command mode. DTR dropping hangs up
  (`&D2`).
- **The SCC gains real modem lines:** DCD follows carrier, CTS
  follows flow control, and DTR and RTS are read from WR5. The ext/status
  interrupts fire on the changes, as the datasheet says.
- **Telnet:** an optional IAC filter (`ATNET1`, as tcpser does) for telnet
  BBSes. Off by default.
- **Special numbers:** `ATDT PPP` (or a configured number, default `1`)
  connects to the built-in PPP server (Part 3), not a TCP host.

### Part 2. Transports, and the relay

```rust
trait Transport {
    fn dial(&mut self, host: &str, port: u16);   // async; completes as Event::Connected or Failed
    fn send(&mut self, b: &[u8]);
    fn poll(&mut self) -> Option<Event>;         // Data, Connected, Closed
    fn close(&mut self);
}
```

- **Desktop:** `std::net` TCP on a worker thread, as `http.rs` does.
- **Web:** the page opens a WebSocket to the relay and carries bytes
  through queues on the wasm side, as `link.rs` does. `ATDT wss://…` also
  dials a WebSocket service directly, with no relay.
- **The relay, `honeycrisp-relay`** (a new binary; the desktop launcher
  can start it). It is deliberately a dumb byte pipe: no TLS for guest
  traffic, which happens in the WASM (Part 2b). So it sees ciphertext for
  TLS dials, and raw TCP only for plain dials and PPP flows.
  - a WebSocket-to-TCP bridge, one TCP connection per socket;
  - it binds **127.0.0.1** by default, and every connection must present
    a **token** (generated at first run, shown in the launcher, pasted
    into the web page's settings);
  - a non-localhost bind requires a **host:port allowlist**, and the
    relay refuses to start without one.
  - An HTTPS page may open `ws://127.0.0.1` (browsers treat localhost as
    trustworthy), so the published page can use the user's own relay.
    There is no public relay and no default remote URL.

### Part 2b. TLS

There are two jobs:
- **The relay's own endpoint, `wss://`:**
  - The relay serves TLS with a configured certificate and key (rustls),
    or plain `ws://` only on 127.0.0.1.
  - Any non-localhost bind requires TLS. An HTTPS page can only reach a
    remote relay over `wss://`, and the token must never cross a network
    in the clear.
- **TLS for the guest's connections (offload), in Honeycrisp itself:**
  - A 65816 can't do a modern TLS handshake in useful time, so Honeycrisp
    does it for the guest, in the emulator: natively on the desktop, and
    **inside the WASM on the web** (Maddy, 2026-10-19: "why can't we have
    a relay in the WASM application"). Browsers forbid raw TCP from pages,
    so some byte pipe outside the browser is unavoidable. But with TLS in
    the WASM, that pipe forwards only ciphertext and never sees a guest's
    plaintext, wherever it runs.
  - Certificates are verified with rustls (the webpki roots, plus an
    optional per-host pinned certificate for self-signed servers). The web
    build uses a pure-Rust crypto provider that compiles to
    wasm32-unknown-unknown.
  - **Dialing:** `ATDT tls://host:port` (or a `&T1` mode before ATD).
    From Python, an `ssl` subset: `ssl.create_default_context()` and
    `ctx.wrap_socket(sock, server_hostname=…)`. The modem is asked to
    upgrade the open connection in place, so CPython code works
    unchanged.
  - **Results:** a verification failure is a result code (`NO CARRIER`,
    plus an `ATI`-readable reason) and `ssl.SSLCertVerificationError` in
    Python.
  - **Turning off verification** (`CERT_NONE`) is per call and logged in
    the audit.
  - **The trust boundary, said plainly:** the plaintext exists only
    between the IIgs and its own host (or the user's own relay).
- **PPP flows stay raw TCP.** Marinetti apps get no TLS from the host,
  because that would mean intercepting their traffic, which this design
  doesn't do. A GS/OS app wanting TLS does its own.

### Part 3. PPP, so the IIgs's own TCP/IP works

`ATDT PPP` connects the modem to a host-side PPP server, giving GS/OS's
Marinetti, or any PPP client, a real IP link.

- **PPP:** HDLC-like framing with byte stuffing and FCS-16; LCP; IPCP
  (the peer gets 10.0.2.15, the gateway is 10.0.2.2, DNS 10.0.2.3, as
  slirp does); PAP accepting any credentials. No CHAP and no compression
  in the first version (LCP rejects them).
- **NAT:** a user-mode IP stack, the `smoltcp` crate, on the host side.
  TCP flows from the guest become host TCP connections through the same
  Transport (desktop sockets, or the web's relay). DNS (UDP 53 to
  10.0.2.3) is answered by the host: the desktop resolves it, and the web
  asks the relay, which gains a small resolve message. Other UDP and ICMP
  are dropped in the first version (ping answered locally, if cheap).
- **Marinetti is deferred** (Maddy): PPP to the standard now; whether
  Marinetti's modem link layer speaks PPP or SLIP is checked later, and
  SLIP framing is added then if needed.

### Part 4. `socket` in Threadsnake

A CPython subset, so agents' and users' code works and the oracle can
check it against CPython (with the oracle's CPython side talking to a
local echo server through real sockets):
- `socket.socket()` (AF_INET, SOCK_STREAM only), `connect`,
  `create_connection((host, port), timeout=None)`, `send`, `sendall`,
  `recv(n)`, `settimeout`, `close`, the context-manager protocol; and
  `socket.timeout`, `ConnectionRefusedError` and `OSError`, as CPython has
  them.
- **Where it lives: a pure-Python library on disk, not ROM.** ROM is
  tight (2026-10-19, after 0.2.7: ~415 B free in $FD, ~827 B in $FE,
  ~4.5 KB in $FF:D993-EFFF; check `bank_report` and the RAM-map lint). So `socket.py` and `ssl.py` ship as a library disk
  (and in the agent reference). The ROM gains only small natives:
  `iigs.serial_write(data)`, `iigs.serial_read(n, timeout_ticks)` and
  `iigs.serial_lines()` (DCD, CTS), on the SCC's modem channel, with
  polling and Ctrl-C, ~400 bytes. The library does the AT dialogue in
  Python: dial, wait for CONNECT, then data mode, `+++` and ATH to close. One
  connection at a time, since there's one modem: a second connect raises
  OSError (Errno 16, busy), a deviation line.
- `recv` and `connect` poll (Ctrl-C and the frame clock, as other long
  natives do), and honour timeouts by ticks.
- The agent reference gains a line. The modem is off unless the machine
  enables it, and `socket` then raises OSError naming that.

## Consequences

- **Network access is a capability jump.** Guest programs, an agent's code
  included, can reach the network when the modem is on. So:
  - the modem is **off by default**, enabled per machine (launcher, web
    settings);
  - dial-out only in this version: no listener, no ATA/S0 answering
    (decision 3; a later unit behind its own switch);
  - the audit log records every dial and PPP flow;
  - KILL hangs up.
- **The relay is network-facing, so /audit:**
  - token checks;
  - the allowlist;
  - binding;
  - resource limits (connections, buffer sizes);
  - malformed WebSocket frames;
  - the PPP parser fed hostile frames.
- **ROM:** only the serial natives (~400 bytes). `socket` and `ssl` are a
  disk library, so they cost no ROM and can be updated without a ROM
  change.
- **Dependencies:** `smoltcp`, a WebSocket crate for the relay
  (`tungstenite`), `rustls` with `webpki-roots` for both TLS jobs. All
  pure Rust and self-hostable, with no services. The web build's guest TLS
  happens in the WASM (Part 2b); the relay only ever carries ciphertext
  for TLS dials.
- **TLS is a security surface:** the /audit adds certificate
  verification, the pinning path, CERT_NONE's logging, and the relay's
  wss configuration.

## Verification

- **AT conformance:** a table-driven test of commands and results; the
  `+++` guard time; DTR hang-up; DCD and CTS seen by the guest through the
  SCC, with ext/status interrupts.
- **Desktop end to end:** a local echo server; a guest terminal program
  (or Threadsnake) dials, round-trips data at the configured baud, and
  hangs up.
- **Web end to end:** headless Chrome (muted) with the relay on
  localhost: dial, echo, hang up; a wrong token is refused; the allowlist
  enforced.
- **PPP:** LCP, IPCP and PAP handshake tests against recorded client
  frames. A TCP flow from a scripted PPP client through smoltcp to the
  echo server. Hostile frames (bad FCS, oversize, truncated) fail closed.
- **socket:** oracle cases run on CPython and on the machine against the
  same echo server.
- **Marinetti (Maddy's GS/OS disk):** connect, then a telnet or HTTP
  fetch.
- **Real hardware:** the SCC modem lines with a real modem or a WiModem232
  on her IIgs, if she has one.

## Units

1. **U1:** the SCC modem lines (DTR, RTS, DCD, CTS; ext/status
   interrupts).
2. **U2:** the AT command layer and result codes, with a loopback
   transport.
3. **U3:** the desktop TCP transport (dial only) and the launcher switch.
4. **U4:** `honeycrisp-relay` (the token, the localhost bind, the
   allowlist, wss with a configured certificate) and the web transport
   and settings.
4b. **U4b:** TLS offload (`ATDT tls://`, the upgrade in place,
    verification, pinning), desktop and relay.
5. **U5:** PPP framing, LCP, IPCP and PAP.
6. **U6:** the NAT: smoltcp, TCP flows, DNS.
7. **U7:** Threadsnake `socket`, and the `ssl` subset over U4b.
8. **U8:** the reference, the docs and a demo (a telnet-BBS session from
   Threadsnake; Marinetti if a disk is available).
9. **/audit** on U4 (the relay), U4b (TLS), U5 and U6 (PPP and NAT).

## Decisions (Maddy, 2026-10-19)

1. **The relay:** a dumb WebSocket-to-TCP pipe shipped with Honeycrisp
   (localhost by default; elsewhere only with TLS, a token and an
   allowlist). Guest TLS happens inside Honeycrisp: natively on the
   desktop, in the WASM on the web.
2. **Marinetti:** skipped for now. PPP is built to the standard (RFC 1661,
   1662, 1332, 1334 PAP) and tested with a scripted client; Marinetti is
   checked later.
3. **Dial-out only** in the first version. Answering (ATA, S0) is a later
   unit, behind its own switch.

## Decisions (Maddy, 2026-10-19, second round)

4. **Web reach.** The page reaches `wss://` services directly. Plain TCP
   goes through `honeycrisp-relay`, run by the user (shipped with the
   desktop app, localhost). There is no hosted relay. The modem, TLS and
   PPP logic all run in the WASM; only the WebSocket-to-TCP pipe sits
   outside the browser, because pages can't open TCP.
5. **Two runs.**
   - **Run 1:** U1, U2, U3, U4, U4b, U7 and U8, then `/audit` on U4 and
     U4b.
   - **Run 2:** U5 and U6 (PPP and NAT), then their `/audit`.
6. **First demo: an HTTPS fetch** from Threadsnake with `socket` + `ssl`.
   It runs direct on the desktop, and on the web through the local relay.
   It's checked by eye on both before the run is called done.

**Run 1's stopping condition:**
- every unit is committed and gated;
- the demo has been checked by eye from the shipped path on the desktop
  and on the web;
- the audit's HIGH and CRITICAL findings are fixed and verified.

## Built in run 1 (where it differs from the text above, and why)

- **One native, not three** (#L4): `iigs.serial(data, n, ticks)` in
  `rom/threadsnake/serial.s`, at $FF:E776 below the bridge. Two natives
  overflowed $FD's help table and $FF below $C100. DTR and the line's
  state are peek/poke of $C039 from Python.
  - ROM after U7: $FC 939, $FD 211, $FE 654, $FF 8,398 bytes free.
  - The figures in Part 4 were stale: #4 (modem-verifier) measured $FD 367
    and $FE 675, and $FF:D993-EFFF as two runs.
- **socket and ssl** are on the library disk beside deck (volume DECK).
  Threadsnake reads only 3.5" drive 2, and deck already has it.
  - Close and upgrade work by DTR: &D1 gives command mode with the call
    up, then ATH or AT+TLS. S2=128 keeps the escape off.
- **TLS is a Transport adapter**: `Tls<Tcp>` on the desktop, `Tls<Pipe>`
  in the WASM. `AT+TLS=host[,0]` upgrades in place, and `,0` is CERT_NONE
  for that call, logged.
  - Pins are an exact end-entity DER match scoped to the host name, set
    with `--modem-pin` (#6).
  - Plaintext that arrived before an upgrade is discarded (#9 R2).
- **The trust boundary**: the plaintext exists only between the guest and
  Honeycrisp. The relay carries ciphertext for TLS calls, and plaintext
  for plain ones.
- **Browsers**: treating localhost as trustworthy covers mixed content
  only.
  - Chrome blocks a public page from reaching the user's relay until the
    user allows local network access ("loopback-network"; #5, #6).
  - The page asks from a click (Test Relay) and names that case apart from
    "no relay".
  - The page's CSP gained `wss:` and `ws://` to localhost and 127.0.0.1.
- **The web's crypto** is rustls-rustcrypto =0.0.2-alpha (Maddy, #L3).
  - Verification parity with the desktop's ring is pinned natively.
  - The wasm grew from 6.16 to 8.03 MB.
  - It's a known risk, and the /audit covers it.
- **Destinations**: allow-all by default, with an optional deny list
  (Maddy, #L1/#L2; she approved the change in the implementer's session,
  where it had twice been refused as a security weakening). U3 had shipped
  deny-private. An enabled modem reaches this computer, the LAN and the
  tailnet; `--modem-deny` / "Refuse" / the relay's `--deny` keep places
  out, checked on the resolved address (and in the core, before the page
  dials, audit F3).
- **The log**: the modem keeps its own log, with each call's resolved
  address (#9 R1). The desktop writes it to stderr, and the web page lists
  the calls in Machine › Modem…. Mirroring calls into the Pythia card's
  audit is later work (#L2).

## Decisions (Maddy, 2026-10-19, third round): HTTPS on the web, without a relay

7. **There's no hosted relay** ("too much risk exposure"). The local relay
   stays as the power-user path for raw TCP.
8. **Fetch mode (U9)** is the web's zero-setup `https://`. Her goal: Bluesky.
   bsky.social and public.api.bsky.app send `Access-Control-Allow-Origin: *`,
   and a preflight for POST with `authorization,content-type` passes (checked
   2026-10-19), so reading, logging in and posting all work from the page.
   - **Dialing:** `ATDT https://host[:port]`. The guest writes one HTTP/1.1
     request (request line, headers, Content-Length body). On the **web**, the
     core parses it and the page calls `fetch` with `credentials: 'omit'`,
     `referrerPolicy: 'no-referrer'`, `redirect: 'follow'` and no cache. On
     the **desktop**, the same dial is a native tls:// call and the request
     goes out as written. Either way, the guest receives `HTTP/1.1 <status>
     <reason>`, the headers the browser exposes, a Content-Length and the
     body, then NO CARRIER. One request per call.
   - **Rules:**
     - HTTPS only;
     - the destination policy and the dial log apply (host, method, path
       without the query string, status);
     - forbidden request headers (Cookie, Host, Origin and the rest) are
       dropped and logged;
     - a size cap on the request and response bodies.
   - **A CORS refusal** comes back as `NO CARRIER` with the reason "the
     browser refused or couldn't reach it (CORS, network or certificate; it
     doesn't say which)" (`ATI` and the log say so, and `http` raises it),
     not as a hang. A page can't tell CORS from a network or certificate
     failure (#L10). CORS withholds the answer, not the request: a simple
     request reaches the server even when it's refused.
   - **Disk libraries:** `json` (loads/dumps, a CPython subset) and `http`
     (`get(url, headers)` and `post(url, data=None, json=None, headers)`
     returning a response with status, headers, text and json()). Each has a
     CARD.txt. They use https:// dials, so the same program runs on desktop
     and web.
   - **Agent reach (noted for Maddy):** with the modem on, code the agent
     writes can make HTTPS calls, Bluesky's included. It can post as Maddy
     only if it's given her app password. The card says credentials come from
     the user and never get written to a disk.
   - **Demo:** a public Bluesky profile and the latest posts from a feed,
     from Threadsnake, on desktop and web.

## Built in U9 (where it differs from decision 8, and why)

- **One HTTP mode, two executors** (#L10, reviewer #13). On both platforms
  the core does the parsing, the filter, the caps, the log and the answer
  the guest gets (`src/modem/https.rs`). Only the executor differs:
  - the web: the page's `fetch` (credentials omit, no referrer, CORS,
    redirects followed, no cache);
  - the desktop: a minimal HTTP/1.1 client over the native TLS. It sends
    identity encoding and Connection: close, de-chunks the body, and
    follows up to 5 redirects with the destination policy checked on
    each hop.
  The desktop does not pass the request through as written, as decision 8
  had it.
- **Honest answers.**
  - The reason phrase comes from a status table.
  - Content-Encoding and Transfer-Encoding are stripped, since the body is
    already decoded.
  - A redirect adds `X-Honeycrisp-Final-URL`.
  - The refusal's reason is "the browser refused or couldn't reach it
    (CORS, network or certificate; it doesn't say which)", since a page
    can't tell them apart; `http` raises it (verifier #22).
  - On the web, a pinned host refuses `https://`: the browser would check
    against its own roots, not the pin.
- **The web's deny list sees only the first host.** The browser follows
  redirects itself; the final URL is logged.
- **Credentials** (#L11, verifier #19, reviewer #14). `http.getpass`
  reads without echo and returns a `Secret`, and `Session` reprs hide the
  token. The pin types the password at the keyboard and checks the screen,
  the serial output and the globals' reprs. An attached agent's code can
  still use a credential; the card says to detach it first.
- **The carrier outlives the data** (a83b219). A remote close used to drop
  DCD while received bytes were still queued, which sent the socket
  library down its end-of-call path on every recv: 104 s for a 36 KB
  response. DCD now stays up until those bytes are delivered.
- **The UTF-8 rule costs time.** `.text` and `http.ascii` run in the
  interpreter at about a second a kilobyte. The demo converts only what
  it prints, and takes 33 s of machine time for a profile and five posts
  (a 40 KB feed).
- **Later, not this run: host-held credentials** (reviewer #14). The page
  or launcher would hold the account, as it holds the relay token and the
  model key, and the core would add `Authorization` to that host's
  https:// dials, so the guest never sees the credential. Bluesky's login
  returns its token in the body, so it needs host-side session handling.

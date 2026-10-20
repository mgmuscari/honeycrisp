# Audit: Honeycrisp modem, run 1 (relay, TLS offload, web modem)

2026-10-19. Audited at feature/modem 8c6f6e1; fixes verified at 671652a.
Agents: security-auditor (mdm-auditor), verifier (mdm-verifier) and
skeptical-client (mdm-client). The lead's rulings are #L8 and #L9 in the run
mailbox. Every PoC and output is under
/private/tmp/claude-501/ts-modem/audit-{auditor,verifier}/.

## Decision

Nothing HIGH or CRITICAL was found. There are four findings: three LOW, and
one LOW that amplifies an attack rather than starting one. All four were
fixed before the merge, and each fix was re-verified by running the original
PoC against 671652a. The design's central claim, that the relay never sees a
TLS dial's plaintext, was demonstrated with a control.

## Findings

| # | Finding | Severity | Verdict at 8c6f6e1 | Fix | Verified at 671652a |
|---|---|---|---|---|---|
| F1 | The relay's hello wait reset on every read. A client that sent only Pings after the upgrade held a thread and an fd indefinitely, before the token check and before max_conns. At RLIMIT_NOFILE=128, a legitimate probe was refused once. | LOW (MEDIUM only for a non-localhost wss bind, which isn't the deployment) | CONFIRMED: a fresh Pong at 36 s. The suspected CPU spin at EMFILE was REFUTED. | 1f3be5c: one 10 s deadline covering upgrade and hello, plus a cap of 16 sockets that haven't sent a hello. | FIXED: closed at 10.1 s, and the old PoCs get BrokenPipe. The cap refuses during a flood and recovers after the deadline. Residual by design: rolling transient refusals if someone re-floods. |
| F2 | The web's TLS (rustls-rustcrypto) accepted RSA-1024 chains that the desktop's ring refuses, and refused RSA keys over 4096 that ring accepts. This broke #L3's promise of the same failures on both. | LOW (a parity bug; no practical MITM) | CONFIRMED in both directions | 3f4f0c4: the web provider enforces RSA 2048-8192, and both directions are in the parity table. | FIXED: 1024 refused and 2048/4608 accepted, on both providers. |
| F3 | On the web, a guest's direct ws:// and wss:// dials skipped the destination policy (it lived only in tcp::connect) and logged no address. | LOW (moot under allow-all; it blocks if deny-private stands) | CONFIRMED by a unit test, and in Chrome: a guest reached a second loopback WS service and the relay was bypassed. | 32c0423: the core checks the policy before Pipe::dial, browser-resolved names are logged, and the web gets "Also allow". | FIXED: NO CARRIER with "is loopback: not allowed" and zero upgrades at the echo server. |
| F4 | The token kept with "Remember" (localStorage) could be read by another page on the shared origin (esoterica.ontologi.social also serves Bodhgaia, which has a service worker, plus Termavision and complaint, none with a CSP, plus the CF beacon), and that page shares Chrome's LNA grant. It then drives the relay, which under allow-all reaches the LAN and the tailnet. | LOW: an amplifier. It needs script in a first-party co-tenant, and no XSS in any of them was shown. The client's view was MEDIUM if the origin is co-hosted, which it is. | CONFIRMED: other.html read the token and the echo server heard it. | 6437b02: the token is never stored, and an old key is purged on load (Maddy's call, rather than a new origin). cb5c767: the relay URL isn't stored either, so co-hosted code can't redirect a typed token. Website: `frame-ancestors 'none'` and `X-Frame-Options: DENY` on /artifacts/honeycrisp/* (ontologi-website b6f71fb, merged with the modem release). | FIXED: the co-hosted page gets {"token":null}, with no echo and no relay connection. |

**The trust boundary (not a finding; the property holds).** On a web tls://
dial, a recording proxy on the relay's destination side saw a TLS record
stream (first byte 0x16), and the guest's canary was absent in both
directions. The TLS server saw it after decryption. A plain tcp:// control
put its canary on the wire, which proves the capture works. It's kept as a
fast Rust test on both providers, and as scripts/web-tls-boundary-e2e.mjs in
the release checklist.

## What held (by reading the code and running probes)

- The token is sent only in the page's first-frame hello, compared in
  constant time, and never kept in the wasm, a URL or a log.
- The Origin check is exact: look-alike hosts and DNS rebinding get 403.
- The plain bind is loopback only; v4-mapped addresses and [::] fail closed.
- tungstenite caps frames and the handshake at 64 KB.
- Pins are exact DER, scoped to a host, and never trust anchors.
- AT+TLS and wrap_socket empty every buffer before the TLS boundary (a48384a,
  d8998f4).
- CERT_NONE is per call and logged; signatures are still checked.
- The page has no HTML sinks.
- The wasm gets its randomness from getrandom js.
- RUSTSEC-2023-0071 (Marvin) doesn't apply: the client only verifies.

## Not examined

- The internals of the rustcrypto primitives (AEAD and ECDSA correctness,
  side channels) beyond the RSA size limits. That's the accepted alpha risk.
- Firefox and Safari: their LNA behaviour and the F1 timing there.
- Two F4 hypotheses: scripting Honeycrisp from a same-origin iframe (now
  refused by the frame-ancestors header) and rewriting the relay URL (closed
  by cb5c767). Neither was demonstrated.
- The launcher UI, ROM serial.s, and the socket/ssl libraries beyond the
  injection paths.
- A sustained-denial version of F1.
- Out of scope: the destination default (allow-all, pending Maddy's
  approval) and PPP/NAT (run 2).

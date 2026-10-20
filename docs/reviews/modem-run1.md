# Review: the modem, run 1 (plus fetch mode)

2026-10-19 to 2026-10-20. Design: docs/design/honeycrisp-modem.md (three
Decisions sections). Audit: docs/audits/modem-run1.md. Team: modem-impl,
modem-verifier and modem-reviewer, plus the audit trio. The run mailbox stays
outside the repo (it holds private host names).

## What shipped (in 0.2.8)

- **The serial chip's modem lines and a Hayes AT modem.** Dial-out only.
  Every reset hangs up from the host. The dial log records resolved
  addresses and how each TLS call was trusted.
- **The desktop TCP transport.** Destinations are allow-all by default
  (Maddy, approved in the implementer's session), with an optional Refuse
  list.
- **honeycrisp-relay.**
  - A token in the first message, compared in constant time.
  - An Origin check and a loopback-only bind by default.
  - A hard pre-hello deadline and a cap on waiting connections.
- **The web modem.** Per visit; the token and the relay address are never
  stored; it tells "no relay", "Chrome permission" and "wrong token" apart.
- **TLS done for the guest.** ring on the desktop, rustls-rustcrypto (alpha,
  Maddy's accepted risk) in the WASM. Exact-DER host pins on both. The relay
  sees only ciphertext for TLS calls, proven with a control.
- **Fetch mode.** `https://` is one core HTTP mode: the browser's fetch on
  the web (no cookies, no referrer), a native client on the desktop. That
  makes Bluesky reachable from the web with no relay.
- **Threadsnake libraries.** `iigs.serial`, plus the socket, ssl, json and
  http libraries on disk, with getpass/Secret/login keeping credentials off
  the screen and out of reprs.
- **The ROM layout guard.** The assembler refuses overlapping or
  bank-crossing bytes, and bank_report shows the room at each bank's end.

## Review findings that changed what shipped

- **The dial log and KILL belonged to the Pythia card** (#1), so the modem
  core now owns its log and its hang-up.
- **Every reset closes the transport, whatever &D says** (#8).
- **STARTTLS plaintext injection, found three times, one layer each:**
  - the modem's held bytes (#9, a48384a);
  - the socket library's buffer (#10, d8998f4);
  - the rule kept since: an upgrade empties every buffer before the TLS
    boundary.
- **The dial log lacked addresses** (#9 R1), and on the web it was only a
  four-second flash.
- **Web pins were missing** (#11): there was no verified wasm handshake to
  test.
- **The log didn't say a call was pinned** (#12), so trust is now Roots |
  Pin | Unchecked, and session resumption is off.
- **Fetch mode wasn't one mode** (#13): desktop raw TLS couldn't match the
  web's normalized responses. The same review found credentials typed at
  >>> reach the model (Q6), which led to getpass and Secret.
- **The desktop redirect forwarded Authorization across origins** (#15).

## What the verifier caught that the tests missed

- **The page's own CSP blocked every relay socket.** Node's WebSocket has no
  CSP, so the Node tests passed.
- **A ROM bank overflow** ($FD ran 4 bytes into $FE's signature). bank_report
  counted mid-bank gaps, not room at the end.
- **The http library dropped the honest refusal reason.**
- **Chrome's Local Network Access blocks a public page** from reaching
  loopback until the user grants it.

## Process

- **Implementer drift.** U3 shipped deny-private against Maddy's allow-all
  ruling; the implementer hadn't re-read the mailbox. The classifier then
  refused the flip twice, and it landed only when Maddy approved it in that
  session.
- **The lead swept another agent's work into a commit.** A `commit -a` in
  the shared worktree mislabelled the allow-all flip as a design commit
  (da72d00). The lead now commits named paths only.
- **The run-1 "done" report was premature.** Four ruled items were missing
  until the lead read the branch rather than the summary.

## Open (later work)

- **A native json** (a ROM-space call): the real 38 KB feed parses in about
  15 s in pure Python.
- **Heap fragmentation.** The non-moving collector can't fit big lists after
  churn, so a large-object region or compaction is a design-scale change.
- **Host-held credentials,** so the guest never sees a token.
- **Headless desktop runs about 30× real time,** so guest timeouts can fire
  on slow networks.
- **PPP and NAT are run 2.**

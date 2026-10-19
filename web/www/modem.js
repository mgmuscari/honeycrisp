// The modem on the page (docs/design/honeycrisp-modem.md, U4): the core
// (wasm) runs the modem; this does its I/O. Each dial the core asks for
// becomes a WebSocket: to the visitor's own relay (honeycrisp-relay, run
// beside the browser) for a TCP host, or straight to a ws(s):// service.
//
// The relay's token: held here, in memory, for this tab; "Remember on this
// device" stores it in localStorage under its own name. It goes only in the
// relay's hello (never a URL), and never into the core, the log or a
// message. Turning the modem on is never saved: it's off at every visit.

export const RELAY_STORE = "honeycrisp.modem.relay";
export const TOKEN_STORE = "honeycrisp.modem.token";
export const DEFAULT_RELAY = "ws://127.0.0.1:6502";

const LOCAL = new Set(["localhost", "127.0.0.1", "[::1]"]);

/** Why a relay URL can't be used, or null: wss:// anywhere, ws:// to this
 *  computer only (the token would otherwise cross a network in the clear). */
export function relayProblem(url) {
  let u;
  try { u = new URL(String(url).trim()); } catch { return "That isn't a URL: use one like ws://127.0.0.1:6502."; }
  if (u.username || u.password || u.search) return "Leave names, passwords and queries out: the token goes in its own field.";
  if (u.protocol === "wss:") return null;
  if (u.protocol === "ws:" && LOCAL.has(u.hostname)) return null;
  return "Use wss://, or ws:// to localhost or 127.0.0.1 only.";
}

/** The relay URL saved on this device (the default until one is). */
export function loadRelay(storage = globalThis.localStorage) {
  try { const u = storage.getItem(RELAY_STORE); return u && !relayProblem(u) ? u : DEFAULT_RELAY; } catch { return DEFAULT_RELAY; }
}

export function saveRelay(url, storage = globalThis.localStorage) {
  storage.setItem(RELAY_STORE, String(url).trim());
}

/** The relay's token: in memory, remembered on this device only if asked. */
export class Token {
  constructor(storage = globalThis.localStorage) {
    this.storage = storage;
    this.value = "";
    try { this.value = storage.getItem(TOKEN_STORE) ?? ""; } catch { /* nothing remembered */ }
  }
  set(token, remember) {
    this.value = String(token).trim();
    if (remember && this.value) this.storage.setItem(TOKEN_STORE, this.value);
    else this.storage.removeItem(TOKEN_STORE);
  }
  remembered() {
    try { return this.storage.getItem(TOKEN_STORE) !== null; } catch { return false; }
  }
  forget() { this.value = ""; this.storage.removeItem(TOKEN_STORE); }
}

/** Chrome's permission for a public page to reach this computer
 *  ("granted", "prompt", "denied"), or null where there's no such thing. */
export async function loopbackPermission(nav = globalThis.navigator) {
  try { return (await nav.permissions.query({ name: "loopback-network" })).state; } catch { return null; }
}

/** Why a relay socket closed before the relay answered: a browser shows
 *  the same close (1006) for "blocked" and "nothing listening", so the
 *  permission tells them apart. */
export function unreachable(url, permission) {
  if (permission === "denied") return "the browser blocks this page from your computer: allow local network access for this site";
  if (permission === "prompt") return "the browser needs your permission to reach the relay: use Test Relay, then Allow";
  return `no relay at ${url}: start it (the launcher's Web relay, or honeycrisp-relay)`;
}

/** A call, as the Modem window lists it. */
export function callLine(c) {
  const at = c.addr ? ` (${c.addr})` : "";
  const flags = { none: ", certificate NOT checked", pin: ", pinned certificate", roots: ", certificate checked" }[c.trust] ?? "";
  const end = c.ended ? `, ended: ${c.ended}` : "";
  return `${c.target}${at}: ${c.result || "dialling"}${flags}; sent ${c.sent}, received ${c.received}${end}`;
}

/** What a relay's refusal means, in a few words. */
export function refusal(kind, detail) {
  switch (kind) {
    case "token": return "the relay refused the token: copy it again from the launcher";
    case "busy": return "the relay is busy (too many calls)";
    case "denied": return `not allowed: ${detail}`;
    case "refused": return "refused";
    default: return `the relay: ${detail || kind}`;
  }
}

/** The modem's sockets. `current()` is the running Emulator, or null once
 *  it's powered off. */
export class ModemLink {
  constructor(relay, token, { WS = globalThis.WebSocket, permission = loopbackPermission } = {}) {
    this.relay = relay;
    this.token = token;
    this.WS = WS;
    this.permission = permission;
    this.sockets = new Map(); // id -> { ws, ready }
  }

  /** Once a frame: close what the core hung up, open what it dialled,
   *  send what it sent. */
  tick(current) {
    const emu = current();
    if (!emu) return;
    for (let id = emu.modem_close(); id >= 0; id = emu.modem_close()) this.drop(id);
    const d = emu.modem_dial();
    if (d) this.dial(current, JSON.parse(d));
    for (const [id, s] of this.sockets) {
      if (!s.ready) continue;
      const out = emu.modem_out(id);
      if (out.length) s.ws.send(out);
    }
  }

  drop(id) {
    const s = this.sockets.get(id);
    this.sockets.delete(id);
    try { s?.ws.close(); } catch { /* already gone */ }
  }

  closeAll() {
    for (const id of [...this.sockets.keys()]) this.drop(id);
  }

  dial(current, d) {
    const id = d.id;
    const live = () => this.sockets.has(id) ? current() : null;
    const fail = (refused, why) => { const e = live(); this.sockets.delete(id); e?.modem_failed(id, refused, why); };
    const direct = d.scheme === "ws";
    const url = direct ? d.url : this.relay();
    if (!direct) {
      const p = relayProblem(url);
      if (p) return current().modem_failed(id, false, p);
      if (!this.token()) return current().modem_failed(id, false, "no relay token: paste it in Modem settings");
    }
    let ws;
    try { ws = new this.WS(url); } catch (e) { return current().modem_failed(id, false, String(e.message ?? e)); }
    ws.binaryType = "arraybuffer";
    const s = { ws, ready: false };
    this.sockets.set(id, s);
    ws.onopen = () => {
      if (!this.sockets.has(id)) return ws.close();
      if (direct) { s.ready = true; live()?.modem_connected(id, ""); return; }
      ws.send(JSON.stringify({ token: this.token(), host: d.host, port: d.port }));
    };
    ws.onmessage = (ev) => {
      const e = live();
      if (!e) return ws.close();
      if (typeof ev.data !== "string") { if (s.ready) e.modem_data(id, new Uint8Array(ev.data)); return; }
      if (s.ready || direct) return;
      let r = {};
      try { r = JSON.parse(ev.data); } catch { /* not the relay */ }
      if (r.ok) { s.ready = true; e.modem_connected(id, String(r.addr ?? "")); }
      else { fail(r.error === "refused", refusal(r.error, r.detail)); ws.close(); }
    };
    // Before the relay answers, an error is enough: a browser blocking the
    // page from this computer (Chrome's local network access, waiting on a
    // prompt) fires error and may never fire close.
    const lost = async () => {
      if (!this.sockets.has(id)) return;
      if (s.ready) { const e = live(); this.sockets.delete(id); e?.modem_closed(id); return; }
      const why = direct ? `${url}: closed` : unreachable(url, await this.permission());
      if (this.sockets.get(id) === s) fail(false, why);
    };
    ws.onerror = () => { if (!s.ready) lost(); };
    ws.onclose = lost;
  }

  /** The Test Relay button: the token, checked by the relay, nothing
   *  dialled. Resolves to null when all is well, else what's wrong. */
  probe(url, token) {
    const p = relayProblem(url);
    if (p) return Promise.resolve(p);
    return new Promise((resolve) => {
      let ws;
      try { ws = new this.WS(url); } catch (e) { return resolve(String(e.message ?? e)); }
      let answered = false;
      ws.onopen = () => ws.send(JSON.stringify({ token, probe: true }));
      ws.onmessage = (ev) => {
        if (answered) return;
        answered = true;
        let r = {};
        try { r = JSON.parse(ev.data); } catch { /* not the relay */ }
        resolve(r.ok ? null : refusal(r.error, r.detail));
        ws.close();
      };
      // (error alone, with no close, when the browser blocks it: see dial)
      const lost = async () => { if (answered) return; answered = true; resolve(unreachable(url, await this.permission())); };
      ws.onerror = lost;
      ws.onclose = lost;
    });
  }
}

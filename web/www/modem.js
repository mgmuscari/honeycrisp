// The modem on the page (docs/design/honeycrisp-modem.md, U4): the core
// (wasm) runs the modem; this does its I/O. Each dial the core asks for
// becomes a WebSocket: to the visitor's own relay (honeycrisp-relay, run
// beside the browser) for a TCP host, or straight to a ws(s):// service.
//
// The relay's token: held here, in memory, for this visit only, and never
// stored (audit F4, Maddy: the page's origin is shared with other sites'
// pages, and storage is origin-wide). It goes only in the relay's hello
// (never a URL), and never into the core, the log or a message. Turning
// the modem on is never saved either: it's off at every visit.

/** Where a 0.2.8 preview saved the relay URL: removed on load. */
export const RELAY_STORE = "honeycrisp.modem.relay";
/** Where a 0.2.8 preview remembered the token: cleared on load. */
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

/** The relay URL for a new visit: always the default. It isn't saved
 *  (audit F4, #L9: other code on this origin could rewrite a saved one so
 *  the token typed next goes to it); one an older page saved is removed. */
export function loadRelay(storage = globalThis.localStorage) {
  try { storage?.removeItem(RELAY_STORE); } catch { /* no storage */ }
  return DEFAULT_RELAY;
}

/** The relay's token, in memory for this visit; nothing is ever stored,
 *  and a token an older page stored is removed. */
export class Token {
  constructor(storage = globalThis.localStorage) {
    this.value = "";
    try { storage?.removeItem(TOKEN_STORE); } catch { /* no storage */ }
  }
  set(token) { this.value = String(token).trim(); }
  forget() { this.value = ""; }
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
  const http = c.http ? ` [${c.http}]` : "";
  return `${c.target}${at}: ${c.result || "dialling"}${flags}${http}; sent ${c.sent}, received ${c.received}${end}`;
}

/** Fetch mode's failure, honestly (mailbox #L10): fetch rejects the same
 *  way for a CORS refusal, a network failure and a bad certificate. */
export const FETCH_REFUSED = "the browser refused or couldn't reach it (CORS, network or certificate; it doesn't say which)";
/** The most a fetch-mode response body may be (as the core's cap). */
export const MAX_RESPONSE = 1024 * 1024;

/** The options every fetch-mode call goes with: never the visitor's
 *  cookies or credentials, no referrer, CORS (never no-cors, which would let
 *  the guest fire opaque requests at anything), redirects followed, no
 *  cache. */
export function fetchInit(method, headers, body) {
  const init = { method, headers, credentials: "omit", referrerPolicy: "no-referrer", mode: "cors", redirect: "follow", cache: "no-store" };
  if (body?.length && method !== "GET" && method !== "HEAD") init.body = body;
  return init;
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
  constructor(relay, token, { WS = globalThis.WebSocket, permission = loopbackPermission, fetch = globalThis.fetch?.bind(globalThis) } = {}) {
    this.relay = relay;
    this.token = token;
    this.WS = WS;
    this.permission = permission;
    this.fetchFn = fetch;
    this.sockets = new Map(); // id -> { ws, ready }
    this.fetches = new Map(); // id -> AbortController
  }

  /** Once a frame: close what the core hung up, open what it dialled,
   *  send what it sent. */
  tick(current) {
    const emu = current();
    if (!emu) return;
    for (let id = emu.modem_close(); id >= 0; id = emu.modem_close()) this.drop(id);
    const d = emu.modem_dial();
    if (d) this.dial(current, JSON.parse(d));
    const f = emu.modem_fetch();
    if (f) { const r = JSON.parse(f); this.fetchCall(current, r, emu.modem_fetch_body(r.id)); }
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
    this.fetches.get(id)?.abort();
    this.fetches.delete(id);
  }

  closeAll() {
    for (const id of [...this.sockets.keys(), ...this.fetches.keys()]) this.drop(id);
  }

  /** Fetch mode's call (U9): the core's filtered request, made with the
   *  page's fetch; the response (capped) back to the core. */
  async fetchCall(current, f, body) {
    const id = f.id;
    const ctl = new AbortController();
    this.fetches.set(id, ctl);
    const live = () => this.fetches.get(id) === ctl ? current() : null;
    const end = () => this.fetches.delete(id);
    let res;
    try {
      res = await this.fetchFn(f.url, { ...fetchInit(f.method, f.headers, body), signal: ctl.signal });
    } catch {
      const e = live(); end();
      return e?.modem_failed(id, false, FETCH_REFUSED);
    }
    const parts = [];
    let total = 0;
    try {
      const reader = res.body?.getReader();
      for (;;) {
        if (!reader) break;
        const { done, value } = await reader.read();
        if (done) break;
        total += value.length;
        if (total > MAX_RESPONSE) {
          reader.cancel();
          const e = live(); end();
          return e?.modem_failed(id, false, `the response body is over ${MAX_RESPONSE} bytes`);
        }
        parts.push(value);
      }
    } catch {
      const e = live(); end();
      return e?.modem_failed(id, false, "the connection broke during the response");
    }
    const bytes = new Uint8Array(total);
    let at = 0;
    for (const p of parts) { bytes.set(p, at); at += p.length; }
    const e = live(); end();
    e?.modem_fetched(id, res.status, JSON.stringify([...res.headers]), bytes, res.redirected ? res.url : "");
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

// The modem on the page (web/www/modem.js): the relay URL's rules, the
// token's keeping, the messages, and calls through the real relay
// (target/release/honeycrisp-relay, or $RELAY) to a localhost echo server.
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import * as M from "../www/modem.js";

function memoryStorage() {
  const m = new Map();
  return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k), dump: () => Object.fromEntries(m) };
}

test("a relay is wss:// anywhere, or ws:// on this computer only", () => {
  assert.equal(M.relayProblem("ws://127.0.0.1:6502"), null);
  assert.equal(M.relayProblem("ws://localhost:6502"), null);
  assert.equal(M.relayProblem("ws://[::1]:6502"), null);
  assert.equal(M.relayProblem("wss://relay.example:443"), null);
  assert.match(M.relayProblem("ws://192.168.1.2:6502"), /wss/);
  assert.match(M.relayProblem("http://127.0.0.1:6502"), /wss/);
  assert.match(M.relayProblem("ws://127.0.0.1:6502/?token=x"), /token/);
  assert.match(M.relayProblem("nope"), /URL/);
});

test("the relay URL isn't saved, and a planted one never redirects the token (audit F4, #L9)", () => {
  const s = memoryStorage();
  s.setItem(M.RELAY_STORE, "wss://attacker.example/steal");
  assert.equal(M.loadRelay(s), M.DEFAULT_RELAY, "a stored URL is ignored");
  assert.deepEqual(s.dump(), {}, "and removed");
  assert.equal(M.saveRelay, undefined, "nothing saves it");
  assert.equal(M.DEFAULT_RELAY, "ws://127.0.0.1:6502");
});

test("the token is never stored, and a token an older page stored is cleared on load (audit F4)", () => {
  const s = memoryStorage();
  s.setItem(M.TOKEN_STORE, "from-a-0.2.8-preview");
  const t = new M.Token(s);
  assert.equal(t.value, "", "an old stored token isn't taken up");
  assert.deepEqual(s.dump(), {}, "and it's removed");
  t.set("abc");
  assert.equal(t.value, "abc");
  assert.deepEqual(s.dump(), {}, "set keeps it in memory only");
  assert.equal(new M.Token(s).value, "", "a reload starts with none");
  assert.equal(M.Token.prototype.remembered, undefined, "no remember option");
});

test("a call's line names where it went and how", () => {
  assert.equal(M.callLine({ target: "example.org:443", addr: "93.184.215.14:443", result: "CONNECT", sent: 40, received: 900, ended: "remote", trust: null }),
    "example.org:443 (93.184.215.14:443): CONNECT; sent 40, received 900, ended: remote");
  assert.equal(M.callLine({ target: "tls://bbs:443", addr: "10.0.0.2:443", result: "CONNECT", sent: 1, received: 2, ended: null, trust: "pin" }),
    "tls://bbs:443 (10.0.0.2:443): CONNECT, pinned certificate; sent 1, received 2");
  assert.equal(M.callLine({ target: "tls://h:443,0", addr: null, result: "", sent: 0, received: 0, ended: null, trust: "none" }),
    "tls://h:443,0: dialling, certificate NOT checked; sent 0, received 0");
});

test("an unreachable relay is told apart from a blocked one", () => {
  assert.match(M.unreachable("ws://127.0.0.1:6502", null), /no relay at ws:\/\/127.0.0.1:6502/);
  assert.match(M.unreachable("ws://127.0.0.1:6502", "granted"), /no relay/);
  assert.match(M.unreachable("u", "denied"), /blocks this page/);
  assert.match(M.unreachable("u", "prompt"), /permission/);
  assert.match(M.refusal("token"), /token/);
  assert.match(M.refusal("denied", "x isn't on this relay's allowlist"), /allowlist/);
});

/** A WebSocket the browser blocks (Chrome's local network access, waiting
 *  on a prompt): error, and never close. */
class Blocked {
  constructor() { setTimeout(() => this.onerror?.({}), 5); }
  send() {}
  close() {}
}

test("a blocked relay fails the dial and the test with the permission's words, not a hang", async () => {
  const link = new M.ModemLink(() => "ws://127.0.0.1:6502", () => "t", { WS: Blocked, permission: async () => "prompt" });
  assert.match(await link.probe("ws://127.0.0.1:6502", "t"), /permission/);
  const calls = [];
  const emu = { modem_close: () => -1, modem_dial: (() => { let d = JSON.stringify({ id: 1, scheme: "tcp", host: "h", port: 1, url: "" }); return () => { const x = d; d = ""; return x; }; })(),
    modem_out: () => new Uint8Array(), modem_fetch: () => "", modem_failed: (id, refused, why) => calls.push([id, refused, why]) };
  link.tick(() => emu);
  await new Promise((r) => setTimeout(r, 50));
  assert.equal(calls.length, 1, "failed once");
  assert.match(calls[0][2], /permission/);
});

test("fetch mode calls fetch safely and hands back what it got (U9)", async () => {
  assert.deepEqual(M.fetchInit("GET", [["accept", "x"]], new Uint8Array([1])), { method: "GET", headers: [["accept", "x"]], credentials: "omit", referrerPolicy: "no-referrer", mode: "cors", redirect: "follow", cache: "no-store" }, "no body on a GET");
  assert.equal(M.fetchInit("POST", [], new Uint8Array([1, 2])).body.length, 2);
  const calls = [];
  const fetchFn = async (url, init) => { calls.push([url, init]); return new Response("{\"a\":1}", { status: 200, headers: { "content-type": "application/json" } }); };
  const link = new M.ModemLink(() => "", () => "", { fetch: fetchFn });
  const seen = [];
  const emu = { modem_close: () => -1, modem_dial: () => "", modem_out: () => new Uint8Array(),
    modem_fetch: (() => { let f = JSON.stringify({ id: 4, url: "https://x.example/p", method: "GET", headers: [] }); return () => { const x = f; f = ""; return x; }; })(),
    modem_fetch_body: () => new Uint8Array(), modem_fetched: (...a) => seen.push(["fetched", ...a]), modem_failed: (...a) => seen.push(["failed", ...a]) };
  link.tick(() => emu);
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(calls[0][0], "https://x.example/p");
  assert.equal(calls[0][1].credentials, "omit");
  assert.equal(seen[0][0], "fetched");
  assert.equal(seen[0][2], 200);
  assert.deepEqual(JSON.parse(seen[0][3]), [["content-type", "application/json"]]);
  assert.equal(new TextDecoder().decode(seen[0][4]), "{\"a\":1}");
  // A rejected fetch: the honest reason, never a CORS guess.
  const bad = new M.ModemLink(() => "", () => "", { fetch: async () => { throw new TypeError("Failed to fetch"); } });
  const out = [];
  bad.tick(() => ({ ...emu, modem_fetch: () => JSON.stringify({ id: 5, url: "https://y.example/", method: "GET", headers: [] }), modem_failed: (...a) => out.push(a), modem_fetch: (() => { let f = JSON.stringify({ id: 5, url: "https://y.example/", method: "GET", headers: [] }); return () => { const x = f; f = ""; return x; }; })() }));
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(out[0], [5, false, M.FETCH_REFUSED]);
});

// ---- Through the real relay ------------------------------------------------

const root = new URL("../..", import.meta.url).pathname;
const RELAY = process.env.RELAY ?? join(root, "target/release/honeycrisp-relay");
const TOKEN = "f".repeat(64);

async function echoServer() {
  const seen = [];
  const srv = createServer((c) => { seen.push("accepted"); c.on("data", (d) => c.write(d)); c.on("end", () => { seen.push("fin"); c.end(); }); c.on("error", () => {}); });
  await new Promise((r) => srv.listen(0, "127.0.0.1", r));
  return { port: srv.address().port, seen, close: () => srv.close() };
}

async function startRelay(echoPort) {
  const dir = mkdtempSync(join(tmpdir(), "hc-relay-"));
  writeFileSync(join(dir, "token"), TOKEN);
  const port = 20000 + Math.floor(Math.random() * 20000);
  const p = spawn(RELAY, ["--bind", `127.0.0.1:${port}`, "--token-file", join(dir, "token")], { stdio: ["ignore", "ignore", "pipe"] });
  await new Promise((resolve, reject) => {
    p.stderr.on("data", (d) => { if (String(d).includes("listening")) resolve(); });
    p.on("exit", (c) => reject(new Error(`relay exited ${c}`)));
  });
  return { url: `ws://127.0.0.1:${port}`, stop: () => { p.kill(); rmSync(dir, { recursive: true, force: true }); } };
}

/** The core's side of the page, recorded: what the page told it. */
function core(dials) {
  const calls = [];
  const out = new Map();
  return {
    calls, out,
    modem_close: () => -1,
    modem_dial: () => (dials.length ? JSON.stringify(dials.shift()) : ""),
    modem_fetch: () => "",
    modem_out: (id) => { const b = out.get(id) ?? new Uint8Array(); out.delete(id); return b; },
    modem_connected: (id, addr) => calls.push(["connected", id, addr]),
    modem_data: (id, b) => calls.push(["data", id, Buffer.from(b).toString()]),
    modem_closed: (id) => calls.push(["closed", id]),
    modem_failed: (id, refused, why) => calls.push(["failed", id, refused, why]),
  };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(f, ms = 5000) {
  const end = Date.now() + ms;
  while (Date.now() < end) { if (f()) return true; await sleep(10); }
  return false;
}

test("calls through the real relay", { skip: !existsSync(RELAY) && `no relay binary at ${RELAY}: cargo build --release --bin honeycrisp-relay` }, async () => {
  const echo = await echoServer();
  const relay = await startRelay(echo.port);
  try {
    // A call: hello, ok, bytes both ways, hang-up.
    let token = TOKEN;
    const link = new M.ModemLink(() => relay.url, () => token, { permission: async () => null });
    const emu = core([{ id: 1, scheme: "tcp", host: "127.0.0.1", port: echo.port, url: "" }]);
    link.tick(() => emu);
    assert.ok(await until(() => emu.calls.some((c) => c[0] === "connected")), JSON.stringify(emu.calls));
    assert.deepEqual(emu.calls.find((c) => c[0] === "connected"), ["connected", 1, `127.0.0.1:${echo.port}`], "the relay says where it connected");
    emu.out.set(1, new TextEncoder().encode("hello"));
    link.tick(() => emu);
    assert.ok(await until(() => emu.calls.some((c) => c[0] === "data" && c[2] === "hello")), JSON.stringify(emu.calls));
    link.drop(1);
    assert.ok(await until(() => echo.seen.includes("fin")), "the host sees the hang-up");

    // A wrong token: a failure naming the token, and no dial made.
    const before = echo.seen.filter((s) => s === "accepted").length;
    token = "0".repeat(64);
    const e2 = core([{ id: 2, scheme: "tcp", host: "127.0.0.1", port: echo.port, url: "" }]);
    link.tick(() => e2);
    assert.ok(await until(() => e2.calls.length > 0));
    assert.equal(e2.calls[0][0], "failed");
    assert.match(e2.calls[0][3], /token/);
    assert.equal(echo.seen.filter((s) => s === "accepted").length, before);
    for (const c of [...emu.calls, ...e2.calls]) assert.ok(!JSON.stringify(c).includes(TOKEN) && !JSON.stringify(c).includes(token), "the token never reaches the core");

    // The Test button.
    assert.equal(await link.probe(relay.url, TOKEN), null);
    assert.match(await link.probe(relay.url, "nope"), /token/);
  } finally {
    relay.stop();
    echo.close();
  }
  // Nothing listening: said so.
  const link = new M.ModemLink(() => relay.url, () => TOKEN, { permission: async () => null });
  const e3 = core([{ id: 3, scheme: "tcp", host: "127.0.0.1", port: 9, url: "" }]);
  await sleep(100);
  link.tick(() => e3);
  assert.ok(await until(() => e3.calls.length > 0));
  assert.match(e3.calls[0][3], /no relay at/);
});

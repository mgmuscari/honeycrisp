// Pythia on the page (web/www/pythia.js): where the key may go, what a
// request carries, the settings the core is given. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as P from "../www/pythia.js";

const KEY = "sk-test-NOT-A-KEY";

/** localStorage, for node. */
function memoryStorage() {
  const m = new Map();
  return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k), dump: () => Object.fromEntries(m) };
}

test("the chat URL comes from the API base, however it was written", () => {
  assert.equal(P.chatUrl("https://openrouter.ai/api/v1"), "https://openrouter.ai/api/v1/chat/completions");
  assert.equal(P.chatUrl("https://openrouter.ai/api/v1/"), "https://openrouter.ai/api/v1/chat/completions");
  assert.equal(P.chatUrl("http://localhost:8080/v1/chat/completions"), "http://localhost:8080/v1/chat/completions");
});

test("an endpoint is HTTPS, or plain HTTP on this computer only", () => {
  assert.equal(P.endpointProblem("https://openrouter.ai/api/v1"), null);
  assert.equal(P.endpointProblem("http://localhost:8080/v1"), null);
  assert.equal(P.endpointProblem("http://127.0.0.1:11434/v1"), null);
  assert.match(P.endpointProblem("http://192.168.1.20:8080/v1"), /HTTPS/);
  assert.match(P.endpointProblem("ftp://x/v1"), /HTTPS/);
  assert.match(P.endpointProblem("not a url"), /URL/);
  assert.match(P.endpointProblem("https://user:pw@example.com/v1"), /password/);
});

test("the key goes only to the origin it was entered for", () => {
  const ring = new P.Keyring(memoryStorage());
  ring.set(KEY, "https://openrouter.ai/api/v1", false);
  const init = (url) => P.requestInit("{}", ring, url, undefined);
  assert.equal(init("https://openrouter.ai/api/v1").headers.Authorization, `Bearer ${KEY}`);
  assert.equal(init("https://evil.example/v1").headers.Authorization, undefined, "another origin gets no key");
  assert.equal(init("http://openrouter.ai/api/v1").headers.Authorization, undefined, "nor another scheme");
  ring.retarget("https://openrouter.ai/api/v2");
  assert.equal(ring.keyFor("https://openrouter.ai/api/v2"), KEY, "the same origin keeps it");
  ring.retarget("http://localhost:8080/v1");
  assert.equal(ring.keyFor("http://localhost:8080/v1"), "", "a new origin forgets it, in memory too");
  assert.equal(ring.keyFor("https://openrouter.ai/api/v1"), "");
});

test("a request asks for nothing the browser would add on its own", () => {
  const ring = new P.Keyring(memoryStorage());
  ring.set(KEY, "https://openrouter.ai/api/v1", false);
  const signal = new AbortController().signal;
  const r = P.requestInit('{"model":"m"}', ring, "https://openrouter.ai/api/v1", signal);
  assert.equal(r.method, "POST");
  assert.equal(r.body, '{"model":"m"}', "the core's body, byte for byte");
  assert.deepEqual(Object.keys(r.headers).sort(), ["Accept", "Authorization", "Content-Type"]);
  assert.equal(r.credentials, "omit", "no cookies");
  assert.equal(r.referrerPolicy, "no-referrer");
  assert.equal(r.redirect, "error", "a redirect can't carry the key elsewhere (review #4.3)");
  assert.equal(r.cache, "no-store");
  assert.equal(r.mode, "cors");
  assert.equal(r.signal, signal);
  const none = P.requestInit("{}", new P.Keyring(memoryStorage()), "http://localhost:8080/v1", signal);
  assert.equal(none.headers.Authorization, undefined, "no key, no header");
});

test("a remembered key is stored apart from the settings, and forgotten on request", () => {
  const store = memoryStorage();
  const ring = new P.Keyring(store);
  ring.set(KEY, "https://openrouter.ai/api/v1", false);
  assert.deepEqual(store.dump(), {}, "held in memory only, unless asked");
  ring.set(KEY, "https://openrouter.ai/api/v1", true);
  assert.deepEqual(Object.keys(store.dump()), [P.KEY_STORE]);
  assert.equal(new P.Keyring(store).keyFor("https://openrouter.ai/api/v1"), KEY, "the next visit has it");
  ring.forget();
  assert.deepEqual(store.dump(), {});
  assert.equal(ring.keyFor("https://openrouter.ai/api/v1"), "");
  ring.set(KEY, "https://openrouter.ai/api/v1", true);
  ring.set(KEY, "https://openrouter.ai/api/v1", false);
  assert.deepEqual(store.dump(), {}, "unchecking forgets the stored copy");
});

test("a first visit loads the defaults; a saved visit loads what was saved", () => {
  const store = memoryStorage();
  assert.deepEqual(P.loadSettings(store), P.defaultSettings(), "nothing saved: the defaults, max_tokens on");
  const s = P.defaultSettings();
  s.params.max_tokens.on = false;
  s.params.seed = { on: true, value: "7" };
  P.saveSettings(s, store);
  const back = P.loadSettings(store);
  assert.equal(back.params.max_tokens.on, false, "off stays off");
  assert.deepEqual(back.params.seed, { on: true, value: "7" });
});

test("the settings never hold the key", () => {
  const s = P.defaultSettings();
  const saved = JSON.stringify(P.savable({ ...s, key: KEY, apiKey: KEY }));
  assert.ok(!saved.includes(KEY), saved);
  assert.equal(P.SETTINGS_STORE !== P.KEY_STORE, true);
});

test("redaction takes the key out of anything the page shows", () => {
  assert.equal(P.redact(`401: bad Authorization: Bearer ${KEY} here`, KEY), "401: bad Authorization: [key] here");
  assert.equal(P.redact(`echo ${KEY}${KEY}`, KEY), "echo [key][key]");
  assert.equal(P.redact("nothing", ""), "nothing");
  assert.equal(P.redact("x".repeat(500), KEY).length, 300, "kept short");
});

test("the core gets the parameters as text, off ones empty", () => {
  const s = { ...P.defaultSettings(), model: "m", maxSteps: 12, user: "Ada", reasoning: "low",
    params: { temperature: { on: true, value: "0.3" }, top_p: { on: false, value: "0.9" }, max_tokens: { on: true, value: "4000" }, seed: { on: false, value: "7" } } };
  assert.deepEqual(JSON.parse(P.coreConfig(s)), { model: "m", reasoning: "low", user: "Ada", max_steps: 12, context_tokens: 32000, temperature: "0.3", top_p: "", max_tokens: "4000", seed: "" });
  const d = P.defaultSettings();
  assert.equal(d.maxSteps, 80, "80 steps by default");
  assert.equal(JSON.parse(P.coreConfig({ ...s, maxSteps: "" })).max_steps, 80, "and when the field is empty");
  assert.equal(d.params.max_tokens.on, true, "max_tokens 16000 by default (4000 cut reasoning models short)");
  assert.equal(d.params.max_tokens.value, "16000");
  assert.ok(!d.params.temperature.on && !d.params.top_p.on && !d.params.seed.on, "the rest: the provider's");
  assert.equal(d.endpoint, P.OPENROUTER.url);
});

test("a failed fetch says what to check, and no request means CORS or nothing listening", () => {
  assert.match(P.networkProblem("http://localhost:8080/v1"), /CORS|running/);
  assert.match(P.networkProblem("https://openrouter.ai/api/v1"), /CORS|reach/);
});

test("the page allows connections to HTTPS and this computer, and scripts from itself only", () => {
  // The modem (modem.js) adds WebSockets: wss: anywhere (a wss:// service,
  // a remote relay), ws: to this computer only (the user's own relay).
  const html = readFileSync(new URL("../www/index.html", import.meta.url), "utf8");
  const csp = html.match(/Content-Security-Policy" content="([^"]+)"/)[1];
  const dir = Object.fromEntries(csp.split(";").map((d) => d.trim().split(/\s+/)).map(([k, ...v]) => [k, v]));
  assert.deepEqual(dir["connect-src"], ["'self'", "https:", "wss:", "http://localhost:*", "http://127.0.0.1:*", "ws://localhost:*", "ws://127.0.0.1:*"]);
  assert.ok(!dir["connect-src"].includes("ws:"), "plain ws: only to this computer");
  assert.deepEqual(dir["script-src"], ["'self'", "'wasm-unsafe-eval'"]);
  assert.ok(!csp.includes("[::1]"), "an invalid source, which Chrome ignores (mailbox #5)");
});

test("the build stamps pythia.js like every other module", () => {
  const sh = readFileSync(new URL("../../scripts/build-web.sh", import.meta.url), "utf8");
  assert.ok(sh.includes('"\\./pythia.js\\"'), "build-web.sh stamps pythia.js");
});

test("a run's log text is JSONL, and the runs file is named by its time", () => {
  const runs = new P.Runs();
  runs.add('{"type":"start","run":"a"}\n{"type":"end","run":"a"}\n');
  runs.add("");
  runs.add('{"type":"start","run":"b"}\n');
  assert.equal(runs.count(), 2);
  assert.equal(runs.text().split("\n").filter(Boolean).length, 3);
  assert.match(P.runsFileName(new Date(Date.UTC(2026, 9, 14, 9, 5, 7))), /^honeycrisp-runs-20261014-090507\.jsonl$/);
});

test("runs are counted as they're added; the text is joined only when asked", () => {
  const runs = new P.Runs();
  let joins = 0;
  const join = Array.prototype.join;
  runs.parts = new Proxy([], { get: (t, k) => (k === "join" ? (...a) => { joins++; return join.apply(t, a); } : Reflect.get(t, k)) });
  for (let i = 0; i < 100; i++) { runs.add(`{"type":"start","run":"${i}"}\n`); runs.count(); }
  assert.equal(runs.count(), 100);
  assert.equal(joins, 0, "count() never rebuilds the log (review #9: it ran every frame)");
  runs.text();
  assert.equal(joins, 1);
});

test("a late end from an old call never ends a new call that reuses its id", async () => {
  // Call ids restart with each Emulator; an aborted call's end must not
  // touch the next machine's call 1 (review #9).
  const ring = new P.Keyring(memoryStorage());
  const caller = new P.Caller(ring, () => ({ endpoint: "http://localhost:9/v1" }));
  const ended = [];
  let release;
  globalThis.fetch = (_u, init) => new Promise((_, reject) => { release = () => reject(new Error("aborted")); init.signal.addEventListener("abort", () => reject(new Error("aborted"))); });
  const old = { agent_end: (id, s) => ended.push(["old", id, s]), agent_chunk() {} };
  const first = caller.call(() => old, 1, "{}");
  caller.abortAll();
  const fresh = { agent_end: (id, s) => ended.push(["new", id, s]), agent_chunk() {} };
  const second = caller.call(() => fresh, 1, "{}");
  await first;
  assert.ok(caller.calls.has(1), "the new call 1 is still tracked");
  assert.deepEqual(ended.filter(([who]) => who === "new"), [], "the old call's end went nowhere new");
  release();
  await second;
});


test("runs not yet saved are known, so leaving the page can ask first", () => {
  const runs = new P.Runs();
  assert.equal(runs.unsaved(), false);
  runs.add('{"type":"start","run":"a"}\n');
  assert.equal(runs.unsaved(), true);
  runs.markSaved();
  assert.equal(runs.unsaved(), false);
  runs.add('{"type":"call","run":"a"}\n');
  assert.equal(runs.unsaved(), true, "a line added since the save counts too");
});

test("the key field's hint fits the endpoint", () => {
  const ring = new P.Keyring(memoryStorage());
  assert.match(P.keyHint(ring, "https://openrouter.ai/api/v1"), /paste/i, "a hosted endpoint wants a key");
  assert.match(P.keyHint(ring, "http://localhost:8080/v1"), /none/i, "a local one may not");
  ring.set(KEY, "https://openrouter.ai/api/v1", false);
  assert.match(P.keyHint(ring, "https://openrouter.ai/api/v1"), /is set/);
  assert.ok(!P.keyHint(ring, "https://openrouter.ai/api/v1").includes(KEY));
  assert.match(P.keyHint(ring, "https://other.example/v1"), /paste/i, "not for another origin");
});

test("the agent's context size is a setting: 32000 tokens by default, saved, and to the core", () => {
  const d = P.defaultSettings();
  assert.equal(d.contextTokens, 32000);
  assert.equal(JSON.parse(P.coreConfig({ ...d, contextTokens: 100000 })).context_tokens, 100000);
  assert.equal(JSON.parse(P.coreConfig({ ...d, contextTokens: "" })).context_tokens, 32000, "an empty field: the default");
  const store = new Map(); const st = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) };
  // Saved before it existed (v3): the default.
  store.set(P.SETTINGS_STORE, JSON.stringify({ v: 3, model: "qwen/qwen3", maxSteps: 25 }));
  let s = P.loadSettings(st);
  assert.equal(s.contextTokens, 32000); assert.equal(s.maxSteps, 25);
  // A choice stays, and the format is 4.
  P.saveSettings({ ...s, contextTokens: 64000 }, st);
  assert.equal(JSON.parse(store.get(P.SETTINGS_STORE)).v, 4);
  assert.equal(P.loadSettings(st).contextTokens, 64000);
});

test("a change of endpoint origin is told apart from an edit within one", () => {
  assert.equal(P.sameOrigin("https://openrouter.ai/api/v1", "https://openrouter.ai/api/v2"), true);
  assert.equal(P.sameOrigin("https://openrouter.ai/api/v1", "http://127.0.0.1:9/v1"), false);
  assert.equal(P.sameOrigin("https://openrouter.ai/api/v1", "not a url"), false);
});

test("settings saved before 0.2.4 move off the old defaults (40 steps, 4000 tokens); a choice stays", () => {
  const store = new Map(); const st = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) };
  store.set(P.SETTINGS_STORE, JSON.stringify({ maxSteps: 40, params: { max_tokens: { on: true, value: "4000" } } }));
  let s = P.loadSettings(st);
  assert.equal(s.maxSteps, 80); assert.equal(s.params.max_tokens.value, "16000");
  store.set(P.SETTINGS_STORE, JSON.stringify({ maxSteps: 25, params: { max_tokens: { on: true, value: "3000" } } }));
  s = P.loadSettings(st);
  assert.equal(s.maxSteps, 25); assert.equal(s.params.max_tokens.value, "3000");
  // Saved from 0.2.4 on, 40 is a choice.
  P.saveSettings({ ...P.defaultSettings(), maxSteps: 40 }, st);
  assert.equal(P.loadSettings(st).maxSteps, 40);
});

test("the default model is deepseek-v4.1-flash-1017; saved settings on the old default move to it, a choice stays", () => {
  assert.equal(P.defaultSettings().model, "deepseek/deepseek-v4.1-flash-1017");
  const store = new Map(); const st = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) };
  store.set(P.SETTINGS_STORE, JSON.stringify({ v: 2, model: "deepseek/deepseek-v4.1-flash", maxSteps: 40 }));
  let s = P.loadSettings(st);
  assert.equal(s.model, "deepseek/deepseek-v4.1-flash-1017"); assert.equal(s.maxSteps, 40, "v2's 40 was a choice");
  store.set(P.SETTINGS_STORE, JSON.stringify({ v: 2, model: "qwen/qwen3" }));
  assert.equal(P.loadSettings(st).model, "qwen/qwen3");
});

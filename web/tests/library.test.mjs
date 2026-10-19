// The disk library's client (web/www/library.js): library.json format 1,
// the SHA-256 check, and the cache by hash, with the browser's fetch and
// IndexedDB behind seams. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { parseManifest, sha256Hex, memoryCache, idbCache, openLibrary, sizeLabel, needsProblem, offlineNote, openLibraryDb, libraryHref, DEFAULT_URL } from "../www/library.js";

const BASE = "https://disks.example.test/lib/library.json";
const bytes = (n, seed = 1) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + seed) & 0xff);
const hex = (b) => createHash("sha256").update(b).digest("hex");
const DECK = bytes(1024, 7);
const entry = (over = {}) => ({
  id: "deck", name: "deck UI library", kind: "library", version: "0.1.0", description: "Windows and menus.",
  file: "deck-0.1.0.po", bytes: DECK.length, sha256: hex(DECK), needs: "honeycrisp >= 0.2.7", ...over,
});
const manifest = (disks = [entry()], over = {}) => JSON.stringify({ format: 1, updated: "2026-10-19T00:00:00Z", disks, ...over });

// ---- The manifest ----------------------------------------------------------

test("a good manifest parses, each file resolved against the manifest's URL", () => {
  const m = parseManifest(manifest([entry(), entry({ id: "demo", kind: "app", file: "apps/demo-1.po", description: undefined, needs: undefined })]), BASE);
  assert.equal(m.updated, "2026-10-19T00:00:00Z");
  assert.equal(m.disks.length, 2);
  assert.equal(m.disks[0].url, "https://disks.example.test/lib/deck-0.1.0.po");
  assert.equal(m.disks[1].url, "https://disks.example.test/lib/apps/demo-1.po");
  assert.equal(m.disks[1].description, "", "description is optional");
  assert.equal(m.disks[1].needs, "", "needs is optional");
  assert.equal(m.disks[0].sha256, hex(DECK));
});

test("fields a later format adds are ignored", () => {
  const m = parseManifest(manifest([{ ...entry(), icon: "x.png" }], { mirror: "elsewhere" }), BASE);
  assert.equal(m.disks[0].id, "deck");
  assert.equal("icon" in m.disks[0], false);
});

test("malformed JSON, the wrong shape, and an unknown format are refused by name", () => {
  assert.throws(() => parseManifest("{ not json", BASE), /isn't JSON/);
  assert.throws(() => parseManifest("[]", BASE), /not a library/i);
  assert.throws(() => parseManifest(JSON.stringify({ format: 1 }), BASE), /disks/);
  assert.throws(() => parseManifest(manifest(undefined, { format: 2 }), BASE), /format 2.*newer Honeycrisp/);
  assert.throws(() => parseManifest(manifest(undefined, { format: "1" }), BASE), /format/);
  assert.throws(() => parseManifest(JSON.stringify({ disks: [] }), BASE), /format/);
});

test("a missing or bad field names the disk and the field", () => {
  for (const field of ["id", "name", "kind", "version", "file", "bytes", "sha256"]) {
    const e = entry();
    delete e[field];
    assert.throws(() => parseManifest(manifest([e]), BASE), new RegExp(`deck|disk 1`), field);
    assert.throws(() => parseManifest(manifest([e]), BASE), new RegExp(field), field);
  }
  const bad = {
    bytes: -1, sha256: "ABC", id: "Has Space", file: "https://evil.test/x.po",
  };
  for (const [k, v] of Object.entries(bad)) assert.throws(() => parseManifest(manifest([entry({ [k]: v })]), BASE), new RegExp(k), `${k}=${v}`);
  assert.throws(() => parseManifest(manifest([entry({ bytes: 1.5 })]), BASE), /bytes/);
  assert.throws(() => parseManifest(manifest([entry({ sha256: "a".repeat(63) })]), BASE), /sha256/);
  assert.throws(() => parseManifest(manifest([entry({ sha256: "A".repeat(64) })]), BASE), /sha256/, "lower-case hex only");
});

test("a file must stay beside the manifest: no other host, no scheme, no way up", () => {
  for (const file of ["https://evil.test/x.po", "//evil.test/x.po", "/root.po", "../up.po", "a/../../up.po", "data:,x", "x.po?q=1", "x.po#f", ""]) {
    assert.throws(() => parseManifest(manifest([entry({ file })]), BASE), /file/, file);
  }
});

test("an unknown kind or an unmet need still lists the disk, disabled with the reason", () => {
  const m = parseManifest(manifest([entry({ kind: "game" }), entry({ id: "big", needs: "honeycrisp >= 9.0" }), entry({ id: "ok", needs: "" })]), BASE, "0.2.6");
  assert.equal(m.disks.length, 3);
  assert.match(m.disks[0].problem, /kind "game"/);
  assert.equal(m.disks[1].problem, "Needs Honeycrisp 9.0 or later; this is 0.2.6.");
  assert.equal(m.disks[2].problem, "");
  assert.equal(parseManifest(manifest(), BASE, "0.2.6").disks[0].problem, "Needs Honeycrisp 0.2.7 or later; this is 0.2.6.");
  assert.equal(parseManifest(manifest(), BASE, "0.2.7").disks[0].problem, "");
});

test("get() refuses a disk the list marks disabled, whoever asks, and fetches nothing", async () => {
  const net = fakeFetch({ [BASE]: manifest([entry({ needs: "honeycrisp >= 9.0" }), entry({ id: "odd", kind: "game" })]), "https://disks.example.test/lib/deck-0.1.0.po": DECK });
  const cache = memoryCache();
  await cache.put(hex(DECK), DECK);
  const lib = openLibrary({ url: BASE, have: "0.2.6", fetch: net, cache });
  const { disks } = await lib.list();
  await assert.rejects(lib.get(disks[0]), /deck UI library: Needs Honeycrisp 9\.0 or later; this is 0\.2\.6\./);
  await assert.rejects(lib.get(disks[1]), /kind "game"/);
  assert.deepEqual(net.seen, [BASE], "neither the network nor the cache served it");
});

test("two disks with one id are refused (the manifest points at one version)", () => {
  assert.throws(() => parseManifest(manifest([entry(), entry({ version: "0.2.0", file: "deck-0.2.0.po" })]), BASE), /deck.*twice/);
});

test("sizes are said as the drives' disks are", () => {
  assert.equal(sizeLabel(143360), "140K");
  assert.equal(sizeLabel(819200), "800K");
  assert.equal(sizeLabel(1000), "1K");
});

test("needs: honeycrisp >= X is checked against this page's version", () => {
  assert.equal(needsProblem("", "0.2.6"), "");
  assert.equal(needsProblem("honeycrisp >= 0.2.6", "0.2.6"), "");
  assert.equal(needsProblem("honeycrisp >= 0.2.5", "0.2.6"), "");
  assert.equal(needsProblem("honeycrisp >= 0.10.0", "0.9.9"), "Needs Honeycrisp 0.10.0 or later; this is 0.9.9.");
  assert.equal(needsProblem("honeycrisp >= 0.2.7", "0.2.6"), "Needs Honeycrisp 0.2.7 or later; this is 0.2.6.");
  assert.equal(needsProblem("something else", "0.2.6"), "Needs something else, which this Honeycrisp doesn't understand.", "must-understand");
  assert.equal(needsProblem("honeycrisp >= 9.0", "0.2.6"), "Needs Honeycrisp 9.0 or later; this is 0.2.6.");
  assert.equal(needsProblem("honeycrisp >= 0.2.7", ""), "", "no version known: nothing enforced");
});

test("the default library is the website session's, at disks.ontologi.dev", () => {
  assert.equal(DEFAULT_URL, "https://disks.ontologi.dev/library.json");
  assert.equal(libraryHref(DEFAULT_URL, "https://esoterica.ontologi.social/honeycrisp/"), DEFAULT_URL);
});

test("a disk at disks/<id>-<version>.po resolves beside the list, under disks/", () => {
  const m = parseManifest(manifest([entry({ file: "disks/deck-0.1.0.po" })]), "https://disks.ontologi.dev/library.json");
  assert.equal(m.disks[0].url, "https://disks.ontologi.dev/disks/deck-0.1.0.po");
  assert.equal(m.disks[0].file, "disks/deck-0.1.0.po");
});

test("libraryHref takes a URL relative to the page or an http(s) one, and nothing else", () => {
  const page = "http://127.0.0.1:8000/";
  assert.equal(libraryHref(" https://disks.example.test/library.json ", page), "https://disks.example.test/library.json");
  assert.equal(libraryHref("/lib/library.json", page), "http://127.0.0.1:8000/lib/library.json");
  assert.throws(() => libraryHref("javascript:alert(1)", page), /https:\/\//);
  assert.throws(() => libraryHref("file:///etc/passwd", page), /https:\/\//);
  assert.throws(() => libraryHref("", page), /URL/);
});

// ---- The hash ---------------------------------------------------------------

test("sha256Hex is WebCrypto's SHA-256, in lower-case hex", async () => {
  assert.equal(await sha256Hex(new Uint8Array()), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
  assert.equal(await sha256Hex(DECK), hex(DECK));
});

// ---- The client: fetch, verify, cache ---------------------------------------

/** A fetch over a table of URL -> bytes or text; records each URL asked. */
function fakeFetch(table) {
  const seen = [];
  const f = async (url) => {
    seen.push(String(url));
    if (!(url in table)) return { ok: false, status: 404, arrayBuffer: async () => new ArrayBuffer(0), text: async () => "" };
    const v = table[url];
    if (v instanceof Error) throw v;
    const b = typeof v === "string" ? new TextEncoder().encode(v) : v;
    return { ok: true, status: 200, arrayBuffer: async () => b.slice().buffer, text: async () => new TextDecoder().decode(b) };
  };
  f.seen = seen;
  return f;
}
const offline = async () => { throw new TypeError("Failed to fetch"); };

test("a disk is fetched, verified, cached by its hash, and then served with no network", async () => {
  const cache = memoryCache();
  const net = fakeFetch({ [BASE]: manifest(), "https://disks.example.test/lib/deck-0.1.0.po": DECK });
  const lib = openLibrary({ url: BASE, fetch: net, cache });
  const { disks } = await lib.list();
  const got = await lib.get(disks[0]);
  assert.equal(got.from, "network");
  assert.deepEqual(got.bytes, DECK);
  assert.deepEqual(await cache.get(hex(DECK)), DECK, "cached under its sha256");
  // No network at all now: the manifest as last seen, the disk from the cache.
  const off = openLibrary({ url: BASE, fetch: offline, cache });
  const again = await off.list();
  assert.equal(again.offline, true);
  assert.equal(again.disks[0].id, "deck");
  const cached = await off.get(again.disks[0]);
  assert.equal(cached.from, "cache");
  assert.deepEqual(cached.bytes, DECK);
});

test("a tampered or truncated file is refused, and never cached", async () => {
  const cache = memoryCache();
  const evil = DECK.slice();
  evil[100] ^= 0xff;
  for (const bad of [evil, DECK.slice(0, 512)]) {
    const lib = openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest(), "https://disks.example.test/lib/deck-0.1.0.po": bad }), cache });
    const { disks } = await lib.list();
    await assert.rejects(lib.get(disks[0]), /deck UI library.*(SHA-256|bytes)/);
    assert.equal(await cache.get(hex(DECK)), null);
  }
});

test("a cached copy that no longer matches its hash is dropped and fetched again", async () => {
  const cache = memoryCache();
  await cache.put(hex(DECK), bytes(1024, 99));
  const net = fakeFetch({ [BASE]: manifest(), "https://disks.example.test/lib/deck-0.1.0.po": DECK });
  const lib = openLibrary({ url: BASE, fetch: net, cache });
  const got = await lib.get((await lib.list()).disks[0]);
  assert.equal(got.from, "network");
  assert.deepEqual(await cache.get(hex(DECK)), DECK);
});

test("a cache hit asks the network nothing for the disk", async () => {
  const cache = memoryCache();
  await cache.put(hex(DECK), DECK);
  const net = fakeFetch({ [BASE]: manifest() });
  const lib = openLibrary({ url: BASE, fetch: net, cache });
  const got = await lib.get((await lib.list()).disks[0]);
  assert.equal(got.from, "cache");
  assert.deepEqual(net.seen, [BASE]);
});

test("the network failing with nothing cached says so; an HTTP error names its status", async () => {
  await assert.rejects(openLibrary({ url: BASE, fetch: offline, cache: memoryCache() }).list(), /can't reach/i);
  await assert.rejects(openLibrary({ url: BASE, fetch: fakeFetch({}), cache: memoryCache() }).list(), /404/);
  const lib = openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest() }), cache: memoryCache() });
  await assert.rejects(lib.get((await lib.list()).disks[0]), /deck UI library.*404/);
});

// Any failure to get a GOOD list falls back to the last good one (lead #L5),
// with when it was seen and why; each failure, once with a good list kept.
const SEEN = new Date("2026-10-19T08:30:00Z");
async function keptThen(answer) {
  const cache = memoryCache();
  await openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest() }), cache, now: () => SEEN }).list();
  return { cache, got: await openLibrary({ url: BASE, fetch: answer, cache }).list() };
}
const fallsBack = (got, why) => {
  assert.equal(got.offline, true);
  assert.equal(got.seen, SEEN.toISOString());
  assert.match(got.why, why);
  assert.equal(got.disks[0].id, "deck");
};

test("offline fallback: the network unreachable", async () => {
  fallsBack((await keptThen(offline)).got, /can't reach/i);
});

test("offline fallback: a non-2xx status", async () => {
  fallsBack((await keptThen(fakeFetch({}))).got, /answered 404/);
});

test("offline fallback: a body that isn't JSON (a captive portal's page)", async () => {
  fallsBack((await keptThen(fakeFetch({ [BASE]: "<!doctype html><title>Sign in to Wi-Fi</title>" }))).got, /isn't JSON/);
});

test("offline fallback: an unknown format", async () => {
  fallsBack((await keptThen(fakeFetch({ [BASE]: manifest(undefined, { format: 2 }) }))).got, /format 2/);
});

test("offline fallback: a list with a bad entry", async () => {
  fallsBack((await keptThen(fakeFetch({ [BASE]: manifest([entry({ sha256: "nope" })]) }))).got, /sha256/);
});

test("a bad list never replaces the good one kept", async () => {
  const { cache } = await keptThen(fakeFetch({ [BASE]: "{ broken" }));
  fallsBack(await openLibrary({ url: BASE, fetch: offline, cache }).list(), /can't reach/i);
});

test("a good list is not offline, and nothing kept means the failure is the answer", async () => {
  const got = await openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest() }), cache: memoryCache() }).list();
  assert.equal(got.offline, false);
  assert.equal(got.why, "");
  await assert.rejects(openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: "<html>" }), cache: memoryCache() }).list(), /isn't JSON/);
  await assert.rejects(openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest(undefined, { format: 2 }) }), cache: memoryCache() }).list(), /format 2/);
});

test("offlineNote says when the list was last seen", () => {
  assert.equal(offlineNote("2026-10-19T08:30:00.000Z"), "Offline: showing the library as last seen (2026-10-19).");
  assert.equal(offlineNote(""), "Offline: showing the library as last seen.");
});

test("with no storage at all (IndexedDB missing, refused or failing), it still works, uncached", async () => {
  const throwing = () => { throw new DOMException("denied", "SecurityError"); };
  const failing = () => Promise.reject(new Error("quota"));
  const brokenTx = async () => ({ transaction() { throw new DOMException("gone", "InvalidStateError"); } });
  for (const open of [undefined, throwing, failing, brokenTx]) {
    const cache = idbCache(open);
    assert.equal(await cache.get("x"), null);
    await cache.put("x", DECK); // no throw
    const lib = openLibrary({ url: BASE, fetch: fakeFetch({ [BASE]: manifest(), "https://disks.example.test/lib/deck-0.1.0.po": DECK }), cache });
    const got = await lib.get((await lib.list()).disks[0]);
    assert.equal(got.from, "network");
    assert.deepEqual(got.bytes, DECK);
  }
});

// ---- Version changes never hang a tab (lead #L8) ----------------------------

/** An indexedDB whose open() fires `event` ("blocked" or "success"). */
function fakeIdb(event) {
  const db = { closed: false, close() { this.closed = true; }, objectStoreNames: { contains: () => true } };
  return {
    db,
    opened: 0,
    open() {
      this.opened++;
      const r = { result: db };
      queueMicrotask(() => (event === "blocked" ? r.onblocked : r.onsuccess)?.({}));
      return r;
    },
  };
}

test("openLibraryDb: blocked by another tab rejects (no hang), and a later open tries again", async () => {
  await assert.rejects(openLibraryDb(fakeIdb("blocked")), /blocked/);
  const good = fakeIdb("success");
  const db = await openLibraryDb(good);
  assert.equal(db, good.db, "not the cached rejection");
  // A newer page wants to upgrade: this tab lets go, and opens afresh next time.
  db.onversionchange();
  assert.equal(db.closed, true);
  const again = fakeIdb("success");
  assert.equal(await openLibraryDb(again), again.db);
});

test("the page's own database (store.js) is let go on a version change and never hangs when blocked", async () => {
  const store = await import("../www/store.js");
  const saved = globalThis.indexedDB;
  try {
    globalThis.indexedDB = fakeIdb("blocked");
    assert.deepEqual(await store.loadFiles(), {}, "blocked: nothing remembered, no hang");
    const good = fakeIdb("success");
    globalThis.indexedDB = good;
    await store.loadFiles().catch(() => {});
    assert.ok(good.opened >= 1, "a blocked open is tried again later");
    good.db.onversionchange();
    assert.equal(good.db.closed, true);
  } finally {
    globalThis.indexedDB = saved;
  }
});

test("clear() forgets every cached disk and the last-seen list (Forget Remembered Files)", async () => {
  for (const cache of [memoryCache(), idbCache(undefined)]) {
    const net = fakeFetch({ [BASE]: manifest(), "https://disks.example.test/lib/deck-0.1.0.po": DECK });
    const lib = openLibrary({ url: BASE, fetch: net, cache });
    await lib.get((await lib.list()).disks[0]);
    await cache.clear(); // no throw, with or without storage
    assert.equal(await cache.get(hex(DECK)), null);
    await assert.rejects(openLibrary({ url: BASE, fetch: offline, cache }).list(), /can't reach/i, "no list as last seen");
  }
});

test("idbCache.clear() clears the library store", async () => {
  const calls = [];
  const store = { clear() { calls.push("clear"); return { result: undefined }; } };
  const db = { transaction(name, mode) { calls.push(`${name}:${mode}`); const t = { objectStore: () => store }; queueMicrotask(() => t.oncomplete?.()); return t; } };
  await idbCache(async () => db).clear();
  assert.deepEqual(calls, ["library:readwrite", "clear"]);
});

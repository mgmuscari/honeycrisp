// The disk library: a list of ProDOS disks (library.json, format 1) at a
// URL, each disk checked against its SHA-256 before use and kept in this
// browser by that hash, so it works offline. Nothing here runs until the
// Disk Library window opens: no request on page load.
//
// library.json, format 1 (docs/design/disk-library.md):
//   { "format": 1, "updated": "2026-10-19T00:00:00Z",
//     "disks": [ { "id": "deck", "name": "deck UI library", "kind": "library",
//                  "version": "0.1.0", "description": "...", "file": "deck-0.1.0.po",
//                  "bytes": 143360, "sha256": "<64 lower-case hex>",
//                  "needs": "honeycrisp >= 0.2.7" } ] }
// - kind: library, app or data. description and needs may be left out.
// - file: a path beside the manifest (resolved against its URL), never
//   another host and never upward.
// - Fields this format doesn't name are ignored, so a later one can add them.
// - Versions are immutable: a new version is a new file.

export const FORMAT = 1;
export const KINDS = ["library", "app", "data"];

/** Until the website session supplies the real library: a host under
 * .invalid, which never resolves (RFC 6761), so it reaches nobody. */
export const DEFAULT_URL = "https://library.honeycrisp.invalid/library.json";

const ID = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const SHA = /^[0-9a-f]{64}$/;

class LibraryError extends Error {}
const fail = (m) => { throw new LibraryError(m); };

/** A manifest's text (and its URL, which files are relative to) as
 * { updated, disks: [{ id, name, kind, version, description, file, url,
 * bytes, sha256, needs }] }; anything else throws, saying what. */
export function parseManifest(text, base) {
  let m;
  try { m = JSON.parse(text); } catch { fail("The library's list isn't JSON."); }
  if (!m || typeof m !== "object" || Array.isArray(m)) fail("That is not a library list (library.json).");
  if (m.format !== FORMAT) {
    if (Number.isInteger(m.format) && m.format > FORMAT) fail(`The library is format ${m.format}; it needs a newer Honeycrisp.`);
    fail(`The library's format is ${JSON.stringify(m.format)}; this Honeycrisp reads format ${FORMAT}.`);
  }
  if (!Array.isArray(m.disks)) fail("The library has no disks list.");
  const seen = new Set();
  const disks = m.disks.map((d, i) => {
    const who = typeof d?.id === "string" && d.id ? d.id : `disk ${i + 1}`;
    const bad = (field, why) => fail(`Library entry ${who}: ${field} ${why}.`);
    if (!d || typeof d !== "object") fail(`Library entry ${who} is not an object.`);
    const str = (field, optional = false) => {
      const v = d[field];
      if (v === undefined && optional) return "";
      if (typeof v !== "string" || (!optional && !v.trim())) bad(field, "is missing or not text");
      return v;
    };
    const id = str("id");
    if (!ID.test(id)) bad("id", "must be lower-case letters, digits, '.', '_' or '-'");
    const kind = str("kind");
    if (!KINDS.includes(kind)) bad("kind", `must be ${KINDS.join(", ")}`);
    const file = str("file");
    if (!/^[A-Za-z0-9._-]+(\/[A-Za-z0-9._-]+)*$/.test(file) || file.split("/").some((p) => p === "." || p === ".."))
      bad("file", "must be a path beside the library list");
    if (!Number.isSafeInteger(d.bytes) || d.bytes <= 0) bad("bytes", "must be a whole number above 0");
    if (typeof d.sha256 !== "string" || !SHA.test(d.sha256)) bad("sha256", "must be 64 lower-case hex digits");
    if (seen.has(id)) fail(`Library entry ${id} is listed twice.`);
    seen.add(id);
    return {
      id, name: str("name"), kind, version: str("version"), description: str("description", true),
      file, url: new URL(file, base).href, bytes: d.bytes, sha256: d.sha256, needs: str("needs", true),
    };
  });
  return { updated: typeof m.updated === "string" ? m.updated : "", disks };
}

/** "140K", "800K". */
export const sizeLabel = (n) => `${Math.round(n / 1024)}K`;

const ver = (s) => s.split(".").map((x) => parseInt(x, 10) || 0);
const older = (a, b) => { const x = ver(a), y = ver(b); for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0); return false; };

/** "" when this Honeycrisp (`have`) meets a disk's `needs`; else why not.
 * Only "honeycrisp >= X.Y.Z" is understood; anything else is shown, not
 * enforced. */
export function needsProblem(needs, have) {
  const m = /^\s*honeycrisp\s*>=\s*(\d+(?:\.\d+){0,2})\s*$/i.exec(needs ?? "");
  if (!m || !have || !older(have, m[1])) return "";
  return `Needs Honeycrisp ${m[1]} or later; this is ${have}.`;
}

/** WebCrypto's SHA-256 of `bytes`, in lower-case hex. */
export async function sha256Hex(bytes) {
  const d = new Uint8Array(await globalThis.crypto.subtle.digest("SHA-256", bytes));
  return Array.from(d, (b) => b.toString(16).padStart(2, "0")).join("");
}

// ---- The cache: by hash, in IndexedDB; nothing breaks without it ----------

/** A cache in memory (tests, and a stand-in where there's no storage). */
export function memoryCache() {
  const m = new Map();
  return { get: async (k) => m.get(k) ?? null, put: async (k, v) => { m.set(k, v); }, drop: async (k) => { m.delete(k); } };
}

/** The cache in IndexedDB (database honeycrisp-library, store "disks"):
 * a disk's bytes under its sha256, the last good list under "list:URL".
 * `idb` is the browser's indexedDB; missing, refused or failing, every
 * read is a miss and every write is dropped. */
export function idbCache(idb = globalThis.indexedDB) {
  let db = null;
  const open = () => db ??= new Promise((resolve, reject) => {
    const r = idb.open("honeycrisp-library", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("disks");
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
  const tx = async (mode, fn) => {
    const d = await open();
    return new Promise((resolve, reject) => {
      const t = d.transaction("disks", mode), req = fn(t.objectStore("disks"));
      t.oncomplete = () => resolve(req?.result);
      t.onerror = () => reject(t.error);
      t.onabort = () => reject(t.error);
    });
  };
  const safe = async (fn, miss) => { try { return idb ? await fn() : miss; } catch { return miss; } };
  return {
    get: (k) => safe(() => tx("readonly", (s) => s.get(k)).then((v) => v ?? null), null),
    put: (k, v) => safe(() => tx("readwrite", (s) => s.put(v, k)), undefined),
    drop: (k) => safe(() => tx("readwrite", (s) => s.delete(k)), undefined),
  };
}

// ---- The client ---------------------------------------------------------------

/** The library at `url`. list(): the disks (from the network, or as last
 * seen when it can't be reached: `offline` true). get(disk): its bytes,
 * from the cache or the network, checked against its sha256 either way. */
export function openLibrary({ url, fetch = globalThis.fetch.bind(globalThis), cache = idbCache() }) {
  const listKey = `list:${url}`;
  async function list() {
    let res;
    try {
      res = await fetch(url, { cache: "no-cache" });
    } catch {
      const last = await cache.get(listKey);
      if (last) return { ...parseManifest(last, url), offline: true };
      fail(`Can't reach the library at ${url}.`);
    }
    if (!res.ok) fail(`The library answered ${res.status} for ${url}.`);
    const text = await res.text();
    const parsed = parseManifest(text, url);
    await cache.put(listKey, text);
    return { ...parsed, offline: false };
  }
  async function get(disk) {
    const held = await cache.get(disk.sha256);
    if (held) {
      const b = new Uint8Array(held);
      if (b.length === disk.bytes && await sha256Hex(b) === disk.sha256) return { bytes: b, from: "cache" };
      await cache.drop(disk.sha256);
    }
    let res;
    try { res = await fetch(disk.url); } catch { fail(`${disk.name}: can't reach ${disk.url}.`); }
    if (!res.ok) fail(`${disk.name}: the library answered ${res.status} for ${disk.file}.`);
    const b = new Uint8Array(await res.arrayBuffer());
    if (b.length !== disk.bytes) fail(`${disk.name}: the file is ${b.length} bytes, the library says ${disk.bytes}; refused.`);
    if (await sha256Hex(b) !== disk.sha256) fail(`${disk.name}: the file's SHA-256 doesn't match the library's; refused.`);
    await cache.put(disk.sha256, b);
    return { bytes: b, from: "network" };
  }
  return { url, list, get };
}

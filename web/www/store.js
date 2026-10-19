// What the page remembers, all of it in this browser: settings and saved
// setups in localStorage, the visitor's files (ROM, disks, board) in
// IndexedDB. Nothing here is ever sent anywhere.

const SETTINGS = "honeycrisp.settings", SETUPS = "honeycrisp.setups";

export const DEFAULTS = {
  ram: 1152, monitor: "clean", age: "new", crt: {}, audio: {}, joystick: false, remember: true,
};

const read = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };

export function loadSettings() { return { ...DEFAULTS, ...read(SETTINGS, {}) }; }
export function saveSettings(s) { localStorage.setItem(SETTINGS, JSON.stringify(s)); }

/** Named setups, as the desktop launcher keeps them: [{name, settings}]. */
export function loadSetups() { return read(SETUPS, []); }
export function saveSetups(list) { localStorage.setItem(SETUPS, JSON.stringify(list)); }

// The database: v1 had "files" (by slot); v2 adds "library" (the disk
// library's downloads by sha256, and its last good lists).
export const DB_VERSION = 2;

/** onupgradeneeded, from any older version: the stores it lacks. */
export function upgrade(d, _oldVersion) {
  for (const name of ["files", "library"]) if (!d.objectStoreNames.contains(name)) d.createObjectStore(name);
}

let db = null;
/** The page's database, opened once (a rejected promise without storage). */
export function openDb() {
  if (db) return db;
  db = new Promise((resolve, reject) => {
    const r = indexedDB.open("honeycrisp", DB_VERSION);
    r.onupgradeneeded = (e) => upgrade(r.result, e.oldVersion);
    // A newer page in another tab is upgrading: let it.
    r.onsuccess = () => { r.result.onversionchange = () => r.result.close(); resolve(r.result); };
    r.onerror = () => reject(r.error);
  });
  return db;
}
const open = openDb;

async function tx(mode, fn) {
  const d = await open();
  return new Promise((resolve, reject) => {
    const t = d.transaction("files", mode), req = fn(t.objectStore("files"));
    t.oncomplete = () => resolve(req?.result);
    t.onerror = () => reject(t.error);
  });
}

/** slot: "rom", "disk0", "disk1" or "board"; file: {name, bytes} or {name, text}. */
export const putFile = (slot, file) => tx("readwrite", (s) => s.put(file, slot)).catch(() => {});
export const dropFile = (slot) => tx("readwrite", (s) => s.delete(slot)).catch(() => {});
export const forgetFiles = () => tx("readwrite", (s) => s.clear()).catch(() => {});
export async function loadFiles() {
  const out = {};
  for (const slot of ["rom", "disk0", "disk1", "board"]) {
    try { const f = await tx("readonly", (s) => s.get(slot)); if (f) out[slot] = f; } catch { /* private mode */ }
  }
  return out;
}

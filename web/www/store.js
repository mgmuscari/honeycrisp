// What the page remembers, all of it in this browser: settings and saved
// setups in localStorage, the visitor's files (ROM, disks, board) in
// IndexedDB. Nothing here is ever sent anywhere.

const SETTINGS = "honeycrisp.settings", SETUPS = "honeycrisp.setups";

export const DEFAULTS = {
  ram: 1152, accel: "none", monitor: "clean", age: "new", crt: {}, audio: {}, joystick: false, remember: true,
  driveVolume: 50, // the hard disks' sound, 0-100% (50: as tuned)
  drivePlace: null, // where they're heard from (core's drive_places); null: never chosen, the core's default
};

const read = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };

export function loadSettings() { return { ...DEFAULTS, ...read(SETTINGS, {}) }; }
export function saveSettings(s) { localStorage.setItem(SETTINGS, JSON.stringify(s)); }

/** Named setups, as the desktop launcher keeps them: [{name, settings}]. */
export function loadSetups() { return read(SETUPS, []); }
export function saveSetups(list) { localStorage.setItem(SETUPS, JSON.stringify(list)); }

let db = null;
function open() {
  if (db) return db;
  // A failed open isn't kept (the next one tries again); blocked fails
  // rather than waiting; a newer page's upgrade is let through.
  db = new Promise((resolve, reject) => {
    const r = indexedDB.open("honeycrisp", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("files");
    r.onsuccess = () => {
      const d = r.result;
      d.onversionchange = () => { d.close(); db = null; };
      resolve(d);
    };
    r.onerror = () => reject(r.error);
    r.onblocked = () => reject(new Error("the page's database is blocked by another tab"));
  }).catch((e) => { db = null; throw e; });
  return db;
}

async function tx(mode, fn) {
  const d = await open();
  return new Promise((resolve, reject) => {
    const t = d.transaction("files", mode), req = fn(t.objectStore("files"));
    t.oncomplete = () => resolve(req?.result);
    t.onerror = () => reject(t.error);
    // A quota failure at commit aborts the transaction after the put itself
    // succeeded: an abort, no error (scsi mailbox #41, the verifier's).
    t.onabort = () => reject(t.error ?? new DOMException("the browser abandoned the save", "AbortError"));
  });
}

/** slot: "rom", "disk0", "disk1" or "board"; file: {name, bytes} or {name, text}. */
export const putFile = (slot, file) => tx("readwrite", (s) => s.put(file, slot)).catch(() => {});
/** A hard disk ("hd0".."hd6", by SCSI ID) or the SCSI card's ROM ("scsirom"):
 * {name, format, bytes}. Unlike putFile its promise rejects, so a failure
 * (a full quota, most likely: a hard disk is big) is shown, never lost. */
export const putHd = (slot, file) => tx("readwrite", (s) => s.put(file, slot));
/** The keys hard disks live under: one per SCSI ID, chosen once (#4). */
export const HD_SLOTS = ["hd0", "hd1", "hd2", "hd3", "hd4", "hd5", "hd6"];
export const dropFile = (slot) => tx("readwrite", (s) => s.delete(slot)).catch(() => {});
export const forgetFiles = () => tx("readwrite", (s) => s.clear()).catch(() => {});
export async function loadFiles() {
  const out = {};
  for (const slot of ["rom", "disk0", "disk1", "board", "scsirom", ...HD_SLOTS]) {
    try { const f = await tx("readonly", (s) => s.get(slot)); if (f) out[slot] = f; } catch { /* private mode */ }
  }
  return out;
}

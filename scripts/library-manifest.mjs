// The disk library's library.json, as scripts/pack-disk.sh edits it: the
// current list (or none), plus one disk, gives the new list. Checked with
// the page's own parser (web/www/library.js), so the script never writes a
// list the page can't read. Versions are immutable.
//
//   node scripts/library-manifest.mjs CURRENT|- OUT ENTRY.json
//     CURRENT: the current library.json, or - for none (a new library).
//     ENTRY.json: { id, version, bytes, sha256, name?, kind?, description?, needs? }
//   Prints the action (add, replace, same) and writes OUT.
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { parseManifest, FORMAT } from "../web/www/library.js";

const BASE = "https://library.invalid/library.json";
const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$/;

/** The entry's file: `disks/ID-VERSION.po` beside library.json, a new file for
 * every version (library.json, at the root, is the only mutable object). */
export function diskEntry({ id, version, bytes, sha256 }) {
  return { id, version, file: `disks/${id}-${version}.po`, bytes, sha256 };
}

const parts = (v) => v.split(/[.-]/).slice(0, 3).map(Number);
function compare(a, b) {
  const x = parts(a), y = parts(b);
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
  return 0;
}

/** The new list: { action: "add" | "replace" | "same", previous, text }.
 * Throws on a current list the page can't read, a version already
 * published with other bytes, or one older than the listed one. */
export function planManifest(currentText, disk, now = new Date()) {
  if (!VERSION.test(disk.version ?? "")) throw new Error(`version ${JSON.stringify(disk.version)} isn't MAJOR.MINOR.PATCH`);
  let cur = { format: FORMAT, updated: "", disks: [] };
  if (currentText != null) {
    try { parseManifest(currentText, BASE); } catch (e) { throw new Error(`the current library.json won't do: ${e.message}`); }
    cur = JSON.parse(currentText);
  }
  const at = cur.disks.findIndex((d) => d.id === disk.id);
  const previous = at >= 0 ? cur.disks[at] : null;
  if (previous) {
    if (previous.version === disk.version) {
      if (previous.sha256 !== disk.sha256 || previous.bytes !== disk.bytes)
        throw new Error(`${disk.id} ${disk.version} is already published with another SHA-256; versions are immutable, so publish a new version`);
      return { action: "same", previous, text: currentText };
    }
    if (compare(previous.version, disk.version) > 0) throw new Error(`the library lists ${disk.id} ${previous.version}, newer than ${disk.version}`);
  }
  // What wasn't given comes from the version it replaces; a field this
  // script doesn't know (a later format's) is kept as it was.
  const given = Object.fromEntries(Object.entries(disk).filter(([, v]) => v !== undefined && v !== null));
  const entry = { ...(previous ?? {}), name: disk.id, kind: "library", description: "", needs: "", ...pick(previous), ...given };
  const ordered = { id: entry.id, name: entry.name, kind: entry.kind, version: entry.version, description: entry.description,
    file: entry.file, bytes: entry.bytes, sha256: entry.sha256, needs: entry.needs };
  for (const [k, v] of Object.entries(entry)) if (!(k in ordered)) ordered[k] = v;
  const disks = [...cur.disks];
  if (at >= 0) disks[at] = ordered; else disks.push(ordered);
  const next = { ...cur, format: FORMAT, updated: now.toISOString(), disks };
  const text = JSON.stringify(next, null, 1) + "\n";
  const parsed = parseManifest(text, BASE, "999.0.0");
  const mine = parsed.disks.find((d) => d.id === disk.id);
  if (mine.problem && /kind/.test(mine.problem)) throw new Error(`kind ${JSON.stringify(entry.kind)}: ${mine.problem}`);
  return { action: previous ? "replace" : "add", previous, text };
}

const pick = (p) => p ? Object.fromEntries(["name", "kind", "description", "needs"].filter((k) => p[k] !== undefined).map((k) => [k, p[k]])) : {};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [current, out, entryFile] = process.argv.slice(2);
  try {
    const disk = JSON.parse(readFileSync(entryFile, "utf8"));
    const p = planManifest(current === "-" ? null : readFileSync(current, "utf8"), { ...disk, ...diskEntry(disk) });
    writeFileSync(out, p.text);
    console.log(p.action + (p.previous ? ` ${p.previous.version}` : ""));
  } catch (e) {
    console.error(`library-manifest: ${e.message}`);
    process.exit(1);
  }
}

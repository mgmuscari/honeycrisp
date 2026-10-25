// Hard disks on the Apple II SCSI Card: the page's rules, said before the
// core (attach_hd, blank_hd) is asked. A disk's key is its SCSI ID
// ("hd0".."hd6", store.HD_SLOTS) and it keeps it: Remove leaves a gap,
// Attach takes the lowest free ID (docs/reviews/scsi-hard-disk-mailbox.md #4).
import { volumeProblem } from "./blank.js";

export const IDS = [0, 1, 2, 3, 4, 5, 6];
export const slotFor = (id) => `hd${id}`;

/** The lowest free SCSI ID in `files`, or null when all seven are taken. */
export function freeId(files) {
  return IDS.find((i) => !files[slotFor(i)]) ?? null;
}

/** The IDs holding a disk, in order. */
export const attached = (files) => IDS.filter((i) => files[slotFor(i)]);

/** Is this file a hard disk rather than a floppy or a ROM? By its name,
 * then by size (bigger than any floppy, with or without a 2IMG header). */
export function looksLikeHd(name, size) {
  if (/\.(hda|hdv|img)$/i.test(name)) return true;
  if (/\.(po|2mg|2img)$/i.test(name)) return size > 819_264;
  return false;
}

/** A blank disk's partition names from one name: itself alone, or
 * numbered (WORK1, WORK2, ...) within ProDOS's 15 characters. */
export function partitionNames(base, parts) {
  if (parts === 1) return [base];
  return Array.from({ length: parts }, (_, i) => {
    const n = String(i + 1);
    return base.slice(0, 15 - n.length) + n;
  });
}

/** "" if `base` makes valid names for `parts` partitions, else what's wrong. */
export function namesProblem(base, parts) {
  for (const n of partitionNames(base, parts)) {
    const p = volumeProblem(n);
    if (p) return p;
  }
  return "";
}

export const fileName = (base) => `${base}.hda`;

const mb = (bytes) => (bytes / 1_048_576).toFixed(1);
/** Above this, the page says how big a hard disk is before keeping it. */
export const BIG = 64 * 1_048_576;

/** What the page says before remembering a big disk (null: say nothing). */
export function storingNote(name, bytes) {
  return bytes > BIG ? `Remembering ${name} (${mb(bytes)} MB) in this browser...` : null;
}

/** What the page says when remembering failed: never swallowed (#9a). */
export function failedNote(name, bytes, err) {
  return `Couldn't remember ${name} (${mb(bytes)} MB) in this browser: ${err?.message ?? err}. It's still attached; save a copy to keep it.`;
}

/** A disk's form in words, as the window and notes say it. */
export const WORDS = { hda: "partitioned disk", raw: "raw disk (no partition map)", hdv: "ProDOS volume", "2mg": "2IMG volume" };
export const words = (format) => WORDS[format] ?? "disk";

/** Reviewer #54.1: a drive changes only with the power off. While the
 * machine runs, `files` is what the next power-on attaches and `live` (by
 * ID; null when off) is what's on the card's bus now; where they differ, a
 * change waits for the restart. */
export function changes(files, live) {
  if (!live) return [];
  return IDS.map((id) => ({ id, now: live[id] ?? null, next: files[slotFor(id)] ?? null }))
    .filter((c) => c.now !== c.next);
}

/** One waiting change in words. */
export function changeWords({ id, now, next }) {
  const when = "at the next restart";
  if (now && next) return `ID ${id}: ${next.name} replaces ${now.name} ${when}`;
  return next ? `ID ${id}: ${next.name} goes on ${when}` : `ID ${id}: ${now.name} comes off ${when}`;
}

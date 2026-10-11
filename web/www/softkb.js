// The phone's own keyboard, for the IIgs. Phone keyboards send no usable
// key events (Android reports most keys as "Unidentified"), only changes to
// a text field. So a hidden field holds a fixed BASE; after each change the
// difference from BASE is sent as keystrokes (backspaces, then text) and the
// field goes back to BASE. Autocorrect replacing a word arrives as
// backspaces and the new word, as it would from a person.

/** What the field holds between changes: something to backspace over. */
export const BASE = " ".repeat(8);

/** From the field's value before (`was`) to now (`now`): how many
 *  backspaces, then what text, turn one into the other. */
export function change(was, now) {
  let same = 0;
  while (same < was.length && same < now.length && was[same] === now[same]) same++;
  return { back: was.length - same, text: now.slice(same) };
}

const FOLD = { "‘": "'", "’": "'", "“": '"', "”": '"', "–": "-", "—": "-", "…": "...", " ": " " };

/** Text → the bytes the IIgs keyboard sends. Return and Tab as their
 *  keys; phone punctuation folded to ASCII; anything else dropped. With
 *  `ctrl`, the first letter becomes its control code. */
export function bytesFor(text, { ctrl = false } = {}) {
  const out = [];
  for (const ch of [...text].flatMap((c) => [...(FOLD[c] ?? c)])) {
    let b = ch === "\n" || ch === "\r" ? 0x0D : ch === "\t" ? 0x09 : ch.codePointAt(0);
    if (b > 0x7E || (b < 0x20 && b !== 0x0D && b !== 0x09)) continue;
    if (ctrl && /[a-z]/i.test(ch)) { b = ch.toUpperCase().charCodeAt(0) & 0x1F; ctrl = false; }
    out.push(b);
  }
  return out;
}

/** The key row's keys: the bytes the desktop's keyboard sends for them. */
export const SPECIAL = { esc: 0x1B, tab: 0x09, ret: 0x0D, del: 0x7F, left: 0x08, right: 0x15, up: 0x0B, down: 0x0A, ctrlc: 0x03 };

/** Wire `field` (a textarea) so whatever the phone's keyboard does to it
 *  becomes keystrokes through `send(byte)`. `sticky()` reports whether a
 *  one-shot Control is armed, and is told when it's used. */
export function attach(field, send, sticky = { ctrl: () => false, used: () => {} }) {
  let composing = false;
  const reset = () => { field.value = BASE; field.setSelectionRange(BASE.length, BASE.length); };
  const flush = () => {
    if (composing) return;
    const { back, text } = change(BASE, field.value);
    for (let i = 0; i < back; i++) send(SPECIAL.del);
    const ctrl = sticky.ctrl();
    const bytes = bytesFor(text, { ctrl });
    if (ctrl && bytes.length) sticky.used();
    for (const b of bytes) send(b);
    reset();
  };
  field.addEventListener("compositionstart", () => { composing = true; });
  field.addEventListener("compositionend", () => { composing = false; flush(); });
  field.addEventListener("input", flush);
  field.addEventListener("focus", reset);
  // A caret moved off the end would make the next change look like a deletion.
  field.addEventListener("selectionchange", () => {
    if (!composing && field.selectionStart !== field.value.length) field.setSelectionRange(field.value.length, field.value.length);
  });
  reset();
}

/** The ADB modifier bits ($C025) the key row's modifiers set. */
export const MOD = { shift: 0x01, ctrl: 0x02, option: 0x40, cmd: 0x80 };

/** Key chords on a touch screen, where nothing is held: a tapped modifier
 * is armed for the next key ("once") and modifiers stack; a long-pressed
 * one is "locked", held across keys until tapped. Any other key can be
 * long-pressed to hold it down, and tapped to let go. */
export class Chord {
  constructor() { this.mods = new Map(); this.held = new Set(); }
  state(m) { return this.mods.get(m) ?? "off"; }
  tap(m) { this.mods.set(m, this.state(m) === "off" ? "once" : "off"); }
  long(m) { this.mods.set(m, this.state(m) === "locked" ? "off" : "locked"); }
  /** The bits held now. */
  bits() { let b = 0; for (const [m, s] of this.mods) if (s !== "off") b |= MOD[m]; return b; }
  /** A key went out with the chord: the one-shot modifiers let go. */
  resolve() { for (const [m, s] of this.mods) if (s === "once") this.mods.set(m, "off"); }
  /** Hold a key down, or let it go; true if it's held now. */
  holdToggle(k) { if (this.held.has(k)) { this.held.delete(k); return false; } this.held.add(k); return true; }
}

/** Keystrokes to the IIgs keyboard, whose latch holds one key. A burst
 * (autocomplete, a paste) waits for each key to be read before the next,
 * so none is lost. But as on a real keyboard, a key isn't held back
 * forever: Ctrl-C goes straight in (a running program only looks for
 * that), and a key left unread for `patience` frames is overwritten. */
export class KeyFeeder {
  constructor(patience = 30) { this.q = []; this.patience = patience; this.since = null; this.mods = null; }
  push(b, m) { this.q.push({ b, m }); }
  clear() { this.q.length = 0; this.since = null; this.mods = null; }
  /** The next key to put in the latch now, if any. `waiting`: the last
   *  one is still unread; `now`: a frame count. */
  next(waiting, now) {
    if (!this.q.length) return null;
    const head = this.q[0];
    const stale = this.since !== null && now - this.since >= this.patience;
    if (waiting && head.b !== 0x03 && !stale) return null;
    this.q.shift();
    this.since = now;
    this.mods = head.m;
    return head;
  }
  /** The modifiers to hold for the key in the latch, or null once read. */
  latchMods(waiting) {
    if (!waiting) this.mods = null;
    return this.mods;
  }
}

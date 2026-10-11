// The phone keyboard's text field → IIgs keystrokes (web/www/softkb.js).
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { BASE, change, bytesFor, SPECIAL } from "../www/softkb.js";

test("typed text past the base is sent; the field is reset to the base", () => {
  assert.deepEqual(change(BASE, BASE + "ab"), { back: 0, text: "ab" });
  assert.deepEqual(change(BASE, BASE), { back: 0, text: "" });
});

test("a field shorter than the base is that many backspaces", () => {
  assert.deepEqual(change(BASE, BASE.slice(1)), { back: 1, text: "" });
  assert.deepEqual(change(BASE, ""), { back: BASE.length, text: "" });
});

test("an autocorrected word is backspaces then the replacement", () => {
  // The field held BASE + "teh"; the keyboard replaced "teh" with "the".
  // Only from the first difference: the shared "t" stays.
  assert.deepEqual(change(BASE + "teh", BASE + "the"), { back: 2, text: "he" });
  // Only what differs is resent: a shared prefix stays.
  assert.deepEqual(change(BASE + "pri", BASE + "print"), { back: 0, text: "nt" });
});

test("characters become the bytes the IIgs keyboard sends", () => {
  assert.deepEqual(bytesFor("Hi 1+2"), [0x48, 0x69, 0x20, 0x31, 0x2B, 0x32]);
  assert.deepEqual(bytesFor("\n"), [0x0D], "Return");
  assert.deepEqual(bytesFor("\t"), [0x09], "Tab");
});

test("phone punctuation is folded to ASCII; anything else is dropped", () => {
  // Smart quotes and dashes that phone keyboards substitute.
  assert.deepEqual(bytesFor("“q” ‘s’ a–b—c…"), [...Buffer.from("\"q\" 's' a-b-c...")]);
  assert.deepEqual(bytesFor("café\u{1F600}"), [...Buffer.from("caf")]);
});

test("Control turns a letter into its control code, once", () => {
  assert.deepEqual(bytesFor("c", { ctrl: true }), [0x03]);
  assert.deepEqual(bytesFor("C", { ctrl: true }), [0x03]);
  assert.deepEqual(bytesFor("cc", { ctrl: true }), [0x03, 0x63], "sticky for one key only");
});

test("the key row's keys are the desktop's bytes", () => {
  assert.equal(SPECIAL.esc, 0x1B);
  assert.equal(SPECIAL.tab, 0x09);
  assert.equal(SPECIAL.ret, 0x0D);
  assert.equal(SPECIAL.del, 0x7F);
  assert.deepEqual([SPECIAL.left, SPECIAL.right, SPECIAL.up, SPECIAL.down], [0x08, 0x15, 0x0B, 0x0A]);
  assert.equal(SPECIAL.ctrlc, 0x03);
});

import { Chord, MOD } from "../www/softkb.js";

test("a tapped modifier is armed for the next key, then released", () => {
  const c = new Chord();
  c.tap("ctrl");
  assert.equal(c.state("ctrl"), "once");
  assert.equal(c.bits(), MOD.ctrl);
  c.resolve(); // a key went out with it
  assert.equal(c.state("ctrl"), "off");
  assert.equal(c.bits(), 0);
});

test("tapped modifiers stack into one chord", () => {
  const c = new Chord();
  c.tap("ctrl"); c.tap("cmd");
  assert.equal(c.bits(), MOD.ctrl | MOD.cmd, "Control-Open-Apple, for Reset or Esc");
  c.resolve();
  assert.equal(c.bits(), 0);
});

test("tapping an armed modifier again disarms it", () => {
  const c = new Chord();
  c.tap("option"); c.tap("option");
  assert.equal(c.state("option"), "off");
});

test("a long-pressed modifier stays held across keys until tapped", () => {
  const c = new Chord();
  c.long("shift");
  assert.equal(c.state("shift"), "locked");
  c.resolve(); c.resolve();
  assert.equal(c.bits(), MOD.shift, "still held");
  c.tap("shift");
  assert.equal(c.state("shift"), "off");
});

test("a locked modifier and a one-shot one: the key releases only the one-shot", () => {
  const c = new Chord();
  c.long("cmd"); c.tap("ctrl");
  c.resolve();
  assert.equal(c.bits(), MOD.cmd);
});

test("a long-pressed key is held down until tapped", () => {
  const c = new Chord();
  assert.equal(c.holdToggle("left"), true, "now held");
  assert.deepEqual([...c.held], ["left"]);
  assert.equal(c.holdToggle("left"), false, "released");
  assert.deepEqual([...c.held], []);
});

test("the modifier bits are the ADB's", () => {
  assert.deepEqual(MOD, { shift: 0x01, ctrl: 0x02, option: 0x40, cmd: 0x80 });
});

import { KeyFeeder } from "../www/softkb.js";

test("a burst goes out one key at a time, each once the last was read", () => {
  const f = new KeyFeeder();
  f.push(0x41, 0); f.push(0x42, 0);
  assert.deepEqual(f.next(false, 0), { b: 0x41, m: 0 });
  assert.equal(f.next(true, 1), null, "A not read yet: B waits");
  assert.deepEqual(f.next(false, 2), { b: 0x42, m: 0 });
  assert.equal(f.next(false, 3), null, "empty");
});

test("Ctrl-C never waits: it goes straight to the latch, as a real keyboard's would", () => {
  const f = new KeyFeeder();
  f.push(0x0D, 0); f.push(0x03, 0x02);
  f.next(false, 0); // Return, which a running program never reads
  assert.deepEqual(f.next(true, 1), { b: 0x03, m: 0x02 }, "over the unread Return");
});

test("a key left unread is overwritten after a while, so nothing starves", () => {
  const f = new KeyFeeder(30);
  f.push(0x41, 0); f.push(0x42, 0);
  f.next(false, 0);
  assert.equal(f.next(true, 29), null, "still waiting");
  assert.deepEqual(f.next(true, 30), { b: 0x42, m: 0 }, "a real keyboard would have replaced it by now");
});

test("the modifiers of the key in the latch are held until it's read", () => {
  const f = new KeyFeeder();
  f.push(0x41, 0x80);
  f.next(false, 0);
  assert.equal(f.latchMods(true), 0x80, "unread: Open-Apple still held");
  assert.equal(f.latchMods(false), null, "read: let go");
});

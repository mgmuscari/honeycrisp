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

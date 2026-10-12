// The phone tutorial (web/www/tutorial.js): short steps that cover every
// control the phone layout adds. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { STEPS } from "../www/tutorial.js";

const all = STEPS.map((s) => [s.title, ...s.lines].join(" ")).join(" ").toLowerCase();

test("every step has a title and a few short lines", () => {
  assert.ok(STEPS.length >= 5 && STEPS.length <= 8, `${STEPS.length} steps`);
  for (const s of STEPS) {
    assert.ok(s.title && s.lines.length >= 1 && s.lines.length <= 4, s.title);
    for (const l of s.lines) assert.ok(l.length <= 160, `too long a paragraph: ${l}`);
  }
});

test("it covers powering on, typing, the key row, chords, the mouse and the menu", () => {
  for (const want of ["power on", "keyboard", "return", "ctrl-c", "long-press", "chord", "tap the screen", "menu", "help"]) {
    assert.ok(all.includes(want), `no mention of "${want}"`);
  }
});

test("it names every key on the key row", () => {
  const html = readFileSync(new URL("../www/index.html", import.meta.url), "utf8");
  const keys = [...html.matchAll(/data-key="([a-z]+)"/g)].map((m) => m[1]);
  const names = { cmd: "open-apple", ret: "return", left: "arrow", right: "arrow", up: "arrow", down: "arrow", ctrlc: "ctrl-c" };
  for (const k of keys) assert.ok(all.includes(names[k] ?? k), `the key row's ${k} isn't explained`);
});

test("it uses only characters the pixel font draws", () => {
  for (const s of STEPS) for (const t of [s.title, ...s.lines]) assert.match(t, /^[\x20-\x7E]*$/, t);
});

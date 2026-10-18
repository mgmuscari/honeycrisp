// The machine's window (web/www/frame.js): where it opens, how it moves
// and resizes, how the picture scales in it, and what it remembers.
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { SCREEN_W, SCREEN_H, MIN, scale, defaultRect, clampRect, resizeRect, resizeTo, loadRect, saveRect, forgetRect, KEY } from "../www/frame.js";

// A desktop at a common size: the menu bar's 24px off the top, the icon
// column's 128px (plus its 12px margin) off the right; the chrome is the
// window's title, info bar, buttons and hint, about what --u = 2 lays out.
const desk = (w, h) => ({ x: 0, y: 0, w: w - 140, h: h - 24 });
const chrome = { w: 4, h: 150 };
const inside = (r, b) => r.x >= b.x && r.y >= b.y && r.x + r.w <= b.x + b.w && r.y + r.h <= b.y + b.h;

test("the picture fills its box at the screen's aspect, whole device pixels when that costs little", () => {
  assert.equal(scale(704, 464, 1), 1);
  assert.equal(scale(1408, 928, 1), 2);
  // 1.05x on a 1x display: 1x, crisp, loses under a quarter.
  assert.equal(scale(740, 488, 1), 1);
  // 1.6x on a 1x display: whole pixels would lose too much; it stays 1.6x.
  assert.ok(Math.abs(scale(1126.4, 742.4, 1) - 1.6) < 1e-9);
  // 1.3x on a 2x display is 2.6 device pixels: 2 of them (1x CSS) loses
  // 23%, under a quarter, so it is crisp at 1x.
  assert.equal(scale(915.2, 603.2, 2), 1);
  // From 3 device pixels up, whole ones always lose under a quarter.
  assert.equal(scale(704 * 1.9, 464 * 1.9, 2), 1.5);
  // Limited by the narrower side.
  assert.equal(scale(2000, 464, 1), 1);
  // Not crisp (a window the visitor sized): exactly what fits.
  assert.ok(Math.abs(scale(740, 488, 1, false) - 740 / 704) < 1e-9);
  // ...but within a hundredth of whole device pixels, whole ones.
  assert.equal(scale(705, 465, 1, false), 1);
  // ...and never past the box: half a pixel short stays short.
  assert.ok(scale(703.5, 463.7, 2, false) * 704 <= 703.5);
  // Never below a tenth, however small the box.
  assert.ok(scale(10, 10, 1) >= 0.1);
});

for (const [w, h] of [[1280, 800], [1440, 900], [1920, 1080], [1280, 720], [1024, 700]]) {
  test(`at ${w}x${h} the window opens inside the desktop, clear of the icons, hugging its picture`, () => {
    for (const dpr of [1, 2]) {
      const b = desk(w, h);
      const r = defaultRect(b, chrome, dpr);
      assert.ok(inside(r, b), `${dpr}x: ${JSON.stringify(r)} outside ${JSON.stringify(b)}`);
      assert.ok(r.w >= MIN.w && r.h >= MIN.h, JSON.stringify(r));
      const s = (r.w - chrome.w) / SCREEN_W;
      assert.ok(Math.abs((r.h - chrome.h) / SCREEN_H - s) < 0.01, `${dpr}x: not the screen's aspect: ${JSON.stringify(r)}`);
      // As big as the crisp scale allows: the next whole device pixel wouldn't fit.
      const room = Math.min((b.w - 2 * 16 - chrome.w) / SCREEN_W, (b.h - 2 * 16 - chrome.h) / SCREEN_H);
      assert.ok(s <= room + 1e-9 && s >= room * 0.75, `${dpr}x: scale ${s} of room ${room}`);
    }
  });
}

test("a window too big, too small or off the desktop comes back to it", () => {
  const b = desk(1280, 800);
  const huge = clampRect({ x: -50, y: -50, w: 5000, h: 5000 }, b);
  assert.ok(inside(huge, b), JSON.stringify(huge));
  const tiny = clampRect({ x: 100, y: 100, w: 10, h: 10 }, b);
  assert.deepEqual([tiny.w, tiny.h], [MIN.w, MIN.h]);
  // Dragged mostly off the right: its title bar stays where it can be grabbed.
  const off = clampRect({ x: 2000, y: 900, w: 600, h: 400 }, b);
  assert.ok(off.x <= b.x + b.w - 80 && off.y <= b.y + b.h - 40 && off.y >= b.y, JSON.stringify(off));
  // In range, it is left alone.
  assert.deepEqual(clampRect({ x: 30, y: 40, w: 600, h: 500 }, b), { x: 30, y: 40, w: 600, h: 500 });
});

test("resizing by an edge or corner moves only that edge, and stops at the minimum", () => {
  const r = { x: 100, y: 100, w: 600, h: 500 };
  assert.deepEqual(resizeRect(r, "se", 40, 30), { x: 100, y: 100, w: 640, h: 530 });
  assert.deepEqual(resizeRect(r, "e", 40, 30), { x: 100, y: 100, w: 640, h: 500 });
  assert.deepEqual(resizeRect(r, "s", 40, 30), { x: 100, y: 100, w: 600, h: 530 });
  assert.deepEqual(resizeRect(r, "w", 40, 0), { x: 140, y: 100, w: 560, h: 500 });
  assert.deepEqual(resizeRect(r, "nw", -20, -10), { x: 80, y: 90, w: 620, h: 510 });
  // Shrunk past the minimum from the left: the right edge stays put.
  const s = resizeRect(r, "w", 1000, 0);
  assert.equal(s.w, MIN.w);
  assert.equal(s.x + s.w, r.x + r.w);
  const n = resizeRect(r, "n", 0, 1000);
  assert.equal(n.h, MIN.h);
  assert.equal(n.y + n.h, r.y + r.h);
});

function memoryStore() {
  const m = new Map();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k), m };
}
const broken = { getItem() { throw new Error("denied"); }, setItem() { throw new Error("denied"); }, removeItem() { throw new Error("denied"); } };

test("the window's place is remembered, and forgotten on request", () => {
  const s = memoryStore();
  assert.equal(loadRect(s), null);
  saveRect(s, { x: 10, y: 20, w: 700, h: 600 });
  assert.deepEqual(loadRect(s), { x: 10, y: 20, w: 700, h: 600 });
  forgetRect(s);
  assert.equal(loadRect(s), null);
});

test("without storage, or with junk in it, nothing is remembered and nothing throws", () => {
  assert.equal(loadRect(broken), null);
  assert.doesNotThrow(() => saveRect(broken, { x: 1, y: 2, w: 3, h: 4 }));
  assert.doesNotThrow(() => forgetRect(broken));
  assert.equal(loadRect(null), null);
  assert.doesNotThrow(() => saveRect(undefined, { x: 1, y: 2, w: 3, h: 4 }));
  const s = memoryStore();
  for (const junk of ["{", "null", "[]", '{"x":1}', '{"x":"a","y":0,"w":500,"h":400}', '{"x":0,"y":0,"w":-5,"h":400}']) {
    s.setItem(KEY, junk);
    assert.equal(loadRect(s), null, junk);
  }
});

// Resizing as the visitor drags (resizeTo): free, no aspect. The dragged
// edges go where the pointer goes, stopping at the desktop and the
// minimum; the others stay put. The picture fits inside, letterboxed.
const right = (r) => r.x + r.w, bottom = (r) => r.y + r.h;
const start = { x: 40, y: 30, w: 704 + chrome.w, h: 464 + chrome.h };

test("an edge goes where it's dragged, the other side unchanged: no aspect", () => {
  const b = desk(1920, 1080);
  assert.deepEqual(resizeTo(start, "e", 200, 0, b), { ...start, w: start.w + 200 });
  assert.deepEqual(resizeTo(start, "e", -100, 0, b), { ...start, w: start.w - 100 });
  assert.deepEqual(resizeTo(start, "s", 0, 90, b), { ...start, h: start.h + 90 });
  assert.deepEqual(resizeTo(start, "se", 50, -40, b), { ...start, w: start.w + 50, h: start.h - 40 });
  assert.deepEqual(resizeTo(start, "w", -20, 0, b), { ...start, x: start.x - 20, w: start.w + 20 });
  assert.deepEqual(resizeTo(start, "n", 0, 10, b), { ...start, y: start.y + 10, h: start.h - 10 });
});

test("dragging the left or top edge past the desktop stops it there; the far edges stay put", () => {
  const b = desk(1920, 1080);
  const n = resizeTo(start, "nw", -500, -500, b);
  assert.deepEqual([n.x, n.y], [b.x, b.y]);
  assert.equal(right(n), right(start)); assert.equal(bottom(n), bottom(start));
});

test("dragging the right or bottom edge past the desktop stops it there", () => {
  const b = desk(1280, 800);
  const r = resizeTo(start, "se", 3000, 3000, b);
  assert.deepEqual([r.x, r.y, right(r), bottom(r)], [start.x, start.y, b.x + b.w, b.y + b.h]);
});

test("shrinking stops at the minimum, the far edges staying put; another window's minimum can be given", () => {
  const b = desk(1920, 1080);
  const r = resizeTo(start, "nw", 2000, 2000, b);
  assert.deepEqual([r.w, r.h], [MIN.w, MIN.h]);
  assert.equal(right(r), right(start)); assert.equal(bottom(r), bottom(start));
  const small = resizeTo(start, "se", -2000, -2000, b, { w: 200, h: 120 });
  assert.deepEqual([small.w, small.h], [200, 120]);
});

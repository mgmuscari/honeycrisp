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

// Resizing as the visitor drags (resizeTo): what they let go of is what
// they get, the picture's aspect kept, the edges not dragged staying put.
const right = (r) => r.x + r.w, bottom = (r) => r.y + r.h;
const aspectOk = (r) => Math.abs((r.w - chrome.w) / SCREEN_W - (r.h - chrome.h) / SCREEN_H) < 0.01;
const start = { x: 40, y: 30, w: 704 + chrome.w, h: 464 + chrome.h };

test("dragging a side edge grows the window by that edge, the other side following at the picture's aspect", () => {
  const b = desk(1920, 1080);
  const e = resizeTo(start, "e", 200, 0, chrome, b, 1);
  assert.equal(e.x, start.x); assert.equal(e.y, start.y);
  assert.ok(Math.abs(right(e) - (right(start) + 200)) <= 1, `e: ${JSON.stringify(e)}`);
  assert.ok(e.h > start.h && aspectOk(e), `e: ${JSON.stringify(e)}`);
  const s = resizeTo(start, "s", 0, 100, chrome, b, 1);
  assert.equal(s.x, start.x); assert.equal(s.y, start.y);
  assert.ok(Math.abs(bottom(s) - (bottom(start) + 100)) <= 1, `s: ${JSON.stringify(s)}`);
  assert.ok(s.w > start.w && aspectOk(s), `s: ${JSON.stringify(s)}`);
});

test("dragging the left or top edge past the desktop stops it there; the far edges stay put", () => {
  const b = desk(1920, 1080);
  const w = resizeTo(start, "w", -500, 0, chrome, b, 1);
  assert.ok(w.x >= b.x, JSON.stringify(w));
  assert.equal(right(w), right(start), `the right edge moved: ${JSON.stringify(w)}`);
  assert.equal(w.y, start.y);
  const n = resizeTo(start, "nw", -500, -500, chrome, b, 1);
  assert.ok(n.x >= b.x && n.y >= b.y, JSON.stringify(n));
  assert.equal(right(n), right(start)); assert.equal(bottom(n), bottom(start), JSON.stringify(n));
});

test("a drag past what the desktop can hold stops at its edge, the window still on it and at the aspect", () => {
  const b = desk(1280, 800);
  for (const edges of ["e", "s", "se", "w", "n", "nw", "ne", "sw"]) {
    const r = resizeTo(start, edges, edges.includes("w") ? -3000 : 3000, edges.includes("n") ? -3000 : 3000, chrome, b, 1);
    assert.ok(inside(r, b), `${edges}: ${JSON.stringify(r)}`);
    assert.ok(aspectOk(r) || r.w === MIN.w || r.h === MIN.h, `${edges}: ${JSON.stringify(r)}`);
    if (!edges.includes("w")) assert.equal(r.x, start.x, `${edges} moved x`);
    if (!edges.includes("n")) assert.equal(r.y, start.y, `${edges} moved y`);
  }
});

test("shrinking stops at the minimum, the far edges staying put", () => {
  const b = desk(1920, 1080);
  const r = resizeTo(start, "nw", 2000, 2000, chrome, b, 1);
  assert.ok(r.w >= MIN.w && r.h >= MIN.h, JSON.stringify(r));
  assert.equal(right(r), right(start)); assert.equal(bottom(r), bottom(start));
});

test("a window wider than its picture (as 0.2.0 left it) never shrinks when an edge is dragged out", () => {
  const b = desk(1920, 1080);
  const wide = { x: 40, y: 30, w: 1400, h: 464 + chrome.h };
  const e = resizeTo(wide, "e", 60, 0, chrome, b, 1);
  assert.ok(e.w >= wide.w && e.h >= wide.h, JSON.stringify(e));
  const tall = { x: 40, y: 30, w: 704 + chrome.w, h: 900 };
  const s = resizeTo(tall, "s", 0, 40, chrome, b, 1);
  assert.ok(s.w >= tall.w && s.h >= tall.h, JSON.stringify(s));
});

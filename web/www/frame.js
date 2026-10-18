// The machine's window on the desktop: where it opens, how it moves and
// resizes, how big the picture is inside it, and where it is remembered.
// Pure geometry (rects are {x, y, w, h} in CSS pixels, desktop-relative);
// main.js measures the page and applies the results.

/** The framebuffer, as the canvas holds it. */
export const SCREEN_W = 704, SCREEN_H = 464;
/** The smallest the window gets. */
export const MIN = { w: 320, h: 280 };
/** The gap kept from the desktop's edges and the icon column. */
export const MARGIN = 16;
export const KEY = "honeycrisp.machineWindow";

/** The picture's scale in a w x h box: as big as fits at the screen's
 *  aspect, then down to a whole number of device pixels per pixel when
 *  that gives up less than a quarter of it (`crisp`: the window as it
 *  opens, and full screen) or a hundredth (a size the visitor chose:
 *  only rounding is undone). */
export function scale(w, h, dpr = 1, crisp = true) {
  const s = Math.max(0.1, Math.min(w / SCREEN_W, h / SCREEN_H));
  const d = s * dpr, n = Math.floor(d);
  return n >= 1 && n / d >= (crisp ? 0.75 : 0.99) ? n / dpr : s;
}

/** The window as it first opens: inside `bounds` (the desktop left of the
 *  icons), a margin from its edges, its picture as big as fits and crisp
 *  where `scale` allows, and the window hugging it. `chrome`: what the
 *  window adds around the picture (title, info bar, buttons, borders). */
export function defaultRect(bounds, chrome, dpr = 1) {
  const s = scale(bounds.w - 2 * MARGIN - chrome.w, bounds.h - 2 * MARGIN - chrome.h, dpr);
  const w = Math.max(MIN.w, Math.floor(SCREEN_W * s + chrome.w));
  const h = Math.max(MIN.h, Math.floor(SCREEN_H * s + chrome.h));
  return clampRect({ x: bounds.x + MARGIN, y: bounds.y + MARGIN, w, h }, bounds);
}

/** At least the minimum, at most the desktop, and wholly on it. */
export function clampRect(r, bounds) {
  const w = Math.round(Math.max(MIN.w, Math.min(r.w, bounds.w)));
  const h = Math.round(Math.max(MIN.h, Math.min(r.h, bounds.h)));
  const x = Math.round(Math.max(bounds.x, Math.min(r.x, bounds.x + bounds.w - w)));
  const y = Math.round(Math.max(bounds.y, Math.min(r.y, bounds.y + bounds.h - h)));
  return { x, y, w, h };
}

/** `r` with the edges in `edges` ("n", "se", "w"...) moved by dx, dy; an
 *  edge stops where the window would be smaller than MIN, the opposite
 *  edge staying put. */
export function resizeRect(r, edges, dx, dy) {
  let { x, y, w, h } = r;
  if (edges.includes("e")) w = Math.max(MIN.w, r.w + dx);
  if (edges.includes("s")) h = Math.max(MIN.h, r.h + dy);
  if (edges.includes("w")) { w = Math.max(MIN.w, r.w - dx); x = r.x + r.w - w; }
  if (edges.includes("n")) { h = Math.max(MIN.h, r.h - dy); y = r.y + r.h - h; }
  return { x, y, w, h };
}

/** `r` with `edges` dragged by dx, dy, freely (no aspect: the picture
 *  fits inside it, letterboxed). A dragged edge stops at `bounds` and where
 *  the window would be smaller than `min`; the other edges stay put. */
export function resizeTo(r, edges, dx, dy, bounds, min = MIN) {
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(v, hi));
  const R = r.x + r.w, B = r.y + r.h;
  let { x, y, w, h } = r;
  if (edges.includes("e")) w = clamp(r.w + dx, min.w, bounds.x + bounds.w - r.x);
  if (edges.includes("s")) h = clamp(r.h + dy, min.h, bounds.y + bounds.h - r.y);
  if (edges.includes("w")) { w = clamp(r.w - dx, min.w, R - bounds.x); x = R - w; }
  if (edges.includes("n")) { h = clamp(r.h - dy, min.h, B - bounds.y); y = B - h; }
  return { x, y, w, h };
}

const isRect = (r) => r && typeof r === "object" && ["x", "y", "w", "h"].every((k) => Number.isFinite(r[k])) && r.w > 0 && r.h > 0;

/** The remembered rect, or null (none, junk, or no storage at all). */
export function loadRect(storage) {
  try {
    const r = JSON.parse(storage.getItem(KEY));
    return isRect(r) ? { x: r.x, y: r.y, w: r.w, h: r.h } : null;
  } catch {
    return null;
  }
}

export function saveRect(storage, r) {
  try { storage.setItem(KEY, JSON.stringify({ x: r.x, y: r.y, w: r.w, h: r.h })); } catch { /* no storage: not remembered */ }
}

export function forgetRect(storage) {
  try { storage.removeItem(KEY); } catch { /* nothing to forget */ }
}

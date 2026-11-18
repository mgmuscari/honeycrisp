// The Honeycrisp Manual: a HyperCard-style stack window over the Markdown in
// docs/manual/ (its README.md is the format). The parsing and navigation
// here are pure (web/tests/manual.test.mjs); open() draws the window.
import * as ui from "./ui.js";

/** "40-threadsnake.md" → "threadsnake". */
export function stackId(name) {
  return name.replace(/\.md$/, "").replace(/^\d+-/, "");
}

const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

/** index.md: `- [Title](NN-id.md) — blurb` per stack, in order. */
export function parseIndex(md) {
  const out = [];
  for (const m of md.matchAll(/^- \[([^\]]+)\]\(([^)]+)\)\s*(?:—|--|-)\s*(.+)$/gm)) {
    out.push({ title: m[1], file: m[2], id: stackId(m[2]), blurb: m[3].trim() });
  }
  return out;
}

/** Inline Markdown: **bold**, *italic*, `code`, [text](href). Anything
 * else is text; a `*` with a space or another `*` beside it is text too
 * (2**30, 3 * 4). */
export function inline(s) {
  const out = [];
  const push = (t, text, href) => {
    if (t === "text" && out.length && out[out.length - 1].t === "text") out[out.length - 1].text += text;
    else out.push(href ? { t, text, href } : { t, text });
  };
  const re = /`([^`]+)`|(?<!\w)\*\*(\S(?:.*?\S)?)\*\*(?!\*)|(?<![\w*])\*([^\s*](?:.*?[^\s*])?)\*(?![\w*])|\[([^\]]+)\]\(([^)\s]+)\)/g;
  let at = 0;
  for (const m of s.matchAll(re)) {
    if (m.index > at) push("text", s.slice(at, m.index));
    if (m[1] !== undefined) push("code", m[1]);
    else if (m[2] !== undefined) push("b", m[2]);
    else if (m[3] !== undefined) push("i", m[3]);
    else push("link", m[4], m[5]);
    at = m.index + m[0].length;
  }
  if (at < s.length) push("text", s.slice(at));
  return out;
}

const hrefs = (s) => inline(s).filter((x) => x.t === "link").map((x) => x.href);

/** A card's body lines → blocks. */
function blocks(src) {
  const L = src.split("\n"), out = [];
  let i = 0;
  while (i < L.length) {
    const l = L[i];
    if (!l.trim()) { i++; continue; }
    let m;
    if ((m = l.match(/^```\s*(\w*)/))) {
      const code = [];
      for (i++; i < L.length && !/^```\s*$/.test(L[i]); i++) code.push(L[i]);
      i++;
      out.push({ type: "code", lang: m[1] || "text", code: code.join("\n") });
    } else if ((m = l.match(/^#{3,6}\s+(.*)$/))) {
      out.push({ type: "h", text: m[1].trim() }); i++;
    } else if (/^\s*\|/.test(l)) {
      const rows = [];
      for (; i < L.length && /^\s*\|/.test(L[i]); i++) {
        const cells = L[i].trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
        if (!cells.every((c) => /^:?-+:?$/.test(c))) rows.push(cells);
      }
      out.push({ type: "table", head: rows[0] ?? [], rows: rows.slice(1) });
    } else if (/^\s*([-*]|\d+\.)\s+/.test(l)) {
      const ordered = /^\s*\d+\./.test(l), items = [];
      for (; i < L.length && L[i].trim(); i++) {
        const im = L[i].match(/^\s*(?:[-*]|\d+\.)\s+(.*)$/);
        if (im) items.push(im[1]);
        else if (items.length) items[items.length - 1] += " " + L[i].trim();
      }
      out.push({ type: "list", ordered, items });
    } else if (/^>/.test(l)) {
      const text = [];
      for (; i < L.length && /^>/.test(L[i]); i++) text.push(L[i].replace(/^>\s?/, ""));
      out.push({ type: "note", text: text.join(" ").replace(/^Note:\s*/, "").trim() });
    } else {
      const text = [];
      for (; i < L.length && L[i].trim() && !/^(```|#{3,6}\s|\s*\||\s*([-*]|\d+\.)\s|>)/.test(L[i]); i++) text.push(L[i].trim());
      out.push({ type: "p", text: text.join(" ") });
    }
  }
  return out;
}

/** The links a card's blocks hold. */
function cardLinks(bs) {
  const out = [];
  for (const b of bs) {
    if (b.type === "p" || b.type === "note" || b.type === "h") out.push(...hrefs(b.text));
    else if (b.type === "list") b.items.forEach((x) => out.push(...hrefs(x)));
    else if (b.type === "table") [b.head, ...b.rows].flat().forEach((x) => out.push(...hrefs(x)));
  }
  return out;
}

/** A stack file → { id, title, blurb, cards: [{ id, title, blocks, links, text }] }.
 * Cards split at lines holding only `---`, outside code fences. */
export function parseStack(md, id) {
  const parts = [[]];
  let fence = false;
  for (const l of md.replace(/\r/g, "").split("\n")) {
    if (/^```/.test(l)) fence = !fence;
    if (!fence && /^---\s*$/.test(l)) parts.push([]);
    else parts[parts.length - 1].push(l);
  }
  const head = parts[0].join("\n");
  const title = (head.match(/^#\s+(.+)$/m) ?? [, id])[1].trim();
  const blurb = head.replace(/^#\s+.+$/m, "").trim().split(/\n\s*\n/)[0]?.replace(/\s+/g, " ") ?? "";
  const cards = [];
  for (const p of parts.slice(1)) {
    const src = p.join("\n");
    const m = src.match(/^##\s+(.+?)\s*(?:\{#([\w-]+)\})?\s*$/m);
    if (!m) continue;
    const body = src.slice(m.index + m[0].length);
    const bs = blocks(body);
    cards.push({ id: m[2] ?? slug(m[1]), title: m[1], blocks: bs, links: cardLinks(bs), text: body });
  }
  return { id, title, blurb, cards };
}

/** An href → { stack, card } (card null = the stack's first) or { url }. */
export function resolve(href, here) {
  if (/^[a-z]+:/i.test(href)) return { url: href };
  const [s, c] = href.split("#");
  return { stack: s ? stackId(s) : here, card: c || null };
}

/** Code as keys for >>>: Return after each line, blank lines dropped
 * except one after an indented block (which ends it at the REPL). */
export function typeable(code) {
  const L = code.split("\n");
  let out = "";
  for (let i = 0; i < L.length; i++) {
    if (!L[i].trim()) continue;
    out += L[i] + "\r";
    const next = L.slice(i + 1).find((x) => x.trim());
    if (/^\s/.test(L[i]) && (next === undefined || !/^\s/.test(next))) out += "\r";
  }
  return out;
}

/** About how many lines a card draws at its width (~64 columns). */
export function lines(card) {
  const W = 64, wrap = (s) => Math.max(1, Math.ceil(s.length / W));
  let n = 0;
  for (const b of card.blocks) {
    if (b.type === "p" || b.type === "note") n += wrap(b.text) + 1;
    else if (b.type === "h") n += 1;
    else if (b.type === "list") n += b.items.reduce((a, x) => a + wrap(x), 0) + 1;
    else if (b.type === "table") n += b.rows.length + 2;
    else if (b.type === "code") n += b.code.split("\n").length + 1;
  }
  return n;
}

/** Find: cards whose title (first) or text holds `q`, case-blind. */
export function search(stacks, q) {
  q = q.trim().toLowerCase();
  if (!q) return [];
  const byTitle = [], byText = [];
  for (const s of stacks) {
    for (const c of s.cards) {
      const hit = { stack: s.id, card: c.id, title: c.title, stackTitle: s.title };
      if (c.title.toLowerCase().includes(q)) byTitle.push(hit);
      else {
        const t = c.text.toLowerCase(), i = t.indexOf(q);
        if (i >= 0) byText.push({ ...hit, snippet: c.text.slice(Math.max(0, i - 30), i + q.length + 40).replace(/\s+/g, " ").trim() });
      }
    }
  }
  return [...byTitle, ...byText];
}

/** Where the reader is: null = the Home card, else { stack, card (index) }.
 * Back retraces every move, as HyperCard's did. */
export class Navigator {
  constructor(stacks) { this.stacks = stacks; this.at = null; this.trail = []; }
  #move(to) {
    if (JSON.stringify(to) === JSON.stringify(this.at)) return;
    this.trail.push(this.at);
    if (this.trail.length > 200) this.trail.shift();
    this.at = to;
  }
  go(stack, card) {
    const s = this.stacks[stack];
    if (!s) throw new Error(`no stack ${stack}`);
    const i = card == null ? 0 : s.cards.findIndex((c) => c.id === card);
    if (i < 0) throw new Error(`no card ${stack}#${card}`);
    this.#move({ stack, card: i });
  }
  home() { this.#move(null); }
  #step(d) {
    if (!this.at) return;
    const n = this.stacks[this.at.stack].cards.length;
    this.#move({ stack: this.at.stack, card: (this.at.card + d + n) % n });
  }
  next() { this.#step(1); }
  prev() { this.#step(-1); }
  back() { if (this.trail.length) this.at = this.trail.pop(); }
  card() { return this.at && this.stacks[this.at.stack].cards[this.at.card]; }
}

// ---- The window ----------------------------------------------------------

const Q = (() => { try { return new URL(import.meta.url).search; } catch { return ""; } })();
let book = null;   // { index, stacks, nav } once loaded
let env = null;    // { type(text) → bool, onMove(hash) }
const $ = (id) => document.getElementById(id);

async function load() {
  const get = async (f) => {
    const r = await fetch(`manual/${f}${Q}`);
    if (!r.ok) throw new Error(`manual/${f}: ${r.status}`);
    return r.text();
  };
  const all = parseIndex(await get("index.md"));
  const stacks = {};
  // A stack that won't load is left off the Home card, not the whole manual.
  await Promise.all(all.map(async (e) => {
    try { stacks[e.id] = parseStack(await get(e.file), e.id); } catch (err) { console.warn(err.message); }
  }));
  return { index: all.filter((e) => stacks[e.id]), stacks, nav: new Navigator(stacks) };
}

function rich(s) {
  return inline(s).map((x) => {
    if (x.t === "text") return document.createTextNode(x.text);
    if (x.t === "b") return ui.el("b", {}, x.text);
    if (x.t === "i") return ui.el("em", {}, x.text);
    if (x.t === "code") return ui.el("code", {}, x.text);
    const r = resolve(x.href, book.nav.at?.stack);
    if (r.url) return ui.el("a", { href: r.url, target: "_blank", rel: "noopener" }, x.text);
    return ui.el("a", { href: `#manual/${r.stack}${r.card ? "/" + r.card : ""}`, class: "go",
      onclick: (e) => { e.preventDefault(); goTo(r.stack, r.card); } }, x.text);
  });
}

function codeBlock(b) {
  // A row per line, so a long one wraps under itself (indented) instead of
  // scrolling the box sideways; copying still gives one line per row.
  const rows = b.code.split("\n").map((l) => ui.el("span", { class: "ln" }, l || "\u200b"));
  const pre = ui.el("pre", { class: `code ${b.lang}` }, ui.el("code", {}, rows));
  if (b.lang !== "python") return pre;
  const said = ui.el("span", { class: "said", role: "status" });
  const type = ui.button("Type It", () => {
    const ok = env.type(typeable(b.code));
    said.textContent = ok ? "Typed at the machine." : "Power on first: Type It types at >>>.";
  });
  return ui.el("div", { class: "codewrap" }, pre, ui.el("div", { class: "typeit" }, type, said));
}

function drawBlocks(bs) {
  return bs.map((b) => {
    if (b.type === "p") return ui.el("p", {}, rich(b.text));
    if (b.type === "h") return ui.el("h3", {}, rich(b.text));
    if (b.type === "note") return ui.el("aside", {}, rich(b.text));
    if (b.type === "list") return ui.el(b.ordered ? "ol" : "ul", {}, b.items.map((x) => ui.el("li", {}, rich(x))));
    if (b.type === "code") return codeBlock(b);
    return ui.el("div", { class: "tablewrap" }, ui.el("table", {},
      ui.el("thead", {}, ui.el("tr", {}, b.head.map((h) => ui.el("th", {}, rich(h))))),
      ui.el("tbody", {}, b.rows.map((r) => ui.el("tr", {}, r.map((c) => ui.el("td", {}, rich(c))))))));
  });
}

const STACK_ICON = '<svg viewBox="0 0 32 32" aria-hidden="true"><g fill="#fff" stroke="#000" shape-rendering="crispEdges">' +
  '<path d="M8.5 4.5h18v20h-18z"/><path d="M6.5 6.5h18v20h-18z"/><path d="M4.5 8.5h18v20h-18z"/>' +
  '<path d="M7.5 13.5h12M7.5 17.5h12M7.5 21.5h8" fill="none"/></g></svg>';

function homeCard() {
  const icons = book.index.map((e) => {
    const b = ui.el("button", { class: "stackicon", onclick: () => goTo(e.id, null) });
    b.innerHTML = STACK_ICON;
    b.append(ui.t(e.title, "b"), ui.el("span", { class: "blurb" }, e.blurb));
    return b;
  });
  return [ui.el("h2", {}, ui.t("The Honeycrisp Manual", "b")),
    ui.el("p", { class: "lede" }, "Click a stack to open it. The arrows below turn cards; Back retraces your steps; Find searches every card."),
    ui.el("div", { class: "stacks" }, icons)];
}

function findCard(q) {
  const hits = search(book.index.map((e) => book.stacks[e.id]), q);
  const list = hits.slice(0, 60).map((h) => ui.el("li", {},
    ui.el("a", { href: `#manual/${h.stack}/${h.card}`, class: "go",
      onclick: (e) => { e.preventDefault(); goTo(h.stack, h.card); } }, h.title),
    ui.el("span", { class: "where" }, ` — ${h.stackTitle}`),
    h.snippet ? ui.el("div", { class: "snip" }, `…${h.snippet}…`) : null));
  return [ui.el("h2", {}, ui.t(`Find: ${q}`, "b")),
    hits.length ? ui.el("ul", { class: "hits" }, list) : ui.el("p", {}, "No card mentions that."),
    hits.length > 60 ? ui.el("p", {}, `And ${hits.length - 60} more: try a longer phrase.`) : null];
}

function draw(found) {
  const at = book.nav.at, card = book.nav.card(), body = $("manual-card");
  let kids, where;
  if (found !== undefined) { kids = findCard(found); where = "Find"; }
  else if (!card) { kids = homeCard(); where = "Home"; }
  else {
    const s = book.stacks[at.stack];
    kids = [ui.el("h2", {}, ui.t(card.title, "b")), ...drawBlocks(card.blocks)];
    where = `${s.title}  ${at.card + 1}/${s.cards.length}`;
  }
  body.replaceChildren(...kids.filter(Boolean));
  body.scrollTop = 0;
  ui.setText($("manual-where"), where);
  for (const b of document.querySelectorAll("#win-manual .needcard")) b.disabled = !card || found !== undefined;
  env.onMove(found === undefined && card ? `#manual/${at.stack}/${card.id}` : found === undefined ? "#manual" : null);
}

function goTo(stack, card) {
  try { book.nav.go(stack, card); } catch (e) { console.warn(e.message); return; }
  draw();
}

function wire() {
  const win = $("win-manual");
  const act = { prev: () => book.nav.prev(), next: () => book.nav.next(), home: () => book.nav.home(), back: () => book.nav.back() };
  for (const b of win.querySelectorAll("[data-nav]")) b.addEventListener("click", () => { act[b.dataset.nav](); draw(); });
  const find = $("manual-find");
  find.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter" && find.value.trim()) draw(find.value.trim());
  });
  win.addEventListener("keydown", (e) => {
    if (e.target.closest("input, textarea")) return;
    if (e.key === "ArrowLeft") { book.nav.prev(); draw(); e.preventDefault(); }
    else if (e.key === "ArrowRight") { book.nav.next(); draw(); e.preventDefault(); }
  });
}

/** Open the manual at `where` ("stack/card", "stack", or "" for Home).
 * `e.type(text)`: type keys at the machine, false if it's off;
 * `e.onMove(hash)`: the card shown changed (hash null = a Find list). */
export async function open(e, where = "") {
  env = e;
  const win = $("win-manual");
  ui.openWindow(win, { x: 60, y: 40 });
  if (!book) {
    $("manual-card").replaceChildren(ui.el("p", {}, "Loading the manual..."));
    try { book = await load(); } catch (err) {
      $("manual-card").replaceChildren(ui.el("p", {}, `The manual didn't load: ${err.message}`));
      return;
    }
    wire();
  }
  const [s, c] = where.split("/");
  if (s && book.stacks[s]) goTo(s, c || null);
  else draw();
  $("manual-card").focus({ preventScroll: true });
}

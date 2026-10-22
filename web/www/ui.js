// The desktop's furniture: pixel type, windows, menus and dialogs.

let glyphs = null;

/** The emulator's 5x7 font: 96 glyphs ($20-$7F), 7 rows, bit 4 leftmost. */
export function setFont(bytes) { glyphs = bytes; }

const plain = (s) => s.replace(/[‘’]/g, "'").replace(/[“”]/g, '"')
  .replace(/…/g, "...").replace(/[–—·]/g, "-").replace(/[^\x20-\x7E]/g, "?");

// The 5x7 cell has no room below the line, so g j p q y sit high; set in
// running text they drop one row, as descenders.
const DESCENDERS = "gjpqy";

/** A canvas showing `text` in the pixel font, one font pixel per --u.
 * `last`: the string ends here (its final column is dropped, as a word
 * followed by another keeps it so the two butt up exactly). */
export function pixels(text, bold = false, last = true) {
  const s = plain(text), adv = bold ? 7 : 6;
  const w = Math.max(1, s.length * adv - (last ? 1 : 0)), h = 9;
  const c = document.createElement("canvas");
  c.className = "px";
  c.width = w; c.height = h;
  c.setAttribute("aria-hidden", "true");
  const ctx = c.getContext("2d"), img = ctx.createImageData(w, h);
  for (let i = 0; i < s.length; i++) {
    const g = (s.charCodeAt(i) - 0x20) * 7, drop = DESCENDERS.includes(s[i]) ? 1 : 0;
    for (let r = 0; r < 7; r++) {
      let bits = glyphs[g + r];
      if (bold) bits = bits << 1 | bits;
      for (let x = 0; x < adv - 1; x++) {
        if (!(bits >> (adv - 2 - x) & 1)) continue;
        img.data[(((r + drop) * w) + i * adv + x) * 4 + 3] = 255;
      }
    }
  }
  ctx.putImageData(img, 0, 0);
  c.style.width = `calc(${w} * var(--u))`;
  c.style.height = `calc(${h} * var(--u))`;
  return c;
}

/** Set an element's text, drawn in the pixel font (`.b` = bold): a canvas
 * per word (with its space), joined by zero-width break points, so text
 * wraps where its box lets it (a phone) and looks as one string where it
 * can't (`white-space: nowrap`). */
export function setText(el, text) {
  el.dataset.text = text;
  el.setAttribute("aria-label", text);
  const bold = el.classList.contains("b");
  const words = String(text).match(/\S*\s*/g).filter((w) => w.length);
  const kids = [];
  words.forEach((w, i) => {
    if (i) kids.push("\u200b");
    kids.push(pixels(w, bold, i === words.length - 1));
  });
  el.replaceChildren(...(kids.length ? kids : [pixels("", bold)]));
}

/** Draw every `.t` under `root` that isn't drawn yet. */
export function drawText(root = document) {
  for (const el of root.querySelectorAll(".t")) {
    if (el.dataset.text === undefined) setText(el, el.textContent.trim());
  }
}

/** A `.t` span. */
export function t(text, cls = "") {
  const s = document.createElement("span");
  s.className = `t ${cls}`.trim();
  setText(s, text);
  return s;
}

/** An element with children. */
export function el(tag, attrs = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...kids.flat().filter((k) => k != null));
  return e;
}

export function button(text, onclick, cls = "") {
  return el("button", { class: `btn ${cls}`.trim(), onclick }, t(text, cls.includes("default") ? "b" : ""));
}

// Windows: dragged by the title bar, brought to the front on a click.
let z = 10;
export function front(win) {
  for (const w of document.querySelectorAll(".window.front")) w.classList.remove("front");
  win.classList.add("front");
  win.style.zIndex = ++z;
}

export function openWindow(win, at) {
  win.classList.remove("hidden");
  if (at && !win.dataset.placed) {
    win.style.left = `${at.x}px`;
    win.style.top = `${at.y}px`;
    win.dataset.placed = "1";
  }
  front(win);
}

/** `onMoved(win)`: a title-bar drag ended. */
export function initWindows(onClose, onMoved = () => {}) {
  for (const win of document.querySelectorAll(".window")) {
    // A floating window (.float: the coach) never takes the front from the others.
    win.addEventListener("pointerdown", () => { if (!win.classList.contains("float")) front(win); });
    const bar = win.querySelector(".titlebar");
    bar.addEventListener("pointerdown", (e) => {
      if (e.target.closest("button") || e.button !== 0) return;
      const r = win.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top;
      const top = document.getElementById("desktop").getBoundingClientRect().top;
      let moved = false;
      const move = (m) => {
        moved = true;
        win.style.left = `${Math.max(0, Math.min(innerWidth - 40, m.clientX - dx))}px`;
        win.style.top = `${Math.max(0, m.clientY - dy - top)}px`;
      };
      const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); if (moved) onMoved(win); };
      addEventListener("pointermove", move);
      addEventListener("pointerup", up);
    });
    win.querySelector(".close")?.addEventListener("click", () => onClose(win));
  }
}

// Menus: click a title to open, slide across to switch, click an item.
export function initMenus(onAction, beforeOpen) {
  const bar = document.getElementById("menubar");
  const close = () => bar.querySelectorAll(".menu.open").forEach((m) => m.classList.remove("open"));
  for (const m of bar.querySelectorAll(".menu")) {
    const title = m.querySelector(".title");
    title.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      const was = m.classList.contains("open");
      close();
      if (!was) { beforeOpen(m); m.classList.add("open"); }
    });
    title.addEventListener("pointerenter", () => {
      if (bar.querySelector(".menu.open") && !m.classList.contains("open")) { close(); beforeOpen(m); m.classList.add("open"); }
    });
    m.querySelector("ul").addEventListener("click", (e) => {
      const li = e.target.closest("li");
      if (!li || li.classList.contains("sep") || li.classList.contains("disabled")) return;
      close();
      onAction(li.dataset.act, li);
    });
  }
  document.addEventListener("pointerdown", (e) => { if (!e.target.closest("#menubar")) close(); });
}

// Dialogs: one at a time, modal. `show` takes the inner content and
// resolves with whatever a button passes to `done`.
export function dialog(build) {
  const modal = document.getElementById("modal"), box = document.getElementById("dialog");
  return new Promise((resolve) => {
    const done = (v) => {
      modal.classList.add("hidden");
      box.replaceChildren();
      removeEventListener("keydown", keys, true);
      resolve(v);
    };
    const inner = el("div", { class: "inner" });
    const { defaultValue, cancelValue } = build(inner, done) ?? {};
    const keys = (e) => {
      if (e.key === "Escape" && cancelValue !== undefined) { e.preventDefault(); done(cancelValue); }
      if (e.key === "Enter" && defaultValue !== undefined && e.target.tagName !== "BUTTON") { e.preventDefault(); done(typeof defaultValue === "function" ? defaultValue() : defaultValue); }
    };
    addEventListener("keydown", keys, true);
    box.replaceChildren(inner);
    modal.classList.remove("hidden");
    (box.querySelector("input:not([type=checkbox]):not([type=radio])") ?? box.querySelector(".btn.default"))?.focus();
  });
}

/** `dialog`'s form in a window of its own (`win`: a .window with a .wbody),
 *  not modal: it moves and resizes, and the desktop stays usable. Enter and
 *  Escape act inside it; its close box cancels. Already open: brought to
 *  the front, and this call resolves null at once. */
export function windowForm(win, build, at) {
  if (win.formDone) { front(win); return Promise.resolve(null); }
  const body = win.querySelector(".wbody"), close = win.querySelector(".close");
  return new Promise((resolve) => {
    let cancelValue = null;
    const done = (v) => {
      win.classList.add("hidden");
      body.replaceChildren();
      win.removeEventListener("keydown", keys);
      close.removeEventListener("click", cancel);
      win.formDone = null;
      resolve(v);
    };
    const cancel = () => done(cancelValue);
    const inner = el("div", { class: "inner" });
    const r = build(inner, done) ?? {};
    cancelValue = r.cancelValue ?? null;
    const keys = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancel(); }
      if (e.key === "Enter" && r.defaultValue !== undefined && e.target.tagName !== "BUTTON") {
        e.preventDefault(); e.stopPropagation();
        done(typeof r.defaultValue === "function" ? r.defaultValue() : r.defaultValue);
      }
    };
    win.addEventListener("keydown", keys);
    close.addEventListener("click", cancel);
    win.formDone = done;
    body.replaceChildren(inner);
    openWindow(win, at);
    (body.querySelector("input:not([type=checkbox]):not([type=radio])") ?? body.querySelector(".btn.default"))?.focus();
  });
}

/** An alert: a message and OK. */
export function alertBox(title, ...lines) {
  return dialog((inner, done) => {
    inner.append(el("h2", {}, t(title, "b")), ...lines.map((l) => el("p", {}, t(l))),
      el("div", { class: "buttons" }, button("OK", () => done(true), "default")));
    return { defaultValue: true, cancelValue: true };
  });
}

/** A question with buttons [label, value]; the last is the default. */
export function ask(title, lines, choices) {
  return dialog((inner, done) => {
    const bs = choices.map(([label, v], i) => button(label, () => done(v), i === choices.length - 1 ? "default" : ""));
    inner.append(el("h2", {}, t(title, "b")), ...lines.map((l) => el("p", {}, t(l))), el("div", { class: "buttons" }, bs));
    return { defaultValue: choices.at(-1)[1], cancelValue: choices[0][1] };
  });
}

export function check(label, checked, onchange) {
  const input = el("input", { type: "checkbox", checked: checked || false, onchange: () => onchange(input.checked) });
  return el("label", { class: "check" }, input, el("span", { class: "box" }), t(label));
}

export function radio(group, label, checked, onchange) {
  const input = el("input", { type: "radio", name: group, checked: checked || false, onchange: () => input.checked && onchange() });
  return el("label", { class: "radio" }, input, el("span", { class: "box" }), t(label));
}

/** A pop-up menu: the current choice in a shadowed box; a click lists
 * `options` ([value, label]) over it and `onchange(value)` gets the pick. */
export function popup(options, current, onchange, label = "") {
  const shown = () => options.find(([v]) => v === current)?.[1] ?? String(current);
  const b = el("button", { class: "popup", type: "button", "aria-label": label || shown(), "aria-haspopup": "listbox" }, t(shown()));
  b.addEventListener("click", (e) => {
    e.stopPropagation();
    document.querySelector(".popup-list")?.remove();
    const r = b.getBoundingClientRect();
    const list = el("ul", { class: "popup-list", role: "listbox" }, options.map(([v, l]) =>
      el("li", { role: "option", class: v === current ? "sel" : "", onclick: (ev) => {
        ev.stopPropagation();
        list.remove();
        if (v !== current) { current = v; setText(b.firstChild, shown()); onchange(v); }
      } }, t(l))));
    document.body.append(list);
    // Over the button, the current item where the button is (as GS/OS does), kept on screen.
    const i = Math.max(0, options.findIndex(([v]) => v === current));
    const row = list.children[i]?.offsetTop ?? 0;
    list.style.left = `${r.left}px`;
    list.style.top = `${Math.max(4, Math.min(r.top - row, innerHeight - list.offsetHeight - 4))}px`;
    const away = (ev) => { if (!list.contains(ev.target)) { list.remove(); removeEventListener("pointerdown", away, true); } };
    addEventListener("pointerdown", away, true);
  });
  return b;
}

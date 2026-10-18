// The machine's window and New Blank Disk, in headless Chrome: at common
// desktop sizes the window opens inside the desktop and clear of the icons
// and the menu bar; it resizes by a corner and moves by its title bar, is
// remembered across a reload and forgotten by a double-click on its title;
// a blank disk is made (a bad name refused inline), inserted, and saved;
// and the phone's one column is as it was (no inline size on the window).
//
//   node scripts/web-layout.mjs [SHOTS_DIR]     (after scripts/build-web.sh)
//
// Screenshots go to SHOTS_DIR (default: a temp dir, printed). Chrome runs
// muted, always.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.argv[2] ?? mkdtempSync(join(tmpdir(), "honeycrisp-layout-"));
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
if (!existsSync(join(site, "index.html"))) { console.error(`no ${site}: run scripts/build-web.sh first`); process.exit(1); }

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const server = createServer((req, res) => {
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${server.address().port}`;

const profile = mkdtempSync(join(tmpdir(), "honeycrisp-layout-profile-"));
const downloads = join(profile, "downloads");
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--hide-scrollbars", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
process.on("exit", () => chrome.kill("SIGKILL"));
setTimeout(() => { console.log("FAIL the whole run took over 4 minutes"); process.exit(1); }, 4 * 60_000).unref();
const wsUrl = await new Promise((resolve, reject) => {
  let err = "";
  chrome.stderr.on("data", (d) => { err += d; const m = err.match(/ws:\/\/\S+/); if (m) resolve(m[0]); });
  chrome.on("exit", () => reject(new Error(`chrome exited: ${err.slice(0, 500)}`)));
});
const ws = new WebSocket(wsUrl);
await new Promise((r) => ws.addEventListener("open", r));
let nextId = 0;
const pending = new Map();
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { const { resolve, reject } = pending.get(msg.id); pending.delete(msg.id); msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result); }
});
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = ++nextId;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params, sessionId }));
});
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const cdp = (method, params) => send(method, params, sessionId);
await cdp("Page.enable");
await cdp("Runtime.enable");
await send("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: downloads, eventsEnabled: true });

async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 30_000) {
  const t = Date.now();
  for (;;) {
    if (await page$(fn).catch(() => null)) return;
    if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`);
    await sleep(100);
  }
}
const READY = `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`;
async function load(w, h, dpr = 1, mobile = false) {
  await cdp("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: dpr, mobile });
  await cdp("Emulation.setTouchEmulationEnabled", mobile ? { enabled: true, maxTouchPoints: 5 } : { enabled: false });
  await cdp("Page.navigate", { url: `${origin}/` });
  await sleep(300);
  await until("the page", READY);
  await sleep(200);
}
async function shot(name) {
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  const path = join(shots, `${name}.png`);
  writeFileSync(path, Buffer.from(data, "base64"));
  return path;
}

/** Every rect the window must stay clear of, and the window's. */
const RECTS = `() => {
  const r = (el) => { const b = el.getBoundingClientRect(); return { x: b.left, y: b.top, w: b.width, h: b.height, name: el.id || el.className }; };
  const win = document.getElementById("win-machine");
  // An icon's label may be wider than the column: each icon's parts, as drawn.
  const icons = [...document.querySelectorAll(".icon svg, .icon .label")].map(r);
  const canvas = r(document.getElementById("canvas")), screen = r(document.getElementById("screen"));
  return { win: r(win), icons, menubar: r(document.getElementById("menubar")), canvas, screen, vw: innerWidth, vh: innerHeight,
    inline: win.getAttribute("style") ?? "", mobile: document.body.classList.contains("mobile"), saved: localStorage.getItem("honeycrisp.machineWindow") };
}`;
const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

// ---- 1. Common desktop sizes: inside the viewport, clear of everything ----
for (const [w, h, dpr] of [[1280, 800, 1], [1440, 900, 2], [1920, 1080, 1]]) {
  await page$(`async () => { try { localStorage.clear(); } catch {} return true; }`).catch(() => {});
  await load(w, h, dpr);
  const m = await page$(RECTS);
  // The window's drawn edge includes its 1-unit shadow.
  const win = { ...m.win, w: m.win.w + 2, h: m.win.h + 2 };
  const hits = m.icons.filter((i) => overlap(win, i)).map((i) => i.name);
  check(`${w}x${h}@${dpr}x: the window is clear of the icons`, hits.length === 0, hits.join(", "));
  check(`${w}x${h}@${dpr}x: below the menu bar`, m.win.y >= m.menubar.y + m.menubar.h, JSON.stringify(m.win));
  check(`${w}x${h}@${dpr}x: inside the viewport`, win.x >= 0 && win.y >= 0 && win.x + win.w <= m.vw && win.y + win.h <= m.vh, JSON.stringify(m.win));
  const aspect = m.canvas.w / m.canvas.h;
  check(`${w}x${h}@${dpr}x: the picture keeps its aspect and fills the window's screen`,
    Math.abs(aspect - 704 / 464) < 0.01 && m.screen.w - m.canvas.w < 4 && m.screen.h - m.canvas.h < 4, `canvas ${JSON.stringify(m.canvas)} screen ${JSON.stringify(m.screen)}`);
  console.log(`     window ${Math.round(m.win.w)}x${Math.round(m.win.h)} at ${Math.round(m.win.x)},${Math.round(m.win.y)}; picture ${(m.canvas.w / 704).toFixed(3)}x; ${await shot(`desktop-${w}x${h}`)}`);
}

// ---- 2. Resize by the corner, move by the title, remember, reset ---------
await load(1440, 900, 1);
const before = await page$(RECTS);
const mouse = async (type, x, y, extra = {}) => cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
// From the window as it opens (as tall as the desktop allows), the right
// edge dragged out never shrinks it (0.2.1 did: the height cap won).
const forget = () => page$(`async () => { localStorage.removeItem("honeycrisp.machineWindow"); return true; }`);
for (const dpr of [1, 2]) {
  await forget();
  await load(1440, 900, dpr);
  const open = await page$(RECTS);
  const eg = await page$(`async () => { const b = document.querySelector('.grip[data-edge="e"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }`);
  await mouse("mousePressed", eg.x, eg.y);
  for (let i = 1; i <= 5; i++) await mouse("mouseMoved", eg.x + 30 * i, eg.y);
  await mouse("mouseReleased", eg.x + 150, eg.y);
  await sleep(200);
  const out = await page$(RECTS);
  check(`${dpr}x: dragging the right edge out of a full-height window doesn't shrink it`, out.win.w >= open.win.w && out.win.h >= open.win.h, `${JSON.stringify(open.win)} -> ${JSON.stringify(out.win)}`);
}
// A window remembered wider than its picture: it opens at that size, the
// picture letterboxed in it, and the right edge dragged out doesn't shrink it.
await page$(`async () => { localStorage.setItem("honeycrisp.machineWindow", JSON.stringify({ x: 16, y: 16, w: 1250, h: 700 })); return true; }`);
await load(1440, 900, 2);
const wideOpen = await page$(RECTS);
check("a remembered wide window opens at its size, the picture fitting inside", wideOpen.win.w === 1250 && wideOpen.win.h === 700 && wideOpen.canvas.w <= wideOpen.screen.w + 1 && wideOpen.canvas.h <= wideOpen.screen.h + 1 && Math.abs(wideOpen.canvas.w / wideOpen.canvas.h - 704 / 464) < 0.01 && (wideOpen.screen.w - wideOpen.canvas.w < 4 || wideOpen.screen.h - wideOpen.canvas.h < 4), `win ${JSON.stringify(wideOpen.win)} screen ${JSON.stringify(wideOpen.screen)} canvas ${JSON.stringify(wideOpen.canvas)}`);
{
  const eg = await page$(`async () => { const b = document.querySelector('.grip[data-edge="e"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }`);
  await mouse("mousePressed", eg.x, eg.y);
  for (let i = 1; i <= 5; i++) await mouse("mouseMoved", eg.x + 30 * i, eg.y);
  await mouse("mouseReleased", eg.x + 150, eg.y);
  await sleep(200);
  const out = await page$(RECTS);
  check("and its right edge dragged out doesn't shrink it", out.win.w >= wideOpen.win.w && out.win.h >= wideOpen.win.h, `${JSON.stringify(wideOpen.win)} -> ${JSON.stringify(out.win)}`);
}
await forget();
await load(1440, 900, 1);
const grip = await page$(`async () => { const b = document.querySelector('.grip[data-edge="se"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }`);
await mouse("mousePressed", grip.x, grip.y);
for (let i = 1; i <= 5; i++) await mouse("mouseMoved", grip.x - 40 * i, grip.y - 30 * i);
await mouse("mouseReleased", grip.x - 200, grip.y - 150);
await sleep(200);
const resized = await page$(RECTS);
check("the corner shrinks the window", resized.win.w < before.win.w - 100 && resized.win.h < before.win.h - 80, `${JSON.stringify(before.win)} -> ${JSON.stringify(resized.win)}`);
check("the picture scales with it, at its aspect", Math.abs(resized.canvas.w / resized.canvas.h - 704 / 464) < 0.01 && resized.canvas.w < before.canvas.w, JSON.stringify(resized.canvas));
check("the picture fits inside the window after the resize, at its aspect", resized.canvas.w <= resized.screen.w + 1 && resized.canvas.h <= resized.screen.h + 1 && Math.abs(resized.canvas.w / resized.canvas.h - 704 / 464) < 0.01 && (resized.screen.w - resized.canvas.w < 4 || resized.screen.h - resized.canvas.h < 4), `screen ${JSON.stringify(resized.screen)} canvas ${JSON.stringify(resized.canvas)}`);
// A side edge: the window grows by it at the picture's aspect, and holds
// what it was let go at (no snap back on release).
const egrip = await page$(`async () => { const b = document.querySelector('.grip[data-edge="e"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }`);
await mouse("mousePressed", egrip.x, egrip.y);
for (let i = 1; i <= 5; i++) await mouse("mouseMoved", egrip.x + 24 * i, egrip.y);
await sleep(100);
const dragging = await page$(RECTS);
await mouse("mouseReleased", egrip.x + 120, egrip.y);
await sleep(200);
const widened = await page$(RECTS);
check("the right edge widens the window by the drag", Math.abs(widened.win.x + widened.win.w - (resized.win.x + resized.win.w + 120)) <= 2 && widened.win.x === resized.win.x, `${JSON.stringify(resized.win)} -> ${JSON.stringify(widened.win)}`);
check("its height stays (no aspect lock)", widened.win.h === resized.win.h, `${JSON.stringify(resized.win)} -> ${JSON.stringify(widened.win)}`);
check("letting go doesn't move it", JSON.stringify(dragging.win) === JSON.stringify(widened.win), `${JSON.stringify(dragging.win)} -> ${JSON.stringify(widened.win)}`);
check("the picture fits inside after the edge drag, at its aspect", widened.canvas.w <= widened.screen.w + 1 && widened.canvas.h <= widened.screen.h + 1 && Math.abs(widened.canvas.w / widened.canvas.h - 704 / 464) < 0.01 && (widened.screen.w - widened.canvas.w < 4 || widened.screen.h - widened.canvas.h < 4), `screen ${JSON.stringify(widened.screen)} canvas ${JSON.stringify(widened.canvas)}`);
const title = await page$(`async () => { const b = document.querySelector("#win-machine .titlebar .name").getBoundingClientRect(); return { x: b.left - 20, y: b.top + b.height / 2 }; }`);
await mouse("mousePressed", title.x, title.y);
for (let i = 1; i <= 5; i++) await mouse("mouseMoved", title.x + 20 * i, title.y + 10 * i);
await mouse("mouseReleased", title.x + 100, title.y + 50);
await sleep(200);
const moved = await page$(RECTS);
check("the title bar moves it", Math.abs(moved.win.x - widened.win.x - 100) < 2 && Math.abs(moved.win.y - widened.win.y - 50) < 2, `${JSON.stringify(widened.win)} -> ${JSON.stringify(moved.win)}`);
check("its place is saved", !!moved.saved && JSON.parse(moved.saved).x === Math.round(moved.win.x - 0), moved.saved);
await shot("desktop-1440x900-resized");
await load(1440, 900, 1);
const again = await page$(RECTS);
check("a reload puts it back where it was left", Math.abs(again.win.x - moved.win.x) < 2 && Math.abs(again.win.y - moved.win.y) < 2 && Math.abs(again.win.w - moved.win.w) < 2 && Math.abs(again.win.h - moved.win.h) < 2,
  `${JSON.stringify(moved.win)} vs ${JSON.stringify(again.win)}`);
const t2 = await page$(`async () => { const b = document.querySelector("#win-machine .titlebar .name").getBoundingClientRect(); return { x: b.left - 20, y: b.top + b.height / 2 }; }`);
await mouse("mousePressed", t2.x, t2.y, { clickCount: 1 });
await mouse("mouseReleased", t2.x, t2.y, { clickCount: 1 });
await mouse("mousePressed", t2.x, t2.y, { clickCount: 2 });
await mouse("mouseReleased", t2.x, t2.y, { clickCount: 2 });
await sleep(200);
const reset = await page$(RECTS);
check("a double-click on the title bar puts it back to the default", Math.abs(reset.win.w - before.win.w) < 2 && Math.abs(reset.win.x - before.win.x) < 2 && reset.saved === null,
  `${JSON.stringify(before.win)} vs ${JSON.stringify(reset.win)}, saved ${reset.saved}`);
// Without storage at all: the page still opens, at the default.
await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `for (const m of ["getItem", "setItem", "removeItem"]) Storage.prototype[m] = function () { throw new DOMException("denied", "SecurityError"); };` }).then(async ({ identifier }) => {
  await load(1440, 900, 1);
  const n = await page$(`async () => { const b = document.getElementById("win-machine").getBoundingClientRect(); return { x: b.left, w: b.width }; }`).catch((e) => String(e));
  check("with storage denied the window still opens at its default", typeof n === "object" && Math.abs(n.w - before.win.w) < 2, JSON.stringify(n));
  await cdp("Page.removeScriptToEvaluateOnNewDocument", { identifier });
});

// ---- 2b. Pythia Settings is a window: not modal, moves and resizes ------
await load(1440, 900, 1);
await page$(`async () => { document.querySelector('[data-act="pythia-settings"]').click(); return true; }`);
await sleep(200);
const PS = `() => { const w = document.getElementById("win-psettings"), r = w.getBoundingClientRect();
  return { shown: !w.classList.contains("hidden"), stray: /\bnull\b|undefined/.test(w.querySelector(".wbody")?.textContent ?? ""), modal: !document.getElementById("modal").classList.contains("hidden"),
           x: r.left, y: r.top, w: r.width, h: r.height, fields: w.querySelectorAll("input").length }; }`;
const ps = await page$(PS);
check("Pythia Settings opens as a window, not a modal dialog", ps.shown && !ps.modal && ps.fields > 4 && !ps.stray, JSON.stringify(ps));
{
  const g = await page$(`async () => { const b = document.querySelector('#win-psettings .grip[data-edge="se"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }`);
  await mouse("mousePressed", g.x, g.y);
  for (let i = 1; i <= 4; i++) await mouse("mouseMoved", g.x + 20 * i, g.y + 15 * i);
  await mouse("mouseReleased", g.x + 80, g.y + 60);
  await sleep(150);
  const grown = await page$(PS);
  check("it resizes by its corner, freely", Math.abs(grown.w - ps.w - 80) <= 2 && Math.abs(grown.h - ps.h - 60) <= 2 && grown.x === ps.x, `${JSON.stringify(ps)} -> ${JSON.stringify(grown)}`);
  const t = await page$(`async () => { const b = document.querySelector("#win-psettings .titlebar .name").getBoundingClientRect(); return { x: b.left - 20, y: b.top + b.height / 2 }; }`);
  await mouse("mousePressed", t.x, t.y);
  for (let i = 1; i <= 4; i++) await mouse("mouseMoved", t.x + 15 * i, t.y + 10 * i);
  await mouse("mouseReleased", t.x + 60, t.y + 40);
  await sleep(150);
  const moved = await page$(PS);
  check("it moves by its title bar", Math.abs(moved.x - grown.x - 60) <= 2 && Math.abs(moved.y - grown.y - 40) <= 2, `${JSON.stringify(grown)} -> ${JSON.stringify(moved)}`);
  await shot("pythia-settings-window");
  await page$(`async () => { document.querySelector("#win-psettings .close").click(); return true; }`);
  await sleep(100);
  check("its close box closes it", !(await page$(PS)).shown, "");
}

// ---- 3. New Blank Disk ---------------------------------------------------
await load(1280, 800, 1);
await page$(`async () => { document.querySelector('li[data-act="blank-disk-0"]').click(); }`);
await until("the blank disk dialog", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "New Blank Disk 1"`);
const say = `() => document.getElementById("blank-problem")?.dataset.text ?? ""`;
const type = (v) => page$(`async (v) => { const i = document.querySelector('#dialog input[aria-label="Volume name"]'); i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); }`, v);
await type("1st disk");
const bad = await page$(say);
check("a bad name is refused inline, as it is typed", /letter|letters, digits/i.test(bad), bad);
await shot("blank-disk-dialog-error");
await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Create").closest("button").click()`);
check("Create with a bad name keeps the dialog open", await page$(`async () => !document.getElementById("modal").classList.contains("hidden")`));
await type("my.work.disk");
check("the name is upper-cased and then accepted", (await page$(`async () => document.querySelector('#dialog input[aria-label="Volume name"]').value`)) === "MY.WORK.DISK" && (await page$(say)) === "");
await page$(`async () => [...document.querySelectorAll("#dialog label.radio")].find((l) => l.querySelector(".t").dataset.text.startsWith("5.25")).querySelector("input").click()`);
await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Create").closest("button").click()`);
await until("the disk in drive 1", `() => document.getElementById("label-disk0").dataset.text.startsWith("MY.WORK")`);
check("the blank disk is in drive 1", true);
await page$(`async () => { document.querySelector('li[data-act="save-disk-0"]').click(); }`);
const t0 = Date.now();
while (!(existsSync(downloads) && readdirSync(downloads).some((f) => f.endsWith(".po"))) && Date.now() - t0 < 10_000) await sleep(100);
const saved = existsSync(downloads) ? readdirSync(downloads).find((f) => f.endsWith(".po")) : null;
check("Save Disk 1 Copy downloads it as a 140K .po", saved === "MY.WORK.DISK.po" && statSync(join(downloads, saved)).size === 280 * 512, String(saved));
if (saved) console.log(`     saved: ${join(downloads, saved)}`);
// Running, with the blank disk in: the picture in its window.
await page$(`async () => { document.getElementById("power-on").click(); }`);
await until("frames", `() => window.honeycrisp.stats.total > 120`);
const run = await page$(RECTS);
check("running, the window is still clear of the icons", !run.icons.some((i) => overlap({ ...run.win, w: run.win.w + 2, h: run.win.h + 2 }, i)));
console.log(`     ${await shot("desktop-1280x800-running")}`);
await page$(`async () => { window.onbeforeunload = null; }`);

// ---- 4. Phones: the one column, untouched --------------------------------
await page$(`async () => { localStorage.setItem("honeycrisp.machineWindow", JSON.stringify({ x: 300, y: 300, w: 500, h: 400 })); localStorage.setItem("honeycrisp.settings", JSON.stringify({ tutorialSeen: true })); }`);
await load(390, 844, 3, true);
const phone = await page$(RECTS);
check("a phone gets the one column", phone.mobile);
check("a phone's machine window has no inline size or place", !/width|height|left|top/.test(phone.inline), phone.inline);
check("a phone's window is the screen's width", Math.abs(phone.win.w - 390) < 1 && phone.win.x === 0, JSON.stringify(phone.win));
console.log(`     ${await shot("phone-390x844")}`);

console.log(`screenshots: ${shots}`);
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

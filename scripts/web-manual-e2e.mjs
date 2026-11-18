// The manual (web/www/manual.js) in headless Chrome, on the built page:
// - Help › Honeycrisp Manual opens the stack window on the Home card, with
//   a stack icon per stack in docs/manual/index.md;
// - every card of every stack draws (a title, no error), walked with the
//   Next arrow, which wraps; Back retraces; Home returns;
// - every link on every card lands on a card that exists;
// - Find lists cards, and a hit opens its card;
// - the address follows the card, and a #manual/stack/card address opens there;
// - Type It on a Threadsnake example types it at >>>: the keys drain, the
//   screen changes.
//
//   node scripts/web-manual-e2e.mjs     (after scripts/build-web.sh)
//
// Chrome runs muted, always.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { parseIndex, parseStack } from "../web/www/manual.js";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
if (!existsSync(join(site, "manual/index.md"))) { console.error(`no ${site}/manual: run scripts/build-web.sh first`); process.exit(1); }
setTimeout(() => { console.log("FAIL the whole run took over 5 minutes"); process.exit(1); }, 5 * 60_000).unref();

const INDEX = parseIndex(readFileSync(join(site, "manual/index.md"), "utf8"));
const STACKS = Object.fromEntries(INDEX.filter((e) => existsSync(join(site, "manual", e.file)))
  .map((e) => [e.id, parseStack(readFileSync(join(site, "manual", e.file), "utf8"), e.id)]));
// Stacks not written yet are left off Home (and fail the unit tests).
const HOME = INDEX.filter((e) => STACKS[e.id]);
if (HOME.length < INDEX.length) console.log(`note: ${INDEX.length - HOME.length} stacks not written yet`);
const work = mkdtempSync(join(tmpdir(), "honeycrisp-manual-"));

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".md": "text/markdown" };
const page = createServer((req, res) => {
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;

const profile = mkdtempSync(join(tmpdir(), "honeycrisp-manual-profile-"));
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--autoplay-policy=no-user-gesture-required", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
process.on("exit", () => chrome.kill("SIGKILL"));
const wsUrl = await new Promise((resolve, reject) => {
  let err = "";
  chrome.stderr.on("data", (d) => { err += d; const m = err.match(/ws:\/\/\S+/); if (m) resolve(m[0]); });
  chrome.on("exit", () => reject(new Error(`chrome exited: ${err.slice(0, 500)}`)));
});
const ws = new WebSocket(wsUrl);
await new Promise((r) => ws.addEventListener("open", r));
let nextId = 0;
const pending = new Map(), errors = [];
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { const { resolve, reject } = pending.get(msg.id); pending.delete(msg.id); msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result); }
  else if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text);
  else if (msg.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(msg.params.type)) errors.push(msg.params.args.map((a) => a.value ?? a.description).join(" "));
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
await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });

async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 20_000) {
  const t = Date.now();
  for (;;) {
    const v = await page$(fn).catch(() => null);
    if (v) return v;
    if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}: ${JSON.stringify(await page$(SHOWN).catch((e) => e.message))} ${errors.slice(0, 3).join(" | ")} ${await page$("() => document.getElementById(\"manual-card\")?.textContent.slice(0, 200)").catch(() => "")}`);
    await sleep(100);
  }
}
const shot = async (name) => {
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(work, name), Buffer.from(data, "base64"));
  console.log(`     ${join(work, name)}`);
};
const LOADED = `() => !!window.honeycrisp && !!document.querySelector("#win-machine:not(.hidden)")`;
const SHOWN = `() => { const w = document.getElementById("win-manual"); if (w.classList.contains("hidden")) return null;
  return { title: document.querySelector("#manual-card h2 .t")?.dataset.text ?? null, where: document.getElementById("manual-where").dataset.text,
    icons: document.querySelectorAll("#manual-card .stackicon").length, hash: location.hash }; }`;
const shown = () => page$(SHOWN);
const nav = (n) => page$(`async (n) => document.querySelector('#win-manual [data-nav="' + n + '"]').click()`, n);
const BRIGHT = `() => { const c = document.getElementById("canvas"); const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
  let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] > 200 && d[i + 2] > 200) n++; return n; }`;

try {
  await cdp("Page.navigate", { url: `${origin}/` });
  await until("the page", LOADED);
  await page$(`async () => { localStorage.clear(); }`);
  await cdp("Page.navigate", { url: `${origin}/` });
  await until("the page", LOADED);
  await sleep(500);
  // A first visit offers the coach; get it out of the way.
  await page$(`async () => { const w = document.getElementById("win-coach"); if (!w.classList.contains("hidden")) w.querySelector(".close").click(); }`);

  // ---- 1. Help › Honeycrisp Manual: the Home card --------------------------
  check("Help has Honeycrisp Manual...", await page$(`async () => !!document.querySelector('[data-menu="help"] li[data-act="manual"]')`));
  await page$(`async () => document.querySelector('li[data-act="manual"]').click()`);
  let s = await until("the Home card", `() => { const s = (${SHOWN})(); return s?.icons ? s : null; }`);
  check("it opens on Home, a stack icon per stack", s.title === "The Honeycrisp Manual" && s.icons === HOME.length && s.where === "Home", JSON.stringify(s));
  await shot("manual-home.png");

  // ---- 2. Every card draws; Next wraps; every link lands -----------------
  const bad = [], badLinks = [];
  for (const e of HOME) {
    const st = STACKS[e.id];
    if (!st) { bad.push(`${e.id}: not written`); continue; }
    await page$(`async (i) => document.querySelectorAll("#manual-card .stackicon")[i].click()`, HOME.indexOf(e));
    for (let i = 0; i < st.cards.length; i++) {
      const got = await shown();
      const want = st.cards[i];
      if (got.title !== want.title.replace(/[‘’]/g, "'") && got.title !== want.title) bad.push(`${e.id} card ${i + 1}: shows "${got.title}", want "${want.title}"`);
      if (got.where !== `${st.title}  ${i + 1}/${st.cards.length}`) bad.push(`${e.id} card ${i + 1}: where "${got.where}"`);
      if (i === 1) { // the address settles a moment after the card
        await sleep(400);
        const h = (await shown()).hash;
        if (h !== `#manual/${e.id}/${want.id}`) bad.push(`${e.id} card ${i + 1}: address ${h}`);
      }
      // Code wraps, never scrolls sideways: Safari with always-on scroll
      // bars laid the Type It button over a sideways-scrolling code box.
      const sideways = await page$(`async () => [...document.querySelectorAll("#manual-card pre")].filter((p) => p.scrollWidth > p.clientWidth + 1).length`);
      if (sideways) bad.push(`${e.id} card ${i + 1}: ${sideways} code box(es) scroll sideways`);
      // Each in-manual link: its target exists (the page's own resolve).
      const links = await page$(`async () => [...document.querySelectorAll("#manual-card a.go")].map((a) => a.getAttribute("href"))`);
      for (const h of links) {
        const [, sid, cid] = h.match(/^#manual\/([^/]+)(?:\/(.+))?$/) ?? [];
        if (!STACKS[sid] || (cid && !STACKS[sid].cards.some((c) => c.id === cid))) badLinks.push(`${e.id}#${want.id} → ${h}`);
      }
      await nav("next");
    }
    const wrapped = await shown();
    if (wrapped.title !== st.cards[0].title) bad.push(`${e.id}: Next from the last card shows "${wrapped.title}", not the first`);
    await nav("home");
  }
  check("every card of every stack draws in order, with its address", bad.length === 0, bad.slice(0, 8).join("; "));
  check("every link on every card lands", badLinks.length === 0, badLinks.slice(0, 8).join("; "));

  // ---- 3. Links, Back, Home ------------------------------------------------
  const first = INDEX.find((e) => STACKS[e.id]);
  await page$(`async (i) => document.querySelectorAll("#manual-card .stackicon")[i].click()`, HOME.indexOf(first));
  const link = await page$(`async () => { const a = document.querySelector("#manual-card a.go"); if (!a) return null; const h = a.getAttribute("href"); a.click(); return h; }`);
  s = await shown();
  await sleep(400);
  s = await shown();
  check("a link opens its card", link && s.hash === link || (link && s.hash.startsWith(link + "/")), `${link} → ${s.hash}`);
  await nav("back");
  s = await shown();
  check("Back returns to the card the link was on", s.title === STACKS[first.id].cards[0].title, JSON.stringify(s));
  await nav("home");
  s = await shown();
  check("Home shows the Home card", s.where === "Home" && s.icons === HOME.length);

  // ---- 4. Find --------------------------------------------------------------
  const anyCard = Object.values(STACKS)[0].cards.at(-1);
  await page$(`async (q) => { const f = document.getElementById("manual-find"); f.value = q;
    f.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); }`, anyCard.title);
  const hits = await page$(`async () => [...document.querySelectorAll("#manual-card .hits a.go")].map((a) => a.textContent)`);
  check("Find lists the card whose title matches", hits.includes(anyCard.title), JSON.stringify(hits.slice(0, 5)));
  await page$(`async (t) => [...document.querySelectorAll("#manual-card .hits a.go")].find((a) => a.textContent === t).click()`, anyCard.title);
  s = await shown();
  check("a Find hit opens its card", s.title === anyCard.title, JSON.stringify(s));

  // ---- 5. A #manual address opens there --------------------------------------
  const deepStack = INDEX.findLast((e) => STACKS[e.id]), deepCard = STACKS[deepStack.id].cards[1];
  await cdp("Page.navigate", { url: `${origin}/#manual/${deepStack.id}/${deepCard.id}` });
  await until("the page", LOADED);
  s = await until("the deep-linked card", `() => { const s = (${SHOWN})(); return s?.title ? s : null; }`);
  check("#manual/stack/card opens on that card", s.title === deepCard.title, JSON.stringify(s));
  await page$(`async () => document.querySelector("#win-manual .close").click()`);
  await sleep(100);
  check("closing the manual clears the address", await page$(`async () => location.hash === ""`));

  // ---- 6. Type It ----------------------------------------------------------
  const ts = STACKS.threadsnake;
  const card = ts?.cards.find((c) => c.blocks.some((b) => b.type === "code" && b.lang === "python" && !b.code.includes("\n")));
  if (!card) check("a Threadsnake card with a one-line example to Type", false, "none found");
  else {
    await page$(`async () => document.getElementById("power-on").click()`);
    await until("the machine running", `() => window.honeycrisp.running`);
    // Palimpsest boots to >>> in a few hundred frames.
    await until("frames", `() => window.honeycrisp.stats.total > 600`, 60_000);
    await page$(`async (c) => { location.hash = ""; }`, null);
    await page$(`async (w) => document.querySelector('li[data-act="manual"]').click()`);
    await until("the manual", `() => { const s = (${SHOWN})(); return s?.title ? s : null; }`);
    // Through a link-free route: open the stack, then walk to the card.
    await page$(`async () => document.querySelector('#win-manual [data-nav="home"]').click()`);
    await page$(`async (i) => document.querySelectorAll("#manual-card .stackicon")[i].click()`, HOME.findIndex((e) => e.id === "threadsnake"));
    for (let i = 0; i < ts.cards.indexOf(card); i++) await nav("next");
    const before = await page$(BRIGHT);
    const said = await page$(`async () => { const b = document.querySelector("#manual-card .typeit .btn"); b.click();
      return b.parentElement.querySelector(".said").textContent; }`);
    check("Type It says it typed", said === "Typed at the machine.", said);
    await until("the typed keys read by the guest", `() => window.honeycrisp.typing === 0`, 30_000);
    await sleep(1500);
    const after = await page$(BRIGHT);
    check("the typed example changed the screen", after !== before, `${before} → ${after}`);
    await shot("manual-typeit.png");
  }
  // ---- 6b. Type It's label stays inside its button, at both pixel sizes ------
  // (the card's line height once made it taller than the button at --u 1.5).
  const spill = [];
  for (const [w, h] of [[1440, 900], [880, 560]]) {
    await cdp("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    await page$(`async () => { location.hash = "#manual/threadsnake/help"; }`);
    await sleep(400);
    const r = await page$(`async () => { const b = document.querySelector("#manual-card .typeit .btn"); if (!b) return null;
      const o = b.getBoundingClientRect(), i = b.querySelector(".t").getBoundingClientRect();
      return { o: [o.top, o.bottom, o.left, o.right], i: [i.top, i.bottom, i.left, i.right] }; }`);
    if (!r || r.i[0] < r.o[0] || r.i[1] > r.o[1] || r.i[2] < r.o[2] || r.i[3] > r.o[3]) spill.push(`${w}x${h}: ${JSON.stringify(r)}`);
  }
  check("Type It's label fits inside its button", spill.length === 0, spill.join("; "));

  // ---- 7. A phone: the window fits; no card pushes the page sideways ----------
  await cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
  await cdp("Page.navigate", { url: `${origin}/#manual/threadsnake` });
  await until("the page", LOADED);
  await until("the manual on a phone", `() => { const s = (${SHOWN})(); return s?.title ? s : null; }`);
  const wide = [];
  for (const e of HOME) {
    await page$(`async (id) => { location.hash = "#manual/" + id; }`, e.id);
    await sleep(150);
    for (let i = 0; i < STACKS[e.id].cards.length; i++) {
      const r = await page$(`async () => { const w = document.getElementById("win-manual").getBoundingClientRect(), c = document.getElementById("manual-card");
        return { left: w.left, right: w.right, over: c.scrollWidth - c.clientWidth, vw: innerWidth }; }`);
      if (r.left < 0 || r.right > r.vw || r.over > 1) wide.push(`${e.id} ${i + 1}: ${JSON.stringify(r)}`);
      await nav("next");
    }
  }
  check("on a phone every card fits the screen's width", wide.length === 0, wide.slice(0, 5).join("; "));
  await shot("manual-phone.png");
  check("no page errors", errors.length === 0, errors.slice(0, 5).join(" | "));
} catch (e) {
  console.log(`FAIL ${e.message}`);
  failed++;
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

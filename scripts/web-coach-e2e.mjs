// Getting Started (the coach, web/www/coach.js) in headless Chrome, against
// a local static server standing in for disks.ontologi.dev with the two
// disks the walkthrough teaches: deck (honeycrisp-disk --deck) and
// Minesweeper (examples/minesweeper). It checks that:
// - a desktop's first visit offers the coach; a phone's shows the phone
//   tutorial and no coach; after Not Now a reload shows nothing;
// - Show Me, then the visitor's own clicks (the library's Drive buttons,
//   Power On) walk it to step 5 by itself, and Power Off goes back to 4;
// - typing step 5's lines into the screen with the panel open reaches
//   step 6 (super hi-res) within U0's time plus half;
// - Part 2, with scripts/mock-openai.mjs as the model: saved Settings
//   finish step 7; Run Agent with This Goal opens the dialog with GOAL;
//   Run starts the agent (step 8); the scripted model sets MINES = 24 on
//   the disk and hands back (step 9), and step 10 shows; the key never
//   reaches localStorage, Remember unticked;
// - nothing is asked of any library before its window opens, and the real
//   one (blocked here) never.
//
//   node scripts/web-coach-e2e.mjs     (after scripts/build-web.sh)
//
// honeycrisp-disk comes from $CARGO_TARGET_DIR (or target/) release, built
// here if missing. Chrome runs muted, always.
import { createServer } from "node:http";
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { GOAL, START } from "../web/www/coach.js";
import { mockOpenAI } from "./mock-openai.mjs";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
if (!existsSync(join(site, "index.html"))) { console.error(`no ${site}: run scripts/build-web.sh first`); process.exit(1); }
setTimeout(() => { console.log("FAIL the whole run took over 8 minutes"); process.exit(1); }, 8 * 60_000).unref();

// U0 (mailbox #8): import MINES took 50 s, SHR came on under 1 s after main().
const U0_SECONDS = 51;

// ---- The two disks, as the library serves them -------------------------------
const work = mkdtempSync(join(tmpdir(), "honeycrisp-coach-"));
const tool = join(target, "release/honeycrisp-disk");
if (!existsSync(tool)) execFileSync("cargo", ["build", "--release", "--bin", "honeycrisp-disk"], { cwd: root, stdio: "inherit" });
const lib = join(work, "lib");
mkdirSync(join(lib, "disks"), { recursive: true });
execFileSync(tool, ["--deck", join(lib, "disks/deck-0.2.0.po")]);
const mines = join(work, "src/minesweeper");
cpSync(join(root, "examples/minesweeper"), mines, { recursive: true });
execFileSync(tool, [mines, join(lib, "disks/minesweeper-0.1.0.po"), "--800k", "--name", "MINESWPR"]);
const entry = (id, name, kind, version) => {
  const file = `disks/${id}-${version}.po`, b = readFileSync(join(lib, file));
  return { id, name, kind, version, file, bytes: b.length, sha256: createHash("sha256").update(b).digest("hex"), needs: "honeycrisp >= 0.2.7" };
};
writeFileSync(join(lib, "library.json"), JSON.stringify({ format: 1, updated: "2026-10-22T00:00:00Z",
  disks: [entry("deck", "deck UI library", "library", "0.2.0"), entry("minesweeper", "Minesweeper", "app", "0.1.0")] }, null, 1));

// ---- The page, and the stand-in library (another origin, CORS for the page's) --
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;
const asked = [];
const r2 = createServer((req, res) => {
  asked.push(req.url);
  res.setHeader("Access-Control-Allow-Origin", origin);
  const name = decodeURIComponent(new URL(req.url, "http://x").pathname).slice(1);
  const path = join(lib, name);
  if (!/^(disks\/)?[\w.-]+$/.test(name) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": name.endsWith(".json") ? "application/json" : "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => r2.listen(0, "127.0.0.1", r));
const libraryUrl = `http://127.0.0.1:${r2.address().port}/library.json`;

// The model for Part 2: it edits the file on the disk, checks it, hands back.
const KEY = "sk-coach-e2e";
const reply = (d, input) => JSON.stringify({ thought: "t", do: d, input });
const mock = await mockOpenAI({ origin, script: [
  reply("exec", [
    "s = open('/MINESWPR/MINES.py').read()",
    "f = open('/MINESWPR/MINES.py', 'w')",
    "f.write(s.replace('MINES = 16', 'MINES = 24'))",
    "f.close()",
    "print('MINES = 24', open('/MINESWPR/MINES.py').read().count('MINES = 24'))",
  ]),
  reply("done", ["24 mines now. Type import MINES, then MINES.main(), to play."]),
] });

// ---- Chrome over CDP ----------------------------------------------------------
const profile = mkdtempSync(join(tmpdir(), "honeycrisp-coach-profile-"));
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
const pending = new Map(), listeners = [];
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { const { resolve, reject } = pending.get(msg.id); pending.delete(msg.id); msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result); }
  else for (const l of listeners) l(msg);
});
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = ++nextId;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params, sessionId }));
});
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const cdp = (method, params) => send(method, params, sessionId);
listeners.push((m) => { if (m.method === "Page.javascriptDialogOpening") cdp("Page.handleJavaScriptDialog", { accept: true }).catch(() => {}); });
await cdp("Page.enable");
await cdp("Runtime.enable");
const realAsked = [];
listeners.push((m) => { if (m.method === "Network.requestWillBeSent" && m.params.request.url.includes("disks.ontologi.dev")) realAsked.push(m.params.request.url); });
await cdp("Network.enable");
await cdp("Network.setBlockedURLs", { urls: ["*disks.ontologi.dev*"] });
const DESK = { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false };
await cdp("Emulation.setDeviceMetricsOverride", DESK);

async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
const COACH = `() => { const w = document.getElementById("win-coach"); if (!w || w.classList.contains("hidden")) return null;
  const txt = (id) => document.getElementById(id)?.dataset.text ?? "";
  const btns = [...w.querySelectorAll(".buttons .btn")].filter((b) => !b.hidden).map((b) => b.querySelector(".t").dataset.text);
  return { title: txt("coach-title"), progress: txt("coach-progress"), stuck: txt("coach-stuck"),
    ticks: [...w.querySelectorAll("#coach-ticks .t")].map((t) => t.dataset.text), buttons: btns,
    pointed: [...document.querySelectorAll(".coach-point")].map((e) => e.id || e.dataset.act || e.getAttribute("aria-label") || e.className) }; }`;
const coach = () => page$(COACH);
async function until(what, fn, ms = 30_000) {
  const t = Date.now();
  for (;;) {
    const v = await page$(fn).catch(() => null);
    if (v) return v;
    if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}: coach ${JSON.stringify(await coach().catch(() => null))}`);
    await sleep(100);
  }
}
const atStep = (title, ms) => until(`the coach at "${title}"`, `() => { const c = (${COACH})(); return c?.title === ${JSON.stringify(title)} ? c : null; }`, ms);
const LOADED = `() => !!window.honeycrisp && !!document.querySelector("#win-machine:not(.hidden)")`;
const load = async () => { await cdp("Page.navigate", { url: `${origin}/` }); await sleep(300); await until("the page", LOADED); await sleep(500); };
const fresh = async (settings) => { await page$(`async (s) => { localStorage.clear(); if (s) localStorage.setItem("honeycrisp.settings", JSON.stringify(s)); }`, settings ?? null); };
const press = (scope, label) => page$(`async (scope, label) => {
  const t = [...document.querySelectorAll(scope + " .btn .t")].find((s) => s.dataset.text === label && !s.closest("button").hidden);
  if (!t) throw new Error("no button " + label);
  t.closest("button").click();
}`, scope, label);
/** A real click (pointer events and all) on a button in `scope`, by its label. */
async function click(scope, label) {
  const at = await page$(`async (scope, label) => {
    const t = [...document.querySelectorAll(scope + " .btn .t")].find((s) => s.dataset.text === label && !s.closest("button").hidden);
    if (!t) throw new Error("no button " + label);
    const r = t.closest("button").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }`, scope, label);
  for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "left", clickCount: 1 });
}
const act = (a) => page$(`async (a) => { document.querySelector('li[data-act="' + a + '"]').click(); }`, a);
const shot = async (name) => {
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(work, name), Buffer.from(data, "base64"));
  console.log(`     ${join(work, name)}`);
};
// Bright pixels on the screen: the text page changes when >>> comes back
// (how U0 timed the import).
const BRIGHT = `() => { const c = document.getElementById("canvas"); const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
  let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] > 200 && d[i + 2] > 200) n++; return n; }`;
async function type(text) {
  for (const ch of text) {
    const p = ch === "\n" ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch };
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await sleep(60);
  }
}

try {
  // ---- 1. A desktop's first visit: the offer, and no library asked ---------
  await cdp("Page.navigate", { url: `${origin}/` });
  await fresh();
  await load();
  const offer = await until("the offer", COACH, 10_000);
  check("a desktop's first visit offers the coach", offer.title === "Getting Started" && offer.buttons.includes("Show Me") && offer.buttons.includes("Not Now"), JSON.stringify(offer));
  check("the machine keeps the keyboard: its window is still the front one", await page$(`async () => document.getElementById("win-machine").classList.contains("front")`));
  check("Help lists Getting Started on a desktop", await page$(`async () => getComputedStyle(document.querySelector('li[data-act="coach"]')).display !== "none"`));
  await shot("coach-offer.png");
  // It never covers the machine window's info bar (the lamp row lives
  // there), at 1440x900 and at 1280x800.
  const clear = () => page$(`async () => { const c = document.getElementById("win-coach").getBoundingClientRect(), b = document.querySelector("#win-machine .infobar").getBoundingClientRect();
    return c.left >= b.right || c.right <= b.left || c.top >= b.bottom || c.bottom <= b.top; }`);
  check("the coach doesn't cover the info bar (1440x900)", await clear());
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await fresh();
  await load();
  await until("the offer at 1280x800", COACH, 10_000);
  check("nor at 1280x800", await clear());
  await shot("coach-offer-1280.png");
  await cdp("Emulation.setDeviceMetricsOverride", DESK);
  await load();
  await until("the offer again", COACH, 10_000);

  // ---- 2. Not Now, then a reload: nothing --------------------------------------
  await press("#win-coach", "Not Now");
  check("Not Now closes it", (await coach()) === null);
  await load();
  await sleep(1000);
  check("after Not Now, a reload shows nothing", (await coach()) === null);

  // ---- 3. A phone: the phone tutorial, no coach ---------------------------------
  await fresh();
  await cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
  await cdp("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  await load();
  const tut = await until("the phone tutorial", `() => document.querySelector("#dialog h2 .t")?.dataset.text ?? null`, 10_000);
  check("a phone's first visit shows the phone tutorial", tut === "Welcome to Honeycrisp", tut);
  check("and no coach", (await coach()) === null);
  check("and Help doesn't list it", await page$(`async () => getComputedStyle(document.querySelector('li[data-act="coach"]')).display === "none"`));
  await cdp("Emulation.setTouchEmulationEnabled", { enabled: false });
  await cdp("Emulation.setDeviceMetricsOverride", DESK);

  // ---- 4. Show Me, then the visitor's own clicks: to step 5 by itself -------
  check("nothing asked of a library yet", asked.length === 0 && realAsked.length === 0, JSON.stringify([asked, realAsked]));
  await fresh({ library: libraryUrl });
  await load();
  await until("the offer", COACH, 10_000);
  await press("#win-coach", "Show Me");
  let c = await atStep("The Disk Library");
  check("Show Me: step 1, Part 1 - 1 of 6, pointing at the File menu", c.progress === "Part 1 - 1 of 6" && c.pointed.includes("File"), JSON.stringify(c));
  check("and still nothing asked of a library", asked.length === 0 && realAsked.length === 0, JSON.stringify(asked));
  await act("library");
  c = await atStep("deck");
  check("the library open: step 2, pointing at deck's Drive 1", /drive 1/.test(c.pointed.join()) && c.ticks.join() === "* The Disk Library is open", JSON.stringify(c));
  await press('#win-library .disk[data-id="deck"]', "Drive 1");
  c = await atStep("Minesweeper");
  check("deck in: step 3", c.ticks.includes("* deck is in drive 1"), JSON.stringify(c));
  await press('#win-library .disk[data-id="minesweeper"]', "Drive 2");
  c = await atStep("Power On");
  check("Minesweeper in: step 4, pointing at Power On", c.pointed.includes("power-on") && c.ticks.includes("* Minesweeper is in drive 2"), JSON.stringify(c));
  await page$(`async () => { document.querySelector("#win-library .close").click(); }`);
  await page$(`async () => { document.getElementById("power-on").click(); }`);
  c = await atStep("Start the Game");
  check("Power On: step 5, by itself", c.progress === "Part 1 - 5 of 6", JSON.stringify(c));
  await sleep(500);
  check("powered on (the machine window grown): the coach still clear of its info bar", await clear());
  await shot("coach-powered.png");
  check("the library heard only the list and the two disks", asked.length === 3 && realAsked.length === 0, JSON.stringify([asked, realAsked]));
  await act("power");
  c = await atStep("Power On", 10_000);
  check("Power Off goes back to step 4", c.title === "Power On", JSON.stringify(c));
  await page$(`async () => { document.getElementById("power-on").click(); }`);
  await atStep("Start the Game");

  // ---- 5. Typing step 5's lines with the panel open: step 6 -------------------
  await sleep(3000); // to >>>
  const box = await page$(`async () => { const r = document.getElementById("canvas").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }`);
  for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: box.x, y: box.y, button: "left", clickCount: 1 });
  // A real click on the panel itself (its progress line) just before typing:
  // the machine stays the front window and the screen keeps the keys.
  const line = await page$(`async () => { const r = document.getElementById("coach-progress").getBoundingClientRect(); return { x: r.left + 4, y: r.top + r.height / 2 }; }`);
  for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: line.x, y: line.y, button: "left", clickCount: 1 });
  check("a click on the panel leaves the machine the front window and the screen the keys",
    await page$(`async () => document.getElementById("win-machine").classList.contains("front") && document.activeElement?.id === "canvas"`));
  await type(`${START[0]}\n`);
  const t0 = Date.now();
  await sleep(1500);
  const before = await page$(BRIGHT);
  await until(">>> after the import", `() => (${BRIGHT})() !== ${before}`, U0_SECONDS * 1500);
  await sleep(500);
  await type(`${START[1]}\n`);
  c = await atStep("Play", U0_SECONDS * 1500 - (Date.now() - t0));
  const secs = (Date.now() - t0) / 1000;
  check(`step 6 (super hi-res) within U0's time plus half (${secs.toFixed(1)} s of ${(U0_SECONDS * 1.5).toFixed(0)})`, secs <= U0_SECONDS * 1.5);
  check("step 6 offers Part 2", c.buttons.includes("Teach an AI to Change It") && c.buttons.includes("Done"), JSON.stringify(c));
  await sleep(4000);
  await shot("coach-game.png");

  // ---- 6. Part 2: settings, Run Agent with This Goal, the edit, hand-back -----
  // A real click on a coach button: it floats, so the machine stays the
  // front window, and the keys are handed back to the screen.
  await click("#win-coach", "Teach an AI to Change It");
  c = await atStep("Pythia Settings");
  check("after a click on a coach button the machine is still the front window, the screen has the keys",
    await page$(`async () => document.getElementById("win-machine").classList.contains("front") && document.activeElement?.id === "canvas"`));
  check("Teach an AI: Part 2 - 1 of 4, pointing at the Pythia menu", c.progress === "Part 2 - 1 of 4" && c.pointed.includes("Pythia") && c.ticks.length === 0, JSON.stringify(c));
  await act("pythia-settings");
  await until("Pythia Settings", `() => !document.getElementById("win-psettings").classList.contains("hidden")`);
  await page$(`async (url, key) => {
    const w = document.getElementById("win-psettings");
    w.querySelector('.popup[aria-label="Endpoint"]').click();
    [...document.querySelectorAll(".popup-list li")].find((li) => li.querySelector(".t")?.dataset.text === "Custom URL...").click();
    const set = (label, v) => { const i = w.querySelector('input[aria-label="' + label + '"]'); i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); };
    set("URL", url); set("Model", "mock/model"); set("API key", key);
    [...w.querySelectorAll(".btn .t")].find((t) => t.dataset.text === "Save").closest("button").click();
  }`, mock.url, KEY);
  c = await atStep("Run the Agent");
  check("Settings saved with a key: step 7 done", c.ticks.includes("* Pythia is set up") && c.buttons.includes("Run Agent with This Goal"), JSON.stringify(c));
  check("the key isn't in localStorage (Remember not ticked)", await page$(`async (k) => !Object.values(localStorage).some((v) => v.includes(k))`, KEY));
  await press("#win-coach", "Run Agent with This Goal");
  await until("Run Agent", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Run Agent"`);
  const dlg = await page$(`async () => ({ goal: document.querySelector('#dialog input[aria-label="Goal"]').value,
    target: [...document.querySelectorAll('#dialog input[type="radio"]')].findIndex((r) => r.checked) })`);
  check("Run Agent with This Goal opens the dialog with GOAL in the field, on Threadsnake", dlg.goal === GOAL && dlg.target === 0, JSON.stringify(dlg));
  await press("#dialog", "Run");
  // The card goes in at power on: the machine restarts, the disks stay.
  await until("the restart question", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Restart the machine?"`);
  await press("#dialog", "Restart");
  c = await atStep("Watch It Work", 60_000);
  check("Run starts the agent: step 8 done", c.ticks.includes("* The agent ran") && c.pointed.includes("win-pythia"), JSON.stringify(c));
  c = await atStep("Play the Harder Game", 120_000);
  check("the model's edit and hand-back: step 9 done, step 10 shows", c.progress === "Part 2 - 4 of 4" && c.buttons.join() === "Done", JSON.stringify(c));
  const after = JSON.stringify(mock.requests.at(-1)?.body.messages ?? []);
  check("the scripted model changed MINES.py on the disk to 24 mines", /MINES = 24 1/.test(after), after.slice(-600));
  check("the key never reached localStorage", await page$(`async (k) => !Object.values(localStorage).some((v) => v.includes(k))`, KEY));
  await shot("coach-part2.png");
  await press("#win-coach", "Done");
  check("Done closes the coach", (await coach()) === null);
  await page$(`async () => { window.onbeforeunload = null; }`);
  check("no request to disks.ontologi.dev at any point", realAsked.length === 0, JSON.stringify(realAsked));
} catch (e) {
  console.log(`FAIL ${e.message}`);
  failed++;
}
await mock.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

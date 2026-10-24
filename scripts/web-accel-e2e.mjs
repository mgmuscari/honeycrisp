// The accelerator preference (docs/design/accelerators.md U6), in headless
// Chrome: the three models offer their own caches (and the 1500 its DMA
// kit); Preferences > Accelerator > ZipGSX 16 MHz 32K with the counter delay off is saved, the
// status line shows it, it survives a reload, and at power on the machine
// has the card (the status line then reads the running core's card).
//
//   node scripts/web-accel-e2e.mjs [SHOTS_DIR]     (after scripts/build-web.sh)
//
// Chrome runs muted, always.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.argv[2] ?? mkdtempSync(join(tmpdir(), "honeycrisp-accel-"));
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

const profile = mkdtempSync(join(tmpdir(), "honeycrisp-accel-profile-"));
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
async function load() {
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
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
const status = () => page$(`() => document.getElementById("info-accel").dataset.text ?? ""`);
const saved = () => page$(`() => JSON.parse(localStorage.getItem("honeycrisp.settings") ?? "{}").accel ?? null`);
/** Click the element under `sel` whose drawn text is `text`. */
const clickText = (sel, text) => page$(`(sel, text) => {
  const el = [...document.querySelectorAll(sel)].find((e) => (e.querySelector(".t")?.dataset.text ?? e.dataset.text) === text);
  if (!el) return false;
  el.click();
  return true;
}`, sel, text);

await page$(`async () => { try { localStorage.clear(); } catch {} return true; }`).catch(() => {});
await load();
check("no card by default", (await status()) === "" && (await saved()) === null, `${await status()} / ${await saved()}`);

// Preferences > Accelerator: ZipGS, 16 MHz, 32K.
await page$(`() => { document.querySelector('li[data-act="prefs"]').click(); return true; }`);
await until("the Preferences dialog", `() => document.querySelectorAll('input[name="accel"]').length >= 2`);
// The card's own controls are off while None is chosen.
const cardControls = `() => [document.querySelector('button[aria-label="ZipGS clock"]'), document.querySelector('button[aria-label="ZipGS cache"]'),
  ...[...document.querySelectorAll("label.check")].filter((l) => l.closest("fieldset")?.querySelector("legend .t")?.dataset.text === "Accelerator").map((l) => l.querySelector("input"))]
  .map((e) => e ? e.disabled : "missing")`;
const none = await page$(cardControls);
check("with None, the clock, cache and switches are off", none.length > 2 && none.every((d) => d === true), JSON.stringify(none));
console.log(`     ${await shot("accel-none")}`);
/** Choose the radio labelled `label` in the Accelerator group. */
const chooseModel = (label) => page$(`(label) => {
  const r = [...document.querySelectorAll('input[name="accel"]')].find((i) => i.closest("label").querySelector(".t")?.dataset.text === label);
  if (!r) return false;
  r.checked = true; r.dispatchEvent(new Event("change"));
  return true;
}`, label);
const menuItems = (aria) => page$(`async (aria) => {
  document.querySelector('button[aria-label="' + aria + '"]').click();
  await new Promise((r) => setTimeout(r, 50));
  const items = [...document.querySelectorAll(".popup-list li .t")].map((t) => t.dataset.text);
  document.querySelector(".popup-list")?.remove();
  return items;
}`, aria);
const hasCheck = (text) => page$(`(text) => [...document.querySelectorAll("label.check .t")].some((t) => t.dataset.text === text)`, text);
check("the three models", JSON.stringify(await page$(`() => [...document.querySelectorAll('input[name="accel"]')].map((i) => i.closest("label").querySelector(".t").dataset.text)`))
  === JSON.stringify(["None", "ZipChip GS", "ZipChip GS Plus", "ZipGSX"]));
// The ZipChip GS: 8K as shipped, and its DMA kit.
check("ZipChip GS", await chooseModel("ZipChip GS"));
check("its cache: 8K only", JSON.stringify(await menuItems("ZipGS cache")) === JSON.stringify(["8K cache"]), JSON.stringify(await menuItems("ZipGS cache")));
check("its 1501 DMA kit is offered", await hasCheck("1501 DMA kit"));
check("the Plus: 16K, no kit", await chooseModel("ZipChip GS Plus") && JSON.stringify(await menuItems("ZipGS cache")) === JSON.stringify(["16K cache"]) && !(await hasCheck("1501 DMA kit")));
check("ZipGSX", await chooseModel("ZipGSX"));
check("all seven slot delays, slots 2 and 6 on as shipped", JSON.stringify(await page$(`() => [...document.querySelectorAll("label.check")]
  .filter((l) => /^Slot \\d delay$/.test(l.querySelector(".t")?.dataset.text ?? "")).map((l) => [l.querySelector(".t").dataset.text, l.querySelector("input").checked])`))
  === JSON.stringify([1, 2, 3, 4, 5, 6, 7].map((n) => [`Slot ${n} delay`, n === 2 || n === 6])));
check("its caches: all four", JSON.stringify(await menuItems("ZipGS cache")) === JSON.stringify(["8K cache", "16K cache", "32K cache", "64K cache"]));
const on = await page$(cardControls);
check("with a card, they're on", on.every((d) => d === false), JSON.stringify(on));
await page$(`() => { document.querySelector('button[aria-label="ZipGS clock"]').click(); return true; }`);
check("the clock menu offers 16 MHz", await clickText(".popup-list li", "16 MHz"));
await page$(`() => { document.querySelector('button[aria-label="ZipGS cache"]').click(); return true; }`);
check("the cache menu offers 32K", await clickText(".popup-list li", "32K cache"));
// U8: a DIP switch, the counter delay, off.
check("a switch: the counter delay off", await page$(`() => {
  const l = [...document.querySelectorAll("label.check")].find((e) => e.querySelector(".t")?.dataset.text === "Counter delay");
  if (!l) return false;
  const i = l.querySelector("input");
  if (!i.checked) return false; // on, as shipped
  i.checked = false; i.dispatchEvent(new Event("change"));
  return true;
}`));
console.log(`     ${await shot("accel-preferences")}`);
check("Accept", await clickText("button.btn", "Accept"));
await sleep(200);
check("saved as the core's spec", (await saved()) === "zipgsx:16:32:nocounter", String(await saved()));
check("the status line shows the chosen card", (await status()) === "ZipGSX 16 MHz 32K nocounter", await status());

await load();
check("it survives a reload", (await saved()) === "zipgsx:16:32:nocounter" && (await status()) === "ZipGSX 16 MHz 32K nocounter", `${await saved()} / ${await status()}`);

// Power on: the running machine has the card.
await page$(`() => { document.querySelector('li[data-act="power"]').click(); return true; }`);
await until("the machine running", `() => window.honeycrisp.running`).catch(async (e) => {
  console.log(`     dialog: ${await page$(`() => [...document.querySelectorAll("#dialog .t")].map((t) => t.dataset.text).join(" | ")`)}`);
  throw e;
});
await sleep(1000);
check("the running core reports the card", (await status()) === "ZipGSX 16 MHz 32K nocounter", await status());
console.log(`     ${await shot("accel-running")}`);

console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

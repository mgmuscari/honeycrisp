// The activity lights on the web (blinkenlights), in headless Chrome,
// muted: the built-in Palimpsest ROM, the SCSI card's ROM and the seek
// demo's 40SC (examples/scsi_demo) at ID 0. Powered on, the info bar's
// lamp row shows HD0 (and only it: no floppy, no modem); `import seekdemo`
// makes the drive work, and its lamp goes lit and dark as commands run
// ([QPM] 2.4.6). Screenshots of the page and of the row, taken lit, go to
// SHOTS_DIR.
//
//   node scripts/web-leds-e2e.mjs [SHOTS_DIR]     (after scripts/build-web.sh)
//
// Needs roms/341-0437-A.bin; builds the seek demo's disk with cargo.
import { createServer } from "node:http";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.argv[2] ?? mkdtempSync(join(tmpdir(), "honeycrisp-leds-"));
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
if (!existsSync(join(site, "index.html"))) { console.error(`no ${site}: run scripts/build-web.sh first`); process.exit(1); }
const SCSI_ROM = join(root, "roms/341-0437-A.bin");
if (!existsSync(SCSI_ROM)) { console.log(`skipped: no ${SCSI_ROM}`); process.exit(0); }
const work = mkdtempSync(join(tmpdir(), "honeycrisp-leds-files-"));
const built = spawnSync("cargo", ["run", "-q", "--release", "--example", "scsi_demo", "--", work], { cwd: root, stdio: ["ignore", "ignore", "inherit"] });
if (built.status !== 0) { console.error("the seek demo's disk didn't build"); process.exit(1); }
const SEEKDEMO = join(work, "SEEKDEMO.hda");

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const server = createServer((req, res) => {
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${server.address().port}`;

const profile = mkdtempSync(join(tmpdir(), "honeycrisp-hd-profile-"));
const downloads = join(profile, "downloads");
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--hide-scrollbars", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
process.on("exit", () => chrome.kill("SIGKILL"));
setTimeout(() => { console.log("FAIL the whole run took over 5 minutes"); process.exit(1); }, 5 * 60_000).unref();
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
// Leave-page prompts: recorded, and answered by `stay` (true: stay).
const dialogs = [];
let stay = false;
listeners.push((m) => {
  if (m.method !== "Page.javascriptDialogOpening") return;
  dialogs.push(m.params.type);
  cdp("Page.handleJavaScriptDialog", { accept: !stay }).catch(() => {});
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
  await sleep(500);
}
async function shot(name) {
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  const path = join(shots, `${name}.png`);
  writeFileSync(path, Buffer.from(data, "base64"));
  return path;
}
const act = (a) => page$(`(a) => { document.querySelector('li[data-act="' + a + '"]').click(); return true; }`, a);
/** Choose `file` in the file chooser that menu action `a` opens. */
async function choose(a, file) {
  await cdp("Page.setInterceptFileChooserDialog", { enabled: true });
  const chosen = new Promise((r) => listeners.push((m) => { if (m.method === "Page.fileChooserOpened") r(m.params.backendNodeId); }));
  await act(a);
  const node = await Promise.race([chosen, sleep(10_000).then(() => { throw new Error("no file chooser"); })]);
  await cdp("DOM.setFileInputFiles", { files: [file], backendNodeId: node });
  await sleep(800);
}
async function type(text) {
  for (const ch of text) {
    const p = ch === "\n" ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch };
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await sleep(80);
  }
}
const row = () => page$(`() => [...document.querySelectorAll("#lamps .lamp")].map((l) => l.dataset.lamp).join(" ")`);
const hdLit = () => page$(`() => !!document.querySelector('#lamps [data-lamp="HD0"] .led.lit')`);

await page$(`async () => { try { localStorage.clear(); } catch {} return true; }`).catch(() => {});
await load();
await choose("open-scsi-rom", SCSI_ROM);
await choose("open-hd", SEEKDEMO);
check("off: no lamp row", (await row()) === "", await row());
// The first-run coach floats over the machine window's right edge: Not Now.
await page$(`() => { const b = [...document.querySelectorAll("button")].find((b) => b.querySelector(".t")?.dataset.text === "Not Now"); b?.click(); return true; }`);
await act("power");
await until("the machine running", `() => window.honeycrisp.running`, 60_000);
await sleep(3000);
check("on: the row is the hard disk's lamp, nothing else", (await row()) === "HD0", await row());
await page$(`() => { document.getElementById("canvas").focus(); return true; }`);
await type("import seekdemo\n");
// Sample the lamp for 12 s; screenshot it lit (lit just before and after).
let lit = 0, dark = 0, pictured = false;
const t0 = Date.now();
while (Date.now() - t0 < 12_000) {
  const before = await hdLit();
  before ? lit++ : dark++;
  if (before && !pictured) {
    const box = await page$(`() => { const r = document.getElementById("lamps").getBoundingClientRect(); return { x: r.left - 8, y: r.top - 6, width: r.width + 16, height: r.height + 12 }; }`);
    // One at a time: a clipped, scaled capture changes the view.
    const full = await cdp("Page.captureScreenshot", { format: "png" });
    const clip = await cdp("Page.captureScreenshot", { format: "png", clip: { ...box, scale: 4 } });
    if (await hdLit()) {
      writeFileSync(join(shots, "leds-lit.png"), Buffer.from(full.data, "base64"));
      writeFileSync(join(shots, "leds-lit-row.png"), Buffer.from(clip.data, "base64"));
      pictured = true;
    }
  }
  await sleep(40);
}
console.log(`     HD0 lit in ${lit} of ${lit + dark} samples`);
check("the HD lamp goes lit and dark as the demo seeks", lit > 0 && dark > 0, `${lit} lit, ${dark} dark`);
check("a screenshot of it lit", pictured, shots);
const look = await page$(`() => { const l = document.querySelector('#lamps [data-lamp="HD0"] .led'); const r = l.getBoundingClientRect(); return { w: r.width, h: r.height }; }`);
check("the lamp is at least 12 x 8 page pixels", look.w >= 12 && look.h >= 8, JSON.stringify(look));
const fits = await page$(`() => { const row = document.getElementById("lamps").getBoundingClientRect(), bar = document.getElementById("lamps").parentElement.getBoundingClientRect(); return row.right <= bar.right && row.left >= bar.left; }`);
check("the row fits inside the info bar", fits);
console.log(`     shots: ${join(shots, "leds-lit.png")}, ${join(shots, "leds-lit-row.png")}`);
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

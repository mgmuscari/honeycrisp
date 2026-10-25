// Hard disks on the web (docs/design/scsi-hard-disk.md U7), in headless
// Chrome: File > Choose ROM (ROM 01) and Choose SCSI ROM, Attach Hard Disk
// (a ProDOS 8 boot volume as .hdv); it's remembered (IndexedDB "hd0", with
// its format) and survives a reload; Power On fits the card with it (no
// floppy: the slot scan boots it); Save a Copy downloads the same-size
// .hdv; New Blank Hard Disk makes Apple's 40SC (two volumes) at ID 1; and
// with the origin's quota cut, remembering a big disk fails and the page
// says so with its size, never silently. Preferences > Drive Sound's
// slider and place popup are saved and reach the running card.
//
//   node scripts/web-hd-e2e.mjs [SHOTS_DIR]     (after scripts/build-web.sh)
//
// Needs roms/rom01.bin, roms/341-0437-A.bin, roms/gsos604_System.Disk.po.
// Chrome runs muted, always.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = process.env.SITE ?? join(root, "dist/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.argv[2] ?? mkdtempSync(join(tmpdir(), "honeycrisp-hd-"));
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
if (!existsSync(join(site, "index.html"))) { console.error(`no ${site}: run scripts/build-web.sh first`); process.exit(1); }
const ROM = join(root, "roms/rom01.bin"), SCSI_ROM = join(root, "roms/341-0437-A.bin"), SYSTEM = join(root, "roms/gsos604_System.Disk.po");
for (const f of [ROM, SCSI_ROM, SYSTEM]) if (!existsSync(f)) { console.log(`skipped: no ${f}`); process.exit(0); }

// A ProDOS 8 boot volume: System.Disk with its root PRODOS entry pointed at
// SYSTEM/P8 (tests/ts_milestone.rs's p8_disk).
function entries(img, key) {
  const out = [];
  let blk = key, first = true;
  while (blk) {
    for (let s = 0; s < 13; s++) {
      if (first && s === 0) continue;
      const o = blk * 512 + 4 + s * 39;
      if (img[o] >> 4) out.push([o, String.fromCharCode(...img.subarray(o + 1, o + 1 + (img[o] & 15)))]);
    }
    first = false;
    blk = img[blk * 512 + 2] | img[blk * 512 + 3] << 8;
  }
  return out;
}
const img = new Uint8Array(readFileSync(SYSTEM));
const at = (list, n) => list.find((e) => e[1] === n)[0];
const rootDir = entries(img, 2), sys = at(rootDir, "SYSTEM");
const p8 = at(entries(img, img[sys + 0x11] | img[sys + 0x12] << 8), "P8"), d = at(rootDir, "PRODOS");
img.set(img.subarray(p8 + 0x10, p8 + 0x18), d + 0x10);
img[d] = (img[p8] & 0xf0) | (img[d] & 15);
const work = mkdtempSync(join(tmpdir(), "honeycrisp-hd-files-"));
const HDV = join(work, "P8BOOT.hdv");
writeFileSync(HDV, img);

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
const label = () => page$(`() => document.getElementById("label-hd").dataset.text ?? ""`);
const noteText = () => page$(`() => document.getElementById("info-fps").dataset.text ?? ""`);
/** What IndexedDB holds under `key`: {name, format, size} or null. */
const stored = (key) => page$(`(key) => new Promise((resolve) => {
  const r = indexedDB.open("honeycrisp", 1);
  r.onsuccess = () => { const g = r.result.transaction("files").objectStore("files").get(key);
    g.onsuccess = () => resolve(g.result ? { name: g.result.name, format: g.result.format, size: g.result.bytes.length } : null); g.onerror = () => resolve(null); };
  r.onerror = () => resolve(null);
})`, key);
const dialogText = () => page$(`() => [...document.querySelectorAll("#dialog .t")].map((t) => t.dataset.text).join(" | ")`);
const ids = (what) => page$(`() => JSON.stringify(window.honeycrisp.${what})`);
const clickText = (sel, text) => page$(`(sel, text) => {
  const el = [...document.querySelectorAll(sel)].find((e) => (e.querySelector(".t")?.dataset.text ?? e.dataset.text) === text);
  if (!el) return false;
  el.click();
  return true;
}`, sel, text);

await page$(`async () => { try { localStorage.clear(); } catch {} return true; }`).catch(() => {});
await load();
check("no hard disk by default", (await label()) === "Hard Disks" && (await stored("hd0")) === null, await label());

await choose("open-rom", ROM);
await choose("open-scsi-rom", SCSI_ROM);
check("the SCSI ROM is remembered", (await stored("scsirom"))?.size === 16384, JSON.stringify(await stored("scsirom")));
await choose("open-hd", HDV);
check("attached at ID 0", (await label()) === "1 Hard Disk", await label());
const kept = await stored("hd0");
check("remembered as hd0, with its format", kept?.name === "P8BOOT.hdv" && kept?.format === "hdv" && kept?.size === img.length, JSON.stringify(kept));

await load();
check("it survives a reload", (await label()) === "1 Hard Disk", await label());

// The drive's light ([QPM] 2.4.6: lit while a command runs): watched
// from power on, the HD icon's class should go lit and back while it boots.
await page$(`() => { window.__hdLed = []; new MutationObserver(() => window.__hdLed.push(document.getElementById("icon-hd").classList.contains("lit")))
  .observe(document.getElementById("icon-hd"), { attributes: true, attributeFilter: ["class"] }); return true; }`);
// Power on: no floppy, so the slot scan boots the hard disk.
await act("power");
await until("the machine running", `() => window.honeycrisp.running`, 60_000);
await sleep(8000);
check("the core has the card with the disk at ID 0", JSON.stringify(await page$(`() => window.honeycrisp.hardDisks`)) === "[0]",
  JSON.stringify(await page$(`() => window.honeycrisp.hardDisks`)));
console.log(`     ${await shot("hd-booted")}`);
const hdLed = await page$(`() => window.__hdLed`);
check("the HD light went on and off as the boot read the disk", hdLed.includes(true) && hdLed.lastIndexOf(false) > hdLed.indexOf(true), JSON.stringify(hdLed.slice(0, 12)));
check("and is dark once the machine waits", !(await page$(`() => document.getElementById("icon-hd").classList.contains("lit")`)));

// Preferences > Drive Sound: 50% by default; a slider, saved in settings,
// reaching the running card.
const vol = () => page$(`() => window.honeycrisp.driveVolume`);
check("the drives' sound at 50% by default", (await vol()) === 50, String(await vol()));
await act("prefs");
await until("the Drive Sound slider", `() => !!document.querySelector('input[aria-label="Drive sound volume"]')`);
await page$(`() => { const r = document.querySelector('input[aria-label="Drive sound volume"]'); r.value = 30; r.dispatchEvent(new Event("input")); return true; }`);
check("Accept", await clickText("button.btn", "Accept"));
await sleep(200);
check("the slider reaches the running card", (await vol()) === 30, String(await vol()));
check("and is saved in settings", (await page$(`() => JSON.parse(localStorage.getItem("honeycrisp.settings")).driveVolume`)) === 30);

// Preferences > Drive Sound's place: under the desk by default; a popup, saved
// in settings, reaching the running card.
const place = () => page$(`() => window.honeycrisp.drivePlace`);
check("the drives heard from under the desk by default", (await place()) === "under-desk", String(await place()));
await act("prefs");
await until("the Drive Sound place popup", `() => !!document.querySelector('button.popup[aria-label="Drive sound place"]')`);
await page$(`() => { document.querySelector('button.popup[aria-label="Drive sound place"]').click(); return true; }`);
await until("its list", `() => !!document.querySelector('.popup-list')`);
check("the popup lists the four places", (await page$(`() => [...document.querySelectorAll('.popup-list li')].length`)) === 4);
await page$(`() => { [...document.querySelectorAll('.popup-list li')].find((li) => li.querySelector('.t').dataset.text.includes("small room")).click(); return true; }`);
check("Accept", await clickText("button.btn", "Accept"));
await sleep(200);
check("the popup reaches the running card", (await place()) === "room", String(await place()));
check("and is saved in settings", (await page$(`() => JSON.parse(localStorage.getItem("honeycrisp.settings")).drivePlace`)) === "room");

// #40.2: the guest writes the disk (BASIC SAVEs a file at the hard disk's
// prompt); a reload then asks first, and staying keeps the machine.
async function type(text) {
  for (const ch of text) {
    const p = ch === "\n" ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch };
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await sleep(80);
  }
}
await page$(`() => { document.getElementById("canvas").focus(); return true; }`);
await type("SAVE /SYSTEM.DISK/DIRTY\n");
await sleep(4000);
stay = true;
await cdp("Page.reload").catch(() => {});
const tw = Date.now();
while (Date.now() - tw < 5000 && !dialogs.includes("beforeunload")) await sleep(100);
stay = false;
check("with a changed hard disk, a reload asks first (#40.2)", dialogs.includes("beforeunload"), JSON.stringify(dialogs));
check("and staying keeps the machine", await page$(`() => window.honeycrisp.running`));

// Save a Copy (the Hard Disks window): the same-size .hdv. (The Getting
// Started coach out of the way first, as a visitor would.)
await clickText("button.btn", "Not Now");
await page$(`() => { document.getElementById("icon-hd").dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; }`);
await sleep(400);
console.log(`     ${await shot("hd-window")}`);
check("Save a Copy", await clickText("button.btn", "Save a Copy"));
const t0 = Date.now();
while (Date.now() - t0 < 10_000 && !(existsSync(downloads) && readdirSync(downloads).some((f) => f === "P8BOOT.hdv"))) await sleep(200);
const dl = join(downloads, "P8BOOT.hdv");
check("downloaded as the same-size .hdv", existsSync(dl) && statSync(dl).size === img.length, existsSync(dl) ? String(statSync(dl).size) : "none");

// New Blank Hard Disk: Apple's 40SC by default, two volumes, at ID 1.
await act("blank-hd");
await until("the New Blank Hard Disk dialog", `() => document.querySelectorAll('input[name="hd-size"]').length === 4`);
const def = await page$(`() => [...document.querySelectorAll('input[name="hd-size"]')].find((i) => i.checked)?.closest("label").querySelector(".t").dataset.text`);
check("the 40SC is the default", /40SC/.test(def ?? "") && /2 volumes/.test(def ?? ""), def);
await page$(`() => { const i = document.querySelector('#dialog input[type="text"], .dialog input[type="text"]'); i.value = "WORK"; i.dispatchEvent(new Event("input")); return true; }`);
console.log(`     ${await shot("hd-new-blank")}`);
check("Create", await clickText("button.btn", "Create"));
await until("the restart offer", `() => [...document.querySelectorAll("#dialog .t")].some((t) => t.dataset.text === "Restart Now")`);
// #54.1: a drive changes only with the power off. Running, it waits.
const offer = await dialogText();
check("running, the new disk waits for the restart, and the page says so (#54.1)", /ID 1: WORK\.hda goes on at the next restart/.test(offer), offer);
console.log(`     ${await shot("hd-restart-offer")}`);
check("Later", await clickText("button.btn", "Later"));
await sleep(300);
check("the card still has only ID 0; ID 1 waits", (await ids("hardDisks")) === "[0]" && (await ids("hdChanges")) === "[1]", `${await ids("hardDisks")} ${await ids("hdChanges")}`);
const listed = await page$(`() => [...document.querySelectorAll("#item-body .t")].map((t) => t.dataset.text).join(" | ")`);
check("the open Hard Disks window lists it too (verifier #41), waiting, with Restart Now", /ID 1: WORK\.hda/.test(listed) && /goes on at the next restart/.test(listed) && /Restart Now/.test(listed), listed);
const blank = await stored("hd1");
check("remembered as hd1: an .hda of 82,020 blocks", blank?.format === "hda" && blank?.size === 82020 * 512, JSON.stringify(blank));

// A quota failure is said, with the size. A full browser's put succeeds
// and then the transaction aborts at commit (QuotaExceededError on the
// transaction, an abort event and no error event: the verifier's #41), so
// that is what's simulated for "hd2": the put goes through, then the
// transaction is aborted. (Chrome's Storage.overrideQuotaForOrigin didn't
// take in headless: the estimate still said 10 GB.)
await page$(`() => {
  const put = IDBObjectStore.prototype.put;
  IDBObjectStore.prototype.put = function (v, k) {
    const r = put.call(this, v, k);
    if (k === "hd2") { const t = this.transaction; r.addEventListener("success", () => t.abort()); }
    return r;
  };
  return true;
}`);
await act("blank-hd");
await until("the dialog again", `() => document.querySelectorAll('input[name="hd-size"]').length === 4`);
await page$(`() => { const i = document.querySelector('#dialog input[type="text"], .dialog input[type="text"]'); i.value = "BIG"; i.dispatchEvent(new Event("input")); return true; }`);
await clickText("button.btn", "Create");
let said = "";
const t1 = Date.now();
while (Date.now() - t1 < 15_000 && !/Couldn't remember/.test(said)) { said = await noteText(); await sleep(200); }
check("the failure is said, with the size", /Couldn't remember BIG\.hda \(40\.0 MB\)/.test(said), said);
check("nothing half-stored", (await stored("hd2")) === null);
await until("the restart offer", `() => [...document.querySelectorAll("#dialog .t")].some((t) => t.dataset.text === "Later")`);
await clickText("button.btn", "Later");
check("and the disk is still attached, waiting for the restart", (await ids("hdChanges")) === "[1,2]", await ids("hdChanges"));
console.log(`     ${await shot("hd-quota")}`);

// Restart Now (the window's): a power off, with its save offers, and on;
// the waiting disks are on the card.
await page$(`() => { document.getElementById("icon-hd").dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; }`);
await sleep(400);
check("Restart Now", await clickText("button.btn", "Restart Now"));
await sleep(500);
if (/Save changes/.test(await dialogText())) await clickText("button.btn", "Don't Save");
await until("the restart", `() => window.honeycrisp.running && JSON.stringify(window.honeycrisp.hardDisks) === "[0,1,2]"`);
check("after the restart all three are on the card, nothing waits", (await ids("hdChanges")) === "[]", await ids("hdChanges"));

// #4: IDs are stable. Remove ID 0 (the window's first Remove), reload:
// ID 1 is still ID 1, in its format; the next attach fills the gap at 0.
await page$(`() => { document.getElementById("icon-hd").dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; }`);
await sleep(400);
check("Remove ID 0", await clickText("button.btn", "Remove"));
await sleep(500);
if (/Save changes/.test(await dialogText())) await clickText("button.btn", "Don't Save");
await until("the restart offer", `() => [...document.querySelectorAll("#dialog .t")].some((t) => t.dataset.text === "Later")`);
const off = await dialogText();
check("running, ID 0 comes off at the restart (#54.1)", /ID 0: P8BOOT\.hdv comes off at the next restart/.test(off), off);
await clickText("button.btn", "Later");
await sleep(300);
check("until then it stays on the card, the others keep theirs", (await ids("hardDisks")) === "[0,1,2]" && (await ids("hdChanges")) === "[0]",
  `${await ids("hardDisks")} ${await ids("hdChanges")}`);
check("and forgotten", (await stored("hd0")) === null);
await load();
const one = await stored("hd1");
check("after a reload, ID 1 is still the 40SC .hda", (await label()) === "1 Hard Disk" && one?.format === "hda" && one?.name === "WORK.hda", `${await label()} ${JSON.stringify(one)}`);
await choose("open-hd", HDV);
check("the next attach takes the gap, ID 0", (await stored("hd0"))?.name === "P8BOOT.hdv" && (await label()) === "2 Hard Disks", await label());

console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

// The Disk Library (File > Disk Library...) in headless Chrome, against a
// local static server standing in for disks.ontologi.dev (library.json and
// disks/<id>-<version>.po, the bucket's layout), two disks
// built by honeycrisp-disk. It checks that:
// - nothing is asked of the library until the window opens; the default is
//   https://disks.ontologi.dev/library.json (blocked in Chrome here: a test
//   never reaches the real library);
// - a tampered file is refused (and drive 1 stays empty);
// - both disks insert, the machine boots, and Threadsnake's os.listdir
//   (typed by a Pythia agent, answered by the mock model) shows their files;
// - after a reload with the library server gone, the list is the one last
//   seen and a disk inserts from this browser's copy;
// - the page's own database is untouched (still v1, its remembered file kept);
//   the library keeps its downloads in a database of its own.
//
//   node scripts/web-library-e2e.mjs     (after scripts/build-web.sh)
//
// honeycrisp-disk comes from $CARGO_TARGET_DIR (or target/) release, built
// here if missing. Chrome runs muted, always.
import { createServer } from "node:http";
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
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
setTimeout(() => { console.log("FAIL the whole run took over 6 minutes"); process.exit(1); }, 6 * 60_000).unref();

// ---- Two disks, as scripts/pack-disk.sh would make them -----------------------
const work = mkdtempSync(join(tmpdir(), "honeycrisp-library-"));
const tool = join(target, "release/honeycrisp-disk");
if (!existsSync(tool)) execFileSync("cargo", ["build", "--release", "--bin", "honeycrisp-disk"], { cwd: root, stdio: "inherit" });
const folder = (name, files) => {
  const dir = join(work, "src", name);
  mkdirSync(dir, { recursive: true });
  for (const [f, text] of Object.entries(files)) writeFileSync(join(dir, f), text);
  return dir;
};
const lib = join(work, "lib");
mkdirSync(join(lib, "disks"), { recursive: true }); // the bucket's layout: library.json, disks/<id>-<version>.po
execFileSync(tool, [folder("libdemo", { "hello_lib.py": "def hello():\n    print('hello from the library')\n", "notes.txt": "A demo disk.\n" }), join(lib, "disks/libdemo-0.1.0.po"), "--name", "LIBDEMO"]);
execFileSync(tool, [folder("libdata", { "numbers.txt": "1 2 3\n" }), join(lib, "disks/libdata-1.0.0.po"), "--800k", "--name", "LIBDATA"]);
const entry = (id, name, kind, version, file, description) => {
  const b = readFileSync(join(lib, file));
  return { id, name, kind, version, description, file, bytes: b.length, sha256: createHash("sha256").update(b).digest("hex"), needs: "honeycrisp >= 0.2.6" };
};
const DEMO = entry("libdemo", "Library Demo", "library", "0.1.0", "disks/libdemo-0.1.0.po", "A module and a note, for the e2e.");
const DATA = entry("libdata", "Library Data", "data", "1.0.0", "disks/libdata-1.0.0.po", "Numbers on a 3.5-inch disk.");
// A disk for a later Honeycrisp: listed, its buttons off, the reason shown.
const FUTURE = { ...DEMO, id: "future", name: "Future Disk", needs: "honeycrisp >= 9.0" };
writeFileSync(join(lib, "library.json"), JSON.stringify({ format: 1, updated: "2026-10-19T12:00:00Z", disks: [DEMO, DATA, FUTURE] }, null, 1));

// ---- The page, and the stand-in for disks.ontologi.dev (another origin, CORS
// for the page's, as the real bucket allows its site and localhost) ---------
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  if (req.url === "/seed") { res.writeHead(200, { "Content-Type": "text/html" }).end("<!doctype html><title>seed</title>"); return; }
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;

const asked = [];
let tamper = false;
const sockets = new Set();
const r2 = createServer((req, res) => {
  asked.push(req.url);
  res.setHeader("Access-Control-Allow-Origin", origin);
  const name = decodeURIComponent(new URL(req.url, "http://x").pathname).slice(1);
  const path = join(lib, name);
  if (!/^(disks\/)?[\w.-]+$/.test(name) || !existsSync(path)) { res.writeHead(404).end(); return; }
  let body = readFileSync(path);
  if (tamper && name.endsWith(".po")) { body = Buffer.from(body); body[1024] ^= 0xff; }
  res.writeHead(200, { "Content-Type": name.endsWith(".json") ? "application/json" : "application/octet-stream" }).end(body);
});
r2.on("connection", (s) => { sockets.add(s); s.on("close", () => sockets.delete(s)); });
await new Promise((r) => r2.listen(0, "127.0.0.1", r));
const libraryUrl = `http://127.0.0.1:${r2.address().port}/library.json`;

const reply = (d, input) => JSON.stringify({ thought: "t", do: d, input });
const mock = await mockOpenAI({ origin, script: [
  reply("exec", ["import os", "print(os.listdir('/'))", "print(os.listdir('/LIBDATA'))"]),
  reply("done", ["Listed both disks."]),
] });

// ---- Chrome over CDP ----------------------------------------------------------
const profile = mkdtempSync(join(tmpdir(), "honeycrisp-library-profile-"));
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
// The real library is never reached from a test: Chrome blocks its host,
// and every request for it is counted (and must have been blocked).
const realAsked = [];
let realBlocked = 0;
const realIds = new Set();
listeners.push((m) => {
  if (m.method === "Network.requestWillBeSent" && m.params.request.url.includes("disks.ontologi.dev")) { realAsked.push(m.params.request.url); realIds.add(m.params.requestId); }
  if (m.method === "Network.loadingFailed" && realIds.has(m.params.requestId) && m.params.blockedReason) realBlocked++;
});
await cdp("Network.enable");
await cdp("Network.setBlockedURLs", { urls: ["*disks.ontologi.dev*"] });
await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });

async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 30_000) {
  const t = Date.now();
  for (;;) {
    const v = await page$(fn).catch(() => null);
    if (v) return v;
    if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}: status ${JSON.stringify(await page$(STATUS).catch(() => null))}`);
    await sleep(100);
  }
}
const waitFor = async (what, cond, ms = 60_000) => { const t = Date.now(); while (!cond()) { if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(50); } };
const READY = `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`;
const STATUS = `() => document.getElementById("library-status")?.dataset.text ?? null`;
const load = async () => { await cdp("Page.navigate", { url: `${origin}/` }); await sleep(300); await until("the page", READY); };
/** Click a button in a window by its label (in `scope`, a selector). */
const click = (scope, label) => page$(`async (scope, label) => {
  const t = [...document.querySelectorAll(scope + " .btn .t")].find((s) => s.dataset.text === label);
  if (!t) throw new Error("no button " + label);
  if (t.closest("button").disabled) throw new Error("disabled: " + label);
  t.closest("button").click();
}`, scope, label);
const field = (scope, label, value) => page$(`async (scope, label, value) => {
  const i = document.querySelector(scope + ' input[aria-label="' + label + '"]');
  i.value = value; i.dispatchEvent(new Event("input", { bubbles: true }));
}`, scope, label, value);
const act = (a) => page$(`async (a) => { document.querySelector('li[data-act="' + a + '"]').click(); }`, a);
const label = (slot) => page$(`async (slot) => document.getElementById("label-" + slot).dataset.text`, slot);
const disk = (id) => `#win-library .disk[data-id="${id}"]`;

try {
  // ---- 0. The page's database holding a remembered disk ------------------
  await cdp("Page.navigate", { url: `${origin}/seed` });
  await sleep(300);
  await page$(`async () => new Promise((resolve, reject) => {
    const r = indexedDB.open("honeycrisp", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("files");
    r.onsuccess = () => { const t = r.result.transaction("files", "readwrite");
      t.objectStore("files").put({ name: "OLD.po", bytes: new Uint8Array(143360) }, "disk1");
      t.oncomplete = () => { r.result.close(); resolve(true); }; };
    r.onerror = () => reject(r.error);
  })`);
  await page$(`async () => { localStorage.setItem("honeycrisp.settings", JSON.stringify({ tutorialSeen: true })); return true; }`);

  // ---- 1. The page loads; the library hears nothing ---------------------------
  await load();
  await until("the remembered disk", `() => document.getElementById("label-disk1").dataset.text === "OLD.po"`, 10_000).catch(() => {});
  check("a file remembered in the page's database is still there", (await label("disk1")) === "OLD.po", await label("disk1"));
  const stores = await page$(`async () => new Promise((resolve) => { const r = indexedDB.open("honeycrisp"); r.onsuccess = () => { resolve({ v: r.result.version, s: [...r.result.objectStoreNames] }); r.result.close(); }; })`);
  check("the page's database is untouched: v1, files only", stores.v === 1 && stores.s.join() === "files", JSON.stringify(stores));
  await sleep(1000);
  check("nothing is asked of the library on page load", asked.length === 0 && realAsked.length === 0, JSON.stringify([asked, realAsked]));

  // ---- 2. The window: the real library's URL (blocked here), then the stand-in --
  await act("library");
  await until("the window", `() => !document.getElementById("win-library").classList.contains("hidden")`);
  const deflt = await page$(`async () => document.querySelector('#win-library input[aria-label="Library"]').value`);
  check("the default URL is the website session's library", deflt === "https://disks.ontologi.dev/library.json", deflt);
  const none = await until("the default to fail", `() => { const s = document.getElementById("library-status")?.dataset.text ?? ""; return /reach/.test(s) && s; }`, 15_000);
  check("it is asked only once the window opens (blocked in this test, so said)", realAsked.length === 1 && realBlocked === realAsked.length && asked.length === 0 && /Can't reach the library at https:\/\/disks\.ontologi\.dev\/library\.json/.test(none), `${none} ${JSON.stringify(realAsked)} blocked ${realBlocked}`);
  await field("#win-library", "Library", libraryUrl);
  await click("#win-library", "Load");
  const listed = await until("the list", `() => { const s = document.getElementById("library-status").dataset.text; return /disks/.test(s) && s; }`);
  check("the list arrives", listed.startsWith("3 disks, updated 2026-10-19."), listed);
  const rows = await page$(`async () => [...document.querySelectorAll("#win-library .disk")].map((d) => [...d.querySelectorAll(".t")].map((t) => t.dataset.text).join(" | "))`);
  check("each disk shows its name, version, kind, size and description",
    rows.length === 3 && rows[0].startsWith("Library Demo | 0.1.0 - library - 140K | A module and a note, for the e2e.") && rows[1].includes("1.0.0 - data - 800K"), JSON.stringify(rows));
  const future = await page$(`async () => { const d = document.querySelector('#win-library .disk[data-id="future"]');
    return { off: [...d.querySelectorAll("button")].every((b) => b.disabled), why: d.querySelector(".problem .t")?.dataset.text }; }`);
  check("a disk needing a later Honeycrisp is listed, disabled, with the reason", future.off && /^Needs Honeycrisp 9\.0 or later; this is \d+\.\d+\.\d+\.$/.test(future.why), JSON.stringify(future));
  check("only the list was fetched", asked.length === 1 && asked[0] === "/library.json", JSON.stringify(asked));
  const { data: png } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(work, "disk-library.png"), Buffer.from(png, "base64"));
  console.log(`     ${join(work, "disk-library.png")}`);

  // ---- 3. A tampered file is refused --------------------------------------------
  // Drive 1 is empty, so nothing is in it but what the library inserts.
  tamper = true;
  await click(disk("libdemo"), "Drive 1");
  const refused = await until("the refusal", `() => { const s = document.getElementById("library-status").dataset.text; return /refused/.test(s) && s; }`);
  check("a tampered file is refused, by its SHA-256", /Library Demo: the file's SHA-256 doesn't match the library's; refused\./.test(refused), refused);
  check("and drive 1 stays empty", (await label("disk0")) === "Disk 1", await label("disk0"));
  const cached0 = await page$(`async () => new Promise((resolve) => { const r = indexedDB.open("honeycrisp-library"); r.onsuccess = () => { const q = r.result.transaction("library").objectStore("library").getAllKeys(); q.onsuccess = () => resolve(q.result); }; })`);
  check("and it isn't cached", !cached0.includes(DEMO.sha256), JSON.stringify(cached0));
  await page$(`async () => { const p = document.querySelector("#library-status"); return p.classList.contains("problem"); }`).then((p) => check("the refusal is shown as a problem", p));
  tamper = false;

  // ---- 4. Both disks in, from the network -------------------------------------
  await click(disk("libdemo"), "Drive 1");
  const in1 = await until("drive 1", `() => { const s = document.getElementById("library-status").dataset.text; return /is in drive 1/.test(s) && s; }`);
  check("Insert puts the disk in drive 1", in1 === "Library Demo 0.1.0 is in drive 1." && (await label("disk0")).startsWith("libdemo-"), `${in1} / ${await label("disk0")}`);
  await click(disk("libdata"), "Drive 2");
  await until("drive 2", `() => /is in drive 2/.test(document.getElementById("library-status").dataset.text)`);
  check("and the other in drive 2, over the remembered one", (await label("disk1")).startsWith("libdata-"), await label("disk1"));
  const cached = await page$(`async () => new Promise((resolve) => { const r = indexedDB.open("honeycrisp-library"); r.onsuccess = () => { const q = r.result.transaction("library").objectStore("library").getAllKeys(); q.onsuccess = () => resolve(q.result); }; })`);
  check("both are kept in this browser by their SHA-256", cached.includes(DEMO.sha256) && cached.includes(DATA.sha256), JSON.stringify(cached));
  const page2 = await page$(`async () => new Promise((resolve) => { const r = indexedDB.open("honeycrisp"); r.onsuccess = () => { resolve({ v: r.result.version, s: [...r.result.objectStoreNames] }); r.result.close(); }; })`);
  check("in a database of their own: the page's is still v1, files only", page2.v === 1 && page2.s.join() === "files", JSON.stringify(page2));
  await page$(`async () => { document.querySelector("#win-library .close").click(); }`);

  // ---- 5. Boot, and let the machine list the disks ---------------------------
  await act("pythia-settings");
  await until("Pythia Settings", `() => !document.getElementById("win-psettings").classList.contains("hidden")`);
  await page$(`async (url) => {
    const w = document.getElementById("win-psettings");
    w.querySelector('.popup[aria-label="Endpoint"]').click();
    [...document.querySelectorAll(".popup-list li")].find((li) => li.querySelector(".t")?.dataset.text === "Custom URL...").click();
    const set = (label, v) => { const i = w.querySelector('input[aria-label="' + label + '"]'); i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); };
    set("URL", url); set("Model", "mock/model"); set("API key", "sk-library-e2e");
    [...w.querySelectorAll(".btn .t")].find((t) => t.dataset.text === "Save").closest("button").click();
  }`, mock.url);
  await until("settings saved", `() => document.getElementById("win-psettings").classList.contains("hidden")`);
  await act("pythia-run");
  await until("Run Agent", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Run Agent"`);
  await page$(`async () => {
    const i = document.querySelector('#dialog input[aria-label="Goal"]'); i.value = "list the disks"; i.dispatchEvent(new Event("input", { bubbles: true }));
    [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Run").closest("button").click();
  }`);
  await waitFor("the agent's second call", () => mock.requests.length >= 2, 120_000);
  const seen = JSON.stringify(mock.requests[1].body.messages);
  // The printed lists, as the machine's screen showed them.
  const one = seen.match(/\['(?:hello_lib\.py|notes\.txt)', '(?:hello_lib\.py|notes\.txt)'\]/), two = seen.match(/\['numbers\.txt'\]/);
  check("os.listdir('/') prints drive 1's files", !!one && one[0].includes("hello_lib.py") && one[0].includes("notes.txt"), seen.slice(0, 800));
  check("os.listdir('/LIBDATA') prints drive 2's", !!two, seen.slice(0, 800));
  if (one && two) console.log(`     the machine printed ${one[0]} and ${two[0]}`);
  await page$(`async () => { window.onbeforeunload = null; }`);

  // ---- 6. Reload with the library gone: the list as last seen, the cache ----
  await new Promise((r) => { r2.close(r); for (const s of sockets) s.destroy(); });
  const before = asked.length;
  await load();
  await until("the remembered disks", `() => document.getElementById("label-disk0").dataset.text.startsWith("libdemo-")`, 10_000);
  await act("eject-0");
  await until("drive 1 empty", `() => document.getElementById("label-disk0").dataset.text === "Disk 1"`);
  await act("library");
  const url2 = await page$(`async () => document.querySelector('#win-library input[aria-label="Library"]').value`);
  check("the library's URL is remembered", url2 === libraryUrl, url2);
  const off = await until("the offline list", `() => { const s = document.getElementById("library-status").dataset.text; return /disks/.test(s) && s; }`);
  check("offline, the list is the one last seen, and says so", /^3 disks, updated 2026-10-19\. Offline: showing the library as last seen \(\d{4}-\d\d-\d\d\)\. Can't reach/.test(off), off);
  await click(disk("libdemo"), "Drive 1");
  const fromCache = await until("the cached insert", `() => { const s = document.getElementById("library-status").dataset.text; return /drive 1/.test(s) && s; }`);
  check("a disk inserts from this browser's copy", fromCache === "Library Demo 0.1.0 is in drive 1, from this browser's copy." && (await label("disk0")).startsWith("libdemo-"), fromCache);
  check("and the library heard nothing", asked.length === before);

  // ---- 7. Forget Remembered Files forgets the library's copies too ---------
  await act("forget");
  const left = await until("the library database emptied", `() => new Promise((resolve) => { const r = indexedDB.open("honeycrisp-library");
    r.onsuccess = () => { const q = r.result.transaction("library").objectStore("library").getAllKeys(); q.onsuccess = () => { r.result.close(); resolve(q.result.length === 0 ? "empty" : null); }; }; })`, 10_000).catch(() => "not empty");
  check("Forget Remembered Files empties the library's database (disks and the last-seen list)", left === "empty", left);
} catch (e) {
  console.log(`FAIL ${e.message}`);
  failed++;
}
await mock.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

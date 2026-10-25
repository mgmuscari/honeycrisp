// The modem in the browser, end to end (docs/design/honeycrisp-modem.md,
// Verification): the built page (dist/web, from scripts/build-web.sh) in
// headless Chrome (muted) over CDP, the real honeycrisp-relay on localhost,
// a TCP echo server and a TLS echo server (a throwaway certificate) on
// localhost. Threadsnake, from a disk, dials both through the page's modem:
// TCP through the relay, and TLS done inside the WASM (rustls-rustcrypto),
// the relay carrying only ciphertext. The servers must hear the guest's
// words; the page's Modem window must list both calls with their addresses.
//
//   scripts/build-web.sh && cargo build --release --bin honeycrisp-relay --bin honeycrisp-disk
//   node scripts/web-modem-e2e.mjs            # localhost only (the test)
//   node scripts/web-modem-e2e.mjs --live     # the shipped demo: https://example.com
//                                             # through the local relay (the network)
// BIN=dir (default target/release) finds the binaries; CHROME=path the browser.
// Steps print PASS/FAIL; exit 1 on any FAIL. Screenshots go to a temp folder.
import { createServer } from "node:http";
import { createServer as tcpServer } from "node:net";
import { createServer as tlsServer } from "node:tls";
import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = join(root, "dist/web");
const BIN = process.env.BIN ?? join(root, "target/release");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const LIVE = process.argv.includes("--live");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};
for (const f of [join(site, "index.html"), join(BIN, "honeycrisp-relay"), join(BIN, "honeycrisp-disk")]) {
  if (!existsSync(f)) { console.error(`missing ${f}: build first (see the header)`); process.exit(1); }
}
const work = mkdtempSync(join(tmpdir(), "honeycrisp-modem-e2e-"));

// ---- Local servers: an echo, a TLS echo -----------------------------------
const heard = { tcp: "", tls: "" };
const echo = tcpServer((c) => { c.on("data", (d) => { heard.tcp += d; c.write(d); }); c.on("error", () => {}); });
await new Promise((r) => echo.listen(0, "127.0.0.1", r));
execFileSync("openssl", ["ecparam", "-genkey", "-name", "prime256v1", "-out", join(work, "key.pem")]);
execFileSync("openssl", ["req", "-new", "-x509", "-key", join(work, "key.pem"), "-out", join(work, "cert.pem"), "-days", "1", "-subj", "/CN=localhost"]);
const tlsEcho = tlsServer({ key: readFileSync(join(work, "key.pem")), cert: readFileSync(join(work, "cert.pem")) }, (c) => {
  c.on("data", (d) => { heard.tls += d; c.write(d); }); c.on("error", () => {});
});
await new Promise((r) => tlsEcho.listen(0, "127.0.0.1", r));

// ---- The relay, its token ---------------------------------------------------
const token = "e2e".padEnd(64, "0");
writeFileSync(join(work, "token"), token);
const relayPort = 20000 + Math.floor(Math.random() * 20000);
const relayArgs = ["--bind", `127.0.0.1:${relayPort}`, "--token-file", join(work, "token")];
const relay = spawn(join(BIN, "honeycrisp-relay"), relayArgs, { stdio: ["ignore", "ignore", "pipe"] });
let relayLog = "";
await new Promise((resolve, reject) => {
  relay.stderr.on("data", (d) => { relayLog += d; if (relayLog.includes("listening")) resolve(); });
  relay.on("exit", (c) => reject(new Error(`relay exited ${c}: ${relayLog}`)));
});
const relayUrl = `ws://127.0.0.1:${relayPort}`;

// ---- The disks: the program, the library ----------------------------------
const prog = join(work, "prog");
mkdirSync(prog);
if (LIVE) {
  writeFileSync(join(prog, "https.py"), readFileSync(join(root, "examples/modem_demo/https.py")));
} else {
  writeFileSync(join(prog, "t.py"), `import socket, ssl
s = socket.create_connection(('127.0.0.1', ${echo.address().port}), timeout=20)
s.sendall('hello-tcp')
print('tcp', s.recv(64))
s.close()
ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE
t = ctx.wrap_socket(socket.create_connection(('127.0.0.1', ${tlsEcho.address().port}), timeout=20), server_hostname='localhost')
t.sendall('hello-tls')
print('tls', t.recv(64))
t.close()
print('DONE')
`);
}
execFileSync(join(BIN, "honeycrisp-disk"), [prog, join(work, "prog.po")]);
execFileSync(join(BIN, "honeycrisp-disk"), ["--deck", join(work, "deck.po")]);

// A decoy relay (audit F4, #L9): a URL planted in the page's storage must
// never get the token. It counts every connection attempt.
let decoyHits = 0;
const decoy = createServer((req, res) => res.writeHead(404).end());
decoy.on("upgrade", (req, sock) => { decoyHits++; sock.destroy(); });
await new Promise((r) => decoy.listen(0, "127.0.0.1", r));

// ---- The page, served from localhost ---------------------------------------
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  // A second page on the same origin (audit F4: the published origin
  // hosts other sites' pages too): it looks for the token in storage.
  if (req.url === "/other.html") { res.writeHead(200, { "Content-Type": "text/html" }).end("<!doctype html><title>other</title>"); return; }
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;

// ---- Chrome over CDP (muted) ------------------------------------------------
const profile = mkdtempSync(join(tmpdir(), "honeycrisp-modem-chrome-"));
// The page counts as public (as the published one is: mailbox #5), so
// Chrome's local network access stands between it and the relay until the
// user allows it.
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--window-size=1280,1000",
  `--ip-address-space-overrides=127.0.0.1:${page.address().port}=public`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const cleanup = () => { chrome.kill("SIGKILL"); relay.kill(); };
process.on("exit", cleanup);
setTimeout(() => { console.log("FAIL the whole run took over 4 minutes"); process.exit(1); }, 4 * 60_000).unref();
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
await cdp("Page.enable");
await cdp("Runtime.enable");
// Every text the info bar's note slot (#info-fps) shows, from page load on.
await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `window.__infoSeen = [];
  addEventListener("DOMContentLoaded", () => {
    const el = document.getElementById("info-fps");
    if (el) new MutationObserver(() => window.__infoSeen.push(el.dataset.text ?? "")).observe(el, { attributes: true, attributeFilter: ["data-text"] });
  });` });
const consoleLines = [];
listeners.push((m) => { if (m.method === "Runtime.consoleAPICalled") consoleLines.push(m.params.args.map((a) => a.value).join(" ")); });

async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 60_000) {
  const t = Date.now();
  for (;;) {
    const v = await page$(fn).catch(() => null);
    if (v) return v;
    if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`);
    await sleep(100);
  }
}
const waitFor = async (what, cond, ms) => { const t = Date.now(); while (!cond()) { if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(100); } };
const act = (a) => page$(`async (a) => document.querySelector('li[data-act="' + a + '"]').click()`, a);
const shot = async (name) => {
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  const f = join(work, name);
  writeFileSync(f, Buffer.from(data, "base64"));
  console.log(`     ${f}`);
};
async function insert(drive, file) {
  await cdp("Page.setInterceptFileChooserDialog", { enabled: true });
  const chosen = new Promise((resolve) => listeners.push((m) => { if (m.method === "Page.fileChooserOpened") resolve(m.params.backendNodeId); }));
  await act(`open-disk-${drive}`);
  const node = await Promise.race([chosen, sleep(10_000).then(() => { throw new Error("no file chooser"); })]);
  await cdp("DOM.setFileInputFiles", { files: [file], backendNodeId: node });
}
async function type(text) {
  for (const ch of text) {
    const enter = ch === "\n";
    const p = enter ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch };
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await sleep(60);
  }
}

/** Every storage the origin has, as one string (localStorage,
 *  sessionStorage, every IndexedDB database's every store). */
const STORAGE = `async () => {
  const parts = [JSON.stringify({ ...localStorage }), JSON.stringify({ ...sessionStorage })];
  for (const { name } of await indexedDB.databases()) {
    const db = await new Promise((r, x) => { const q = indexedDB.open(name); q.onsuccess = () => r(q.result); q.onerror = x; });
    for (const st of db.objectStoreNames) {
      parts.push(await new Promise((r) => { const q = db.transaction(st).objectStore(st).getAll(); q.onsuccess = () => r(JSON.stringify(q.result, (k, v) => v instanceof ArrayBuffer || ArrayBuffer.isView(v) ? "" : v)); q.onerror = () => r(""); }));
    }
    db.close();
  }
  return parts.join(" | ");
}`;
const holds = async (t) => (await page$(STORAGE)).includes(t);

try {
  // A token an older page stored (a 0.2.8 preview's "remember"): cleared on load.
  await cdp("Page.navigate", { url: origin + "/other.html" });
  await sleep(300);
  await page$(`async () => localStorage.setItem("honeycrisp.modem.token", "stale-token-from-a-preview")`);
  await cdp("Page.navigate", { url: origin + "/" });
  await until("the page", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  await insert(0, join(work, "prog.po"));
  await sleep(500);
  await insert(1, join(work, "deck.po"));
  await sleep(500);

  // Machine > Modem...: on, the relay, the token; Test Relay; Save.
  const setup = async () => {
  await act("modem");
  await until("the Modem dialog", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  await page$(`async (url, token) => {
    const d = document.getElementById("dialog");
    const set = (label, v) => { const i = d.querySelector('input[aria-label="' + label + '"]'); i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); };
    const c = [...d.querySelectorAll("label.check")].find((l) => l.querySelector(".t")?.dataset.text.startsWith("Modem on"));
    if (!c.querySelector("input").checked) c.querySelector("input").click();
    set("Relay", url); set("Token", token);
  }`, relayUrl, token);
  };
  await setup();
  const answer = () => until("Test Relay's answer", `() => [...document.querySelectorAll("#dialog p.note")].map((p) => p.dataset.text ?? "").find((s) => /relay answers|Not working/.test(s))`, 15_000);
  const testRelay = () => page$(`async () => [...document.getElementById("dialog").querySelectorAll(".btn .t")].find((t) => t.dataset.text === "Test Relay").closest("button").click()`);
  // Chrome asks before a page may reach this computer (local network
  // access, "loopback-network"); headless, nobody answers the prompt.
  await testRelay();
  const blocked = await answer();
  // (denied, headless: nobody to ask; a headed browser shows its prompt)
  check("Test Relay before the browser's permission: says so (not a hang, not 'no relay')", /blocks this page|permission/.test(blocked) && !/no relay/.test(blocked), blocked);
  // Allowed (as the user would at the prompt), the page loads again: the
  // modem's switch is off at every visit, so it's set up again too.
  await send("Browser.setPermission", { permission: { name: "loopback-network" }, setting: "granted", origin });
  await cdp("Page.reload");
  await sleep(500);
  await until("the page again", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  // #L9, with the browser now letting the page reach this computer (so a
  // decoy dial would land): a relay URL planted in storage, a reload; the
  // field shows the default, and a token typed with no URL typed goes
  // nowhere near the decoy.
  await page$(`async (u) => localStorage.setItem("honeycrisp.modem.relay", u)`, `ws://127.0.0.1:${decoy.address().port}`);
  await cdp("Page.reload");
  await sleep(500);
  await until("the page after the plant", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  await act("modem");
  await until("the Modem dialog", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  const shown = await page$(`async () => document.querySelector('#dialog input[aria-label="Relay"]').value`);
  check("F4/#L9: a planted relay URL isn't taken up (the field shows the default)", shown === "ws://127.0.0.1:6502", shown);
  await page$(`async (token) => {
    const i = document.querySelector('#dialog input[aria-label="Token"]'); i.value = token; i.dispatchEvent(new Event("input", { bubbles: true }));
    [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Test Relay").closest("button").click();
  }`, token);
  await sleep(1500);
  check("F4/#L9: the decoy never heard from the page", decoyHits === 0, `${decoyHits} connections`);
  check("F4/#L9: and the page holds no relay URL in storage", !(await holds(`127.0.0.1:${decoy.address().port}`)));
  await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Cancel").closest("button").click()`);
  await setup();
  await testRelay();
  const tested = await answer();
  check("Test Relay once allowed: the relay answers and takes the token", /relay answers/.test(tested), tested);
  await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Save").closest("button").click()`);
  // Audit F4: the token is never stored, anywhere a page on this origin
  // could read it, before or after a reload; an old one is gone.
  check("F4: the token isn't in any storage after Save", !(await holds(token)));
  check("F4: a token an older page stored was cleared on load", !(await holds("stale-token-from-a-preview")));

  await act("power");
  await until("the machine on", `() => window.honeycrisp.running`);
  await sleep(4000);
  await type(LIVE ? "import https\n" : "import t\n");

  if (LIVE) {
    await sleep(45_000);
    await shot("web-https-demo.png");
  } else {
    await waitFor("the TCP echo to hear the guest", () => heard.tcp.includes("hello-tcp"), 90_000);
    check("TCP through the relay: the echo server heard the guest", heard.tcp === "hello-tcp", heard.tcp);
    await waitFor("the TLS echo to hear the guest", () => heard.tls.includes("hello-tls"), 90_000);
    check("TLS done in the WASM: the TLS server heard the guest's plaintext", heard.tls === "hello-tls", heard.tls);
    await sleep(3000);
    await shot("web-modem-e2e.png");
    // The Hayes panel ([HAYES] pp.2-7, 2-8): shown with the modem on; the
    // calls lit TR, SD, RD, OH and CD at some point; MR stays on.
    const seen = await page$(`() => window.honeycrisp.ledsSeen`);
    const row = await page$(`() => [...document.querySelectorAll("#lamps .lamp")].map((l) => l.dataset.lamp).join(" ")`);
    check("the lamp row shows the Hayes panel", row.endsWith("HS AA CD OH RD SD TR MR"), row);
    const bits = { MR: 1 << 17, TR: 1 << 18, SD: 1 << 19, RD: 1 << 20, OH: 1 << 21, CD: 1 << 22 };
    for (const [name, bit] of Object.entries(bits)) check(`the panel's ${name} lit during the calls`, (seen & bit) !== 0, `${seen.toString(16)}`);
    check("MR lit now", await page$(`() => document.querySelector('#lamps [data-lamp="MR"] .led').classList.contains("lit")`));
    // Maddy, 2026-10-25: the modem's lines go to the Modem Log window, never
    // across the info bar.
    check("the info bar never showed a modem line", !(await page$(`() => window.__infoSeen.some((t) => /127\\.0\\.0\\.1|CONNECT|NO CARRIER|dial/i.test(t))`)),
      JSON.stringify(await page$(`() => window.__infoSeen.slice(-6)`)));
    await act("modem-log");
    const logged = await page$(`() => [...document.querySelectorAll("#modem-log .t")].map((t) => t.dataset.text)`);
    check("Modem Log opens from the menu", await page$(`() => !document.getElementById("win-modemlog").classList.contains("hidden")`));
    check("the Modem Log holds the calls' lines", logged.some((l) => l.includes(String(echo.address().port))), JSON.stringify(logged.slice(-6)));
  }
  await act("modem");
  await until("the Modem dialog again", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  const calls = await page$(`async () => [...document.querySelectorAll("#dialog fieldset .note .t")].map((t) => t.dataset.text)`);
  console.log(`     calls: ${JSON.stringify(calls)}`);
  if (LIVE) {
    check("the call to example.com is listed with its address", calls.some((c) => /^example\.com:443 \(\d+\.\d+\.\d+\.\d+:443\): CONNECT/.test(c)), JSON.stringify(calls));
  } else {
    check("both calls listed, each with the address the relay reached", calls.some((c) => c.startsWith(`127.0.0.1:${echo.address().port} (127.0.0.1:${echo.address().port}): CONNECT`))
      && calls.some((c) => c.startsWith(`127.0.0.1:${tlsEcho.address().port} (127.0.0.1:${tlsEcho.address().port}): CONNECT`) && c.includes("certificate NOT checked")), JSON.stringify(calls));
  }
  await shot(LIVE ? "web-https-calls.png" : "web-modem-calls.png");
  check("F4: still in no storage after the calls", !(await holds(token)));
  await cdp("Page.navigate", { url: origin + "/other.html" });
  await sleep(300);
  check("F4: a second page on the origin finds no token in any storage", !(await holds(token)));
  await cdp("Page.navigate", { url: origin + "/" });
  await until("the page once more", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  check("F4: and the page, reloaded, has none either", !(await holds(token)));
} catch (e) {
  console.log(`FAIL ${e.message}`);
  const notes = await page$(`async () => [...document.querySelectorAll("#dialog p")].map((p) => p.dataset.text ?? p.innerText)`).catch((x) => String(x));
  console.log(`     the dialog: ${JSON.stringify(notes)}`);
  console.log(`     console: ${JSON.stringify(consoleLines.slice(-10))}`);
  console.log(`     relay: ${relayLog.slice(-400)}`);
  failed++;
}
cleanup();
echo.close();
tlsEcho.close();
decoy.close();
page.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

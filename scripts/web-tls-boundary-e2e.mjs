// The trust boundary, full stack (the modem-verifier's proof, kept as an
// occasional e2e: docs/release-checklist.md). For a web tls:// dial the
// relay's forwarded wire bytes never hold the guest's plaintext, while the
// TLS echo server (after decryption) does; a plain dial is the control, its
// plaintext on the wire, so the capture can see plaintext. The built page in
// headless Chrome (muted), the real relay, localhost only. The fast version
// runs every time: modem::tls::tests::the_carrier_never_sees_the_guests_plaintext.
//
//   scripts/build-web.sh && cargo build --release --bin honeycrisp-relay --bin honeycrisp-disk
//   node scripts/web-tls-boundary-e2e.mjs      (BIN=dir, CHROME=path)
import { createServer } from "node:http";
import { createServer as tcpServer, connect as netConnect } from "node:net";
import { createServer as tlsServer } from "node:tls";
import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const site = join(root, "dist/web");
const BIN = process.env.BIN ?? join(root, "target/release");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
for (const f of [join(site, "index.html"), join(BIN, "honeycrisp-relay"), join(BIN, "honeycrisp-disk")]) {
  if (!existsSync(f)) { console.error(`missing ${f}: build first (see the header)`); process.exit(1); }
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => { console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`); if (!ok) failed++; };
const work = mkdtempSync(join(tmpdir(), "tls-boundary-"));
const TLS_CANARY = "PLAINTEXT-OVER-TLS-xZ9q2w";
const TCP_CANARY = "PLAINTEXT-OVER-TCP-xZ9q2w";

// ---- echo servers: a TLS echo (records decrypted), a plain TCP echo --------
let tlsHeard = "", tcpHeard = "";
execFileSync("openssl", ["ecparam", "-genkey", "-name", "prime256v1", "-out", join(work, "key.pem")]);
execFileSync("openssl", ["req", "-new", "-x509", "-key", join(work, "key.pem"), "-out", join(work, "cert.pem"), "-days", "1", "-subj", "/CN=localhost"]);
const tlsEcho = tlsServer({ key: readFileSync(join(work, "key.pem")), cert: readFileSync(join(work, "cert.pem")) }, (c) => { c.on("data", (d) => { tlsHeard += d; c.write(d); }); c.on("error", () => {}); });
await new Promise((r) => tlsEcho.listen(0, "127.0.0.1", r));
const tcpEcho = tcpServer((c) => { c.on("data", (d) => { tcpHeard += d; c.write(d); }); c.on("error", () => {}); });
await new Promise((r) => tcpEcho.listen(0, "127.0.0.1", r));

// ---- recording proxies: sit on the relay's TCP connection to the dest ------
function recProxy(upstreamPort) {
  const rec = [];
  const srv = tcpServer((client) => {
    const up = netConnect(upstreamPort, "127.0.0.1");
    client.on("data", (d) => { rec.push(Buffer.from(d)); up.write(d); });  // relay -> upstream
    up.on("data", (d) => { rec.push(Buffer.from(d)); client.write(d); });  // upstream -> relay
    const end = () => { try { up.end(); } catch {} try { client.end(); } catch {} };
    client.on("close", end); up.on("close", end); client.on("error", () => {}); up.on("error", () => {});
  });
  return { srv, bytes: () => Buffer.concat(rec) };
}
const pTls = recProxy(tlsEcho.address().port);
const pTcp = recProxy(tcpEcho.address().port);
await new Promise((r) => pTls.srv.listen(0, "127.0.0.1", r));
await new Promise((r) => pTcp.srv.listen(0, "127.0.0.1", r));
const tlsPort = pTls.srv.address().port, tcpPort = pTcp.srv.address().port;

// ---- the relay (the real web transport), its token -------------------------
const token = "e2e".padEnd(64, "0");
writeFileSync(join(work, "token"), token);
const relayPort = 20000 + Math.floor(Math.random() * 20000);
const relay = spawn(join(BIN, "honeycrisp-relay"), ["--bind", `127.0.0.1:${relayPort}`, "--token-file", join(work, "token"), "--private", "127.0.0.1"], { stdio: ["ignore", "ignore", "pipe"] });
let relayLog = "";
await new Promise((resolve, reject) => { relay.stderr.on("data", (d) => { relayLog += d; if (relayLog.includes("listening")) resolve(); }); relay.on("exit", (c) => reject(new Error(`relay exited ${c}`))); });
const relayUrl = `ws://127.0.0.1:${relayPort}`;

// ---- disks: the guest program + the deck/socket/ssl library ----------------
const prog = join(work, "prog"); mkdirSync(prog);
writeFileSync(join(prog, "t.py"), `import socket, ssl
ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE
t = ctx.wrap_socket(socket.create_connection(('127.0.0.1', ${tlsPort}), timeout=20), server_hostname='localhost')
t.sendall('${TLS_CANARY}')
print('tls', t.recv(64))
t.close()
c = socket.create_connection(('127.0.0.1', ${tcpPort}), timeout=20)
c.sendall('${TCP_CANARY}')
print('tcp', c.recv(64))
c.close()
print('DONE')
`);
execFileSync(join(BIN, "honeycrisp-disk"), [prog, join(work, "prog.po")]);
execFileSync(join(BIN, "honeycrisp-disk"), ["--deck", join(work, "deck.po")]);

// ---- the page, served from localhost, forced public ------------------------
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  const p = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!p.startsWith(site) || !existsSync(p)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(p)] ?? "application/octet-stream" }).end(readFileSync(p));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;

// ---- Chrome over CDP (muted) -----------------------------------------------
const profile = mkdtempSync(join(tmpdir(), "tlsb-chrome-"));
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--window-size=1280,1000",
  `--ip-address-space-overrides=127.0.0.1:${page.address().port}=public`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const cleanup = () => { chrome.kill("SIGKILL"); relay.kill(); };
process.on("exit", cleanup);
setTimeout(() => { console.log("FAIL the whole run took over 4 minutes"); process.exit(1); }, 4 * 60_000).unref();
const wsUrl = await new Promise((resolve, reject) => { let err = ""; chrome.stderr.on("data", (d) => { err += d; const m = err.match(/ws:\/\/\S+/); if (m) resolve(m[0]); }); chrome.on("exit", () => reject(new Error(`chrome exited: ${err.slice(0, 500)}`))); });
const ws = new WebSocket(wsUrl); await new Promise((r) => ws.addEventListener("open", r));
let nextId = 0; const pending = new Map(), listeners = [];
ws.addEventListener("message", (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { const { resolve, reject } = pending.get(msg.id); pending.delete(msg.id); msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result); } else for (const l of listeners) l(msg); });
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { const id = ++nextId; pending.set(id, { resolve, reject }); ws.send(JSON.stringify({ id, method, params, sessionId })); });
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const cdp = (method, params) => send(method, params, sessionId);
await cdp("Page.enable"); await cdp("Runtime.enable");
async function page$(fn, ...args) { const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value; }
async function until(what, fn, ms = 60_000) { const t = Date.now(); for (;;) { const v = await page$(fn).catch(() => null); if (v) return v; if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(100); } }
const waitFor = async (what, cond, ms) => { const t = Date.now(); while (!cond()) { if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(100); } };
const act = (a) => page$(`async (a) => document.querySelector('li[data-act="' + a + '"]').click()`, a);
const shot = async (name) => { const { data } = await cdp("Page.captureScreenshot", { format: "png" }); writeFileSync(join(work, name), Buffer.from(data, "base64")); console.log("     " + join(work, name)); };
async function insert(drive, file) { await cdp("Page.setInterceptFileChooserDialog", { enabled: true }); const chosen = new Promise((resolve) => listeners.push((m) => { if (m.method === "Page.fileChooserOpened") resolve(m.params.backendNodeId); })); await act(`open-disk-${drive}`); const node = await Promise.race([chosen, sleep(10_000).then(() => { throw new Error("no file chooser"); })]); await cdp("DOM.setFileInputFiles", { files: [file], backendNodeId: node }); }
async function type(text) { for (const ch of text) { const enter = ch === "\n"; const p = enter ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch }; await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p }); await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p }); await sleep(60); } }

try {
  await cdp("Page.navigate", { url: origin + "/" });
  await until("the page", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  await insert(0, join(work, "prog.po")); await sleep(500);
  await insert(1, join(work, "deck.po")); await sleep(500);
  await send("Browser.setPermission", { permission: { name: "loopback-network" }, setting: "granted", origin });
  await act("modem");
  await until("the Modem dialog", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  await page$(`async (url, token) => { const d = document.getElementById("dialog"); const set = (label, v) => { const i = d.querySelector('input[aria-label="' + label + '"]'); i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); }; const c = [...d.querySelectorAll("label.check")].find((l) => l.querySelector(".t")?.dataset.text.startsWith("Modem on")); if (!c.querySelector("input").checked) c.querySelector("input").click(); set("Relay", url); set("Token", token); set("Also allow", "127.0.0.1"); }`, relayUrl, token);
  await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Save").closest("button").click()`);
  await act("power");
  await until("the machine on", `() => window.honeycrisp.running`);
  await sleep(4000);
  await type("import t\n");
  try { await waitFor("both echoes to hear the guest", () => tlsHeard.includes(TLS_CANARY) && tcpHeard.includes(TCP_CANARY), 90_000); } catch {}
  await sleep(1000);
  await shot("tls-boundary-screen.png");
  const tlsWire = pTls.bytes(), tcpWire = pTcp.bytes();
  // The property.
  check("TLS dial: guest plaintext ABSENT from the relay's wire bytes (both directions)", !tlsWire.includes(TLS_CANARY), `wire ${tlsWire.length}B`);
  check("TLS dial: the TLS echo server DID see the plaintext (after decryption)", tlsHeard.includes(TLS_CANARY), JSON.stringify(tlsHeard.slice(0, 40)));
  check("TLS dial: the relay's wire bytes are a TLS stream (first record is handshake 0x16)", tlsWire.length > 0 && tlsWire[0] === 0x16, tlsWire.length ? "0x" + tlsWire[0].toString(16) : "empty");
  // The control: a plain dial's plaintext IS on the wire (so the capture can see plaintext).
  check("CONTROL tcp dial: plaintext IS present on the relay's wire bytes", tcpWire.includes(TCP_CANARY), `wire ${tcpWire.length}B`);
  check("sanity: the TLS canary never leaked onto the plain path either", !tcpWire.includes(TLS_CANARY) && !tlsWire.includes(TCP_CANARY));
  check("the relay carried both dials (it was the transport, not bypassed)", (relayLog.match(/connected to/g) || []).length >= 2, relayLog.slice(-240));
  console.log("     relay:", JSON.stringify(relayLog.split("\n").filter((l) => /connected|ended/.test(l))));
  console.log(`     tls wire head: ${tlsWire.slice(0, 16).toString("hex")}`);
} catch (e) {
  console.log(`FAIL ${e.message}`); console.log("relay:", relayLog.slice(-300)); failed++;
}
cleanup(); tlsEcho.close(); tcpEcho.close(); pTls.srv.close(); pTcp.srv.close(); page.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);

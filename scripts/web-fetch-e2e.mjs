// Fetch mode in the browser, end to end (design honeycrisp-modem decision 8,
// U9; mailbox #L10): the built page in headless Chrome (muted, the page
// public as the published one is, its certificate checks off for the
// throwaway localhost certificates), two localhost HTTPS servers: one that
// allows CORS, one that doesn't. Threadsnake dials both with ATDT https://.
// The allowing one gets the guest's request (headers it may set, the body),
// never the cookie planted for it; the guest gets HTTP/1.1. The refusing one
// is NO CARRIER with the honest reason. No relay, no external network.
//
//   scripts/build-web.sh && cargo build --release --bin honeycrisp-disk
//   node scripts/web-fetch-e2e.mjs        (BIN=dir, CHROME=path)
//   node scripts/web-fetch-e2e.mjs --live # the shipped demo, examples/modem_demo/bsky.py:
//                                         # Bluesky's public API (the network; by eye)
import { createServer } from "node:http";
import { createServer as httpsServer } from "node:https";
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
const check = (name, ok, detail = "") => { console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`); if (!ok) failed++; };
for (const f of [join(site, "index.html"), join(BIN, "honeycrisp-disk")]) {
  if (!existsSync(f)) { console.error(`missing ${f}: build first (see the header)`); process.exit(1); }
}
const work = mkdtempSync(join(tmpdir(), "honeycrisp-fetch-e2e-"));
execFileSync("openssl", ["ecparam", "-genkey", "-name", "prime256v1", "-out", join(work, "k.pem")]);
execFileSync("openssl", ["req", "-new", "-x509", "-key", join(work, "k.pem"), "-out", join(work, "c.pem"), "-days", "1", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost"]);
const tlsOpts = { key: readFileSync(join(work, "k.pem")), cert: readFileSync(join(work, "c.pem")) };

// ---- the servers -------------------------------------------------------------
const seen = { allow: [], refuse: [] };
function server(name, cors) {
  const s = httpsServer(tlsOpts, (req, res) => {
    let body = "";
    req.on("data", (d) => { body += d; });
    req.on("end", () => {
      seen[name].push({ method: req.method, url: req.url, headers: req.headers, body });
      if (cors) {
        res.setHeader("Access-Control-Allow-Origin", "*");
        res.setHeader("Access-Control-Allow-Headers", "content-type, x-test, authorization");
        res.setHeader("Access-Control-Allow-Methods", "GET, POST");
      }
      if (req.method === "OPTIONS") { res.writeHead(204).end(); return; }
      res.writeHead(200, { "Content-Type": "application/json" }).end(JSON.stringify({ hello: "iigs", got: body }));
    });
  });
  return new Promise((r) => s.listen(0, "127.0.0.1", () => r(s)));
}
const allow = await server("allow", true);
const refuse = await server("refuse", false);
const PA = allow.address().port, PB = refuse.address().port;

// ---- the guest's program, raw AT -------------------------------------------
const prog = join(work, "prog");
mkdirSync(prog);
writeFileSync(join(prog, "f.py"), `import iigs
def call(port, req):
    iigs.serial('ATE0\\r', 100, 60)
    iigs.serial('ATDT https://localhost:' + str(port) + '\\r', 100, 600)
    iigs.serial(req, 0, 0)
    out = ''
    while 'NO CARRIER' not in out:
        x = iigs.serial('', 256, 900)
        if not x:
            break
        out = out + x
    return out
a = call(${PA}, 'POST /hello?q=1 HTTP/1.1\\r\\nContent-Type: application/json\\r\\nX-Test: yes\\r\\nCookie: guest=1\\r\\nContent-Length: 2\\r\\n\\r\\n{}')
print(a.split('\\r\\n')[0])
b = call(${PB}, 'GET /nope HTTP/1.1\\r\\n\\r\\n')
print('B', 'NO CARRIER' in b)
print(iigs.serial('ATI\\r', 200, 60).split('LAST: ')[-1].split('\\r')[0])
import http
try:
    http.get('https://localhost:${PB}/via-http')
except http.HTTPError as e:
    http.post('https://localhost:${PA}/report', data=str(e), headers={'Content-Type': 'text/plain'})
print('DONE')
`);
if (LIVE) writeFileSync(join(prog, "bsky.py"), readFileSync(join(root, "examples/modem_demo/bsky.py")));
execFileSync(join(BIN, "honeycrisp-disk"), [prog, join(work, "prog.po")]);
execFileSync(join(BIN, "honeycrisp-disk"), ["--deck", join(work, "deck.po")]);

// ---- the page, Chrome ----------------------------------------------------------
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  const p = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!p.startsWith(site) || !existsSync(p)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(p)] ?? "application/octet-stream" }).end(readFileSync(p));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;
const profile = mkdtempSync(join(tmpdir(), "honeycrisp-fetch-chrome-"));
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--window-size=1280,1000", ...(LIVE ? [] : ["--ignore-certificate-errors"]),
  `--ip-address-space-overrides=127.0.0.1:${page.address().port}=public`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const cleanup = () => chrome.kill("SIGKILL");
process.on("exit", cleanup);
setTimeout(() => { console.log("FAIL the whole run took over 4 minutes"); process.exit(1); }, 4 * 60_000).unref();
const wsUrl = await new Promise((resolve, reject) => { let e = ""; chrome.stderr.on("data", (d) => { e += d; const m = e.match(/ws:\/\/\S+/); if (m) resolve(m[0]); }); chrome.on("exit", () => reject(new Error(e.slice(0, 400)))); });
const ws = new WebSocket(wsUrl);
await new Promise((r) => ws.addEventListener("open", r));
let nextId = 0;
const pending = new Map(), listeners = [];
ws.addEventListener("message", (m) => { const x = JSON.parse(m.data); if (x.id && pending.has(x.id)) { const { resolve, reject } = pending.get(x.id); pending.delete(x.id); x.error ? reject(new Error(x.error.message)) : resolve(x.result); } else for (const l of listeners) l(x); });
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { const id = ++nextId; pending.set(id, { resolve, reject }); ws.send(JSON.stringify({ id, method, params, sessionId })); });
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const cdp = (m, p) => send(m, p, sessionId);
await cdp("Page.enable"); await cdp("Runtime.enable"); await cdp("Network.enable");
async function page$(fn, ...args) { const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value; }
async function until(what, fn, ms = 60_000) { const t = Date.now(); for (;;) { const v = await page$(fn).catch(() => null); if (v) return v; if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(100); } }
const act = (a) => page$(`async (a) => document.querySelector('li[data-act="' + a + '"]').click()`, a);
async function insert(drive, file) { await cdp("Page.setInterceptFileChooserDialog", { enabled: true }); const chosen = new Promise((r) => listeners.push((m) => { if (m.method === "Page.fileChooserOpened") r(m.params.backendNodeId); })); await act(`open-disk-${drive}`); const node = await Promise.race([chosen, sleep(10_000).then(() => { throw new Error("no file chooser"); })]); await cdp("DOM.setFileInputFiles", { files: [file], backendNodeId: node }); }
async function type(text) { for (const ch of text) { const enter = ch === "\n"; const p = enter ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" } : { key: ch, text: ch }; await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...p }); await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p }); await sleep(60); } }

try {
  // A cookie the visitor's browser holds for the allowing server: it must never go.
  await cdp("Network.setCookie", { name: "visitor", value: "SECRET-SESSION", url: `https://localhost:${PA}/`, sameSite: "None", secure: true });
  await send("Browser.setPermission", { permission: { name: "loopback-network" }, setting: "granted", origin });
  await cdp("Page.navigate", { url: origin + "/" });
  await until("the page", `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`);
  await insert(0, join(work, "prog.po"));
  await sleep(500);
  await insert(1, join(work, "deck.po"));
  await sleep(500);
  await act("modem");
  await until("the Modem dialog", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  await page$(`async () => { const d = document.getElementById("dialog"); const c = [...d.querySelectorAll("label.check")].find((l) => l.querySelector(".t")?.dataset.text.startsWith("Modem on")); if (!c.querySelector("input").checked) c.querySelector("input").click(); [...d.querySelectorAll(".btn .t")].find((t) => t.dataset.text === "Save").closest("button").click(); }`);
  await act("power");
  await until("the machine on", `() => window.honeycrisp.running`);
  await sleep(4000);
  if (LIVE) { await live(); finish(); }
  await type("import f\n");
  const t0 = Date.now();
  while (!(seen.allow.some((r) => r.url === "/report") && seen.refuse.length) && Date.now() - t0 < 90_000) await sleep(200);
  await sleep(6000);
  const post = seen.allow.find((r) => r.method === "POST" && r.url === "/hello?q=1");
  check("the allowing server got the guest's request", !!post && post.url === "/hello?q=1" && post.body === "{}" && post.headers["x-test"] === "yes", JSON.stringify(post));
  check("credentials omitted: the visitor's cookie for that site never went", !!post && !post.headers.cookie, JSON.stringify(post?.headers));
  check("the guest's own Cookie header was dropped too", !!post && !JSON.stringify(post.headers).includes("guest=1"));
  check("no referrer", !!post && !post.headers.referer);
  check("the browser asked first (a CORS preflight)", seen.allow.some((r) => r.method === "OPTIONS"));
  check("the refusing server never got a cookie", !seen.refuse.some((r) => r.headers.cookie));
  // Verifier #22: CORS withholds the answer, not the request. A simple
  // request (GET, no custom headers) reaches the server all the same.
  check("a CORS refusal doesn't stop the request: the refusing server saw the GET", seen.refuse.some((r) => r.method === "GET" && r.url === "/nope"));
  const report = seen.allow.find((r) => r.url === "/report");
  check("http's HTTPError carries the modem's honest reason (ATI's LAST)", !!report && report.body.includes("CORS, network or certificate"), JSON.stringify(report?.body));
  await act("modem");
  await until("the Modem dialog again", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  const calls = await page$(`async () => [...document.querySelectorAll("#dialog fieldset .note .t")].map((t) => t.dataset.text)`);
  console.log(`     calls: ${JSON.stringify(calls)}`);
  check("the call to the allowing server: logged with its request and status", calls.some((c) => c.startsWith(`https://localhost:${PA}: CONNECT`) && c.includes("[POST /hello -> 200]")), JSON.stringify(calls));
  check("the refused one: NO CARRIER with the honest reason", calls.some((c) => c.startsWith(`https://localhost:${PB}: NO CARRIER`) || (c.startsWith(`https://localhost:${PB}`) && c.includes("CORS, network or certificate"))), JSON.stringify(calls));
  await page$(`async () => [...document.querySelectorAll("#dialog .btn .t")].find((t) => t.dataset.text === "Cancel").closest("button").click()`);
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(work, "web-fetch-e2e.png"), Buffer.from(data, "base64"));
  console.log(`     ${join(work, "web-fetch-e2e.png")}`);
} catch (e) {
  console.log(`FAIL ${e.message}`);
  failed++;
}
finish();

// The shipped demo against the real API: by eye (the screenshot), and the
// page's call list must show both requests answered.
async function live() {
  await type("import bsky\n");
  await sleep(90_000);
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(work, "web-bsky-demo.png"), Buffer.from(data, "base64"));
  console.log(`     ${join(work, "web-bsky-demo.png")}`);
  await act("modem");
  await until("the Modem dialog again", `() => document.querySelector("#dialog h2 .t")?.dataset.text === "Modem"`);
  const calls = await page$(`async () => [...document.querySelectorAll("#dialog fieldset .note .t")].map((t) => t.dataset.text)`);
  console.log(`     calls: ${JSON.stringify(calls)}`);
  check("the profile, fetched by the page", calls.some((c) => c.startsWith("https://public.api.bsky.app: CONNECT") && c.includes("getProfile -> 200")), JSON.stringify(calls));
  check("the feed, fetched by the page", calls.some((c) => c.startsWith("https://public.api.bsky.app: CONNECT") && c.includes("getAuthorFeed -> 200")), JSON.stringify(calls));
}

function finish() {
  cleanup(); allow.close(); refuse.close(); page.close();
  console.log(failed ? `${failed} FAILED` : "all passed");
  process.exit(failed ? 1 : 0);
}

// Pythia in the browser, end to end (docs/design/pythia-web.md, Verification):
// the built page (dist/web, from scripts/build-web.sh) in headless Chrome over
// CDP, its model calls answered by the mock server (scripts/mock-openai.mjs)
// with a fake key. Nothing reaches a real model or costs anything.
//
// Run: scripts/build-web.sh && node scripts/web-pythia-e2e.mjs
// CHROME=path overrides the browser. Steps print PASS/FAIL; exit 1 on any FAIL.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { mockOpenAI } from "./mock-openai.mjs";

const root = new URL("..", import.meta.url).pathname;
const site = join(root, "dist/web");
const KEY = "sk-test-NOT-A-KEY";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${ok || !detail ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};

if (!existsSync(join(site, "index.html"))) { console.error("no dist/web: run scripts/build-web.sh first"); process.exit(1); }

// ---- The page, served statically ----------------------------------------
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const page = createServer((req, res) => {
  const path = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
  if (!path.startsWith(site) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => page.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${page.address().port}`;

const reply = (d, input) => JSON.stringify({ thought: "t", do: d, input });
const mock = await mockOpenAI({ origin, script: [
  // Run 1, a conversation: look, print 42, hand back; the user says
  // "double it": print 84, hand back; Resume alone: hand back; End.
  { content: reply("look", []), reasoning: "first, the screen" },
  reply("exec", ["print(6*7)"]),
  reply("done", ["It printed 42."]),
  reply("exec", ["print(6*7*2)"]),
  reply("done", ["It printed 84."]),
  reply("done", ["Still 84."]),
  // Run 2: held until KILLed.
  { hold: true },
] });
const other = await mockOpenAI({ origin, script: [reply("done", ["Answered by the other server."])] });

// ---- Chrome over CDP -------------------------------------------------------
const profile = mkdtempSync(join(tmpdir(), "honeycrisp-e2e-"));
const downloads = join(profile, "downloads");
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--mute-audio", "--autoplay-policy=no-user-gesture-required", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
// Never hang, never leave a browser behind.
process.on("exit", () => chrome.kill("SIGKILL"));
setTimeout(() => { console.log("FAIL the whole run took over 8 minutes"); process.exit(1); }, 8 * 60_000).unref();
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
const urls = [];
listeners.push((m) => { if (m.method === "Network.requestWillBeSent") urls.push(m.params.request.url); });
// Leave-page prompts: recorded, and answered by `stay` (true: stay on the page).
const dialogs = [];
let stay = false;
listeners.push((m) => {
  if (m.method !== "Page.javascriptDialogOpening") return;
  dialogs.push(m.params.type);
  cdp("Page.handleJavaScriptDialog", { accept: !stay }).catch(() => {});
});
await cdp("Network.enable");
await cdp("Page.enable");
await cdp("Runtime.enable");
await send("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: downloads, eventsEnabled: true });

/** Run `fn` (source of an async function) in the page; its value back. */
async function page$(fn, ...args) {
  const r = await cdp("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 60_000, ...args) {
  const t = Date.now();
  for (;;) {
    const v = await page$(fn, ...args).catch(() => null);
    if (v) return v;
    if (Date.now() - t > ms) {
      const state = await page$(`async () => ({ dialog: window.e2e?.title(), mobile: document.body.classList.contains("mobile"), modal: document.getElementById("dialog").innerText.slice(0, 200) })`).catch((e) => String(e));
      throw new Error(`timed out waiting for ${what}: ${JSON.stringify(state)}`);
    }
    await sleep(100);
  }
}
const waitFor = (what, cond, ms = 60_000) => (async () => { const t = Date.now(); while (!cond()) { if (Date.now() - t > ms) throw new Error(`timed out waiting for ${what}`); await sleep(50); } })();

// The page is ready once main.js has run to its end: window.honeycrisp is
// set near its top (before the wasm loads), the menus are wired near its
// end, and its last step brings the machine's window to the front. A click
// before that lands on a menu with no handler (the phone-step flake).
const READY = `() => !!window.honeycrisp && document.getElementById("win-machine").classList.contains("front")`;

// Page helpers: click a menu item, a button by its label, set a field.
const HELPERS = `
  window.e2e = {
    /** The open form: the modal dialog, or a form window (Pythia Settings on desktops). */
    root() { return !document.getElementById("modal").classList.contains("hidden") ? document.getElementById("dialog") : document.querySelector(".wform:not(.hidden)") ?? document.getElementById("dialog"); },
    act(a) { document.querySelector('li[data-act="' + a + '"]').click(); },
    button(label) {
      const t = [...this.root().querySelectorAll('.btn .t'), ...document.querySelectorAll('.window:not(.hidden) .btn .t')].find((s) => s.dataset.text === label);
      if (!t) throw new Error("no button " + label);
      t.closest("button").click();
    },
    field(label, value) {
      const i = this.root().querySelector('input[aria-label="' + label + '"]');
      if (!i) throw new Error("no field " + label);
      i.value = value; i.dispatchEvent(new Event("input", { bubbles: true }));
    },
    check(label, on) {
      const c = [...this.root().querySelectorAll('label.check')].find((l) => l.querySelector(".t")?.dataset.text === label);
      if (!c) throw new Error("no check " + label);
      const i = c.querySelector("input"); if (i.checked !== on) i.click();
    },
    popup(label, item) {
      this.root().querySelector('.popup[aria-label="' + label + '"]').click();
      [...document.querySelectorAll('.popup-list li')].find((li) => li.querySelector(".t")?.dataset.text === item).click();
    },
    radio(label) {
      const r = [...this.root().querySelectorAll('label.radio')].find((l) => l.querySelector(".t")?.dataset.text === label);
      if (!r) throw new Error("no radio " + label);
      r.querySelector("input").click();
    },
    status() { return document.getElementById("pythia-status").dataset.text; },
    dialogOpen() { return !document.getElementById("modal").classList.contains("hidden") || !!document.querySelector(".wform:not(.hidden)"); },
    /** The open dialog's title, or "" (a dialog is known by its title, not just by being open). */
    title() {
      if (!document.getElementById("modal").classList.contains("hidden")) return document.querySelector("#dialog h2 .t")?.dataset.text ?? "";
      return document.querySelector(".wform:not(.hidden) .titlebar .name")?.dataset.text ?? "";
    },
  };
  true`;

async function settings({ url, key, remember = false, params = {} }) {
  await page$(`async () => { e2e.act("pythia-settings"); }`);
  await until("the settings dialog", `() => e2e.title() === "Pythia Settings"`);
  await page$(`async (url, key, remember, params) => {
    e2e.popup("Endpoint", "Custom URL...");
    e2e.field("URL", url);
    e2e.field("Model", "mock/model");
    if (key !== null) e2e.field("API key", key);
    e2e.check("Remember on this device", remember);
    for (const [label, v] of Object.entries(params)) { e2e.check(label, v !== null); if (v !== null) e2e.field(label, v); }
    e2e.button("Save");
  }`, url, key, remember, params);
  await until("the dialog to close", `() => !e2e.dialogOpen()`);
}

/** The status line on a conversation's user turn (main.js YOUR_TURN). */
const YOUR_TURN = "Your turn: try it, then reply below (or Resume)";
/** In the page: the agent has stopped working (status `s`). */
const STOPPED = `(s) => s && s !== "The agent is running" && !s.startsWith("You have") && !s.startsWith("Taking")`;

/** Wait for the agent to stop working; on a hand-back, End the session.
 *  The session's last status ("done: ...", "KILLED...") back. */
async function finish(what, ms = 60_000) {
  const s = await until(what, `() => (${STOPPED})(e2e.status()) && e2e.status()`, ms);
  if (s !== YOUR_TURN) return s;
  await page$(`async () => e2e.button("End")`);
  return await until(`${what}: End`, `() => (${STOPPED})(e2e.status()) && e2e.status() !== ${JSON.stringify(YOUR_TURN)} && e2e.status()`, 10_000);
}

async function run(goal, target = null) {
  await page$(`async () => e2e.act("pythia-run")`);
  await until("the run dialog", `() => e2e.title() === "Run Agent"`);
  await page$(`async (goal, target) => { if (target) e2e.radio(target); e2e.field("Goal", goal); e2e.button("Run"); }`, goal, target);
  await until("the run to start", `() => !e2e.dialogOpen() && e2e.status() === "The agent is running"`, 60_000);
}

try {
  await cdp("Page.navigate", { url: origin + "/" });
  await until("the page", READY);
  await page$(`async () => { ${HELPERS} }`);

  // 1-2. Configure the mock, with parameters, and run on Palimpsest.
  await settings({ url: mock.url, key: KEY, params: { "Temperature (0-2)": "0.3", "Seed": "7", "Top P (0-1)": null } });
  check("no key in localStorage unless remembered", await page$(`async (k) => !Object.values(localStorage).some((v) => v.includes(k))`, KEY));
  await run("print 6 times 7");
  // A conversation (Maddy, 2026-10-18): done hands the machine back.
  const t1 = await until("run 1's hand-back", `() => e2e.status() !== "The agent is running" && e2e.status()`);
  check("done hands back: the status says it's the user's turn", t1 === YOUR_TURN, t1);
  check("the session is still running, with End offered", await page$(`async () => !document.getElementById("btn-end").disabled && !document.getElementById("pythia-say").disabled`));
  const calls1 = mock.requests.length;
  await sleep(1500);
  check("no model call on the user's turn", mock.requests.length === calls1, `${mock.requests.length} vs ${calls1}`);
  // Say resumes, with the reply as the user's words and the whole history.
  await page$(`async () => { const i = document.getElementById("pythia-say"); i.value = "double it"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); }`);
  const t2 = await until("the second hand-back", `() => e2e.status() === ${JSON.stringify(YOUR_TURN)} && document.getElementById("pythia-say").value === "" && e2e.status()`);
  await waitFor("the reply's calls", () => mock.requests.length >= calls1 + 2, 30_000);
  const p2 = JSON.stringify(mock.requests[calls1].body.messages[1].content);
  check("Say resumes: the agent hears the reply, with the first turn's history", t2 === YOUR_TURN && p2.includes("User says: double it") && p2.includes("print(6*7)"), p2.slice(0, 400));
  // Resume alone goes on.
  await until("Resume offered", `() => document.querySelector("#btn-take .t").dataset.text === "Resume"`);
  await page$(`async () => e2e.button("Resume")`);
  await waitFor("the go-on call", () => mock.requests.length >= calls1 + 3, 30_000);
  check("Resume without a word: go on", JSON.stringify(mock.requests[calls1 + 2].body.messages[1].content).includes("resumed without a word: go on"));
  await until("the third hand-back", `() => e2e.status() === ${JSON.stringify(YOUR_TURN)}`);
  // End, from the Pythia menu: the last hand-back's message is the answer.
  await page$(`async () => e2e.act("pythia-end")`);
  const s1 = await until("run 1 to end", `() => e2e.status() !== "The agent is running" && e2e.status() !== ${JSON.stringify(YOUR_TURN)} && e2e.status()`);
  check("End ends the session with the last hand-back's message", s1 === "done: Still 84.", s1);
  const log = await page$(`async () => [...document.querySelectorAll("#pythia-log .line")].map((l) => l.textContent || [...l.querySelectorAll(".t")].map((t) => t.dataset.text).join(" "))`);
  check("the log shows the agent acting", log.some((l) => l.includes("exec")), JSON.stringify(log.slice(-8)));

  // A key typed for one endpoint is cleared when the endpoint's origin
  // changes in the same dialog, so it can't be saved with the new one.
  await page$(`async () => e2e.act("pythia-settings")`);
  await until("the settings dialog", `() => e2e.title() === "Pythia Settings"`);
  const cleared = await page$(`async (url) => {
    e2e.field("API key", "sk-typed-for-the-mock");
    e2e.field("URL", url);
    const v = e2e.root().querySelector('input[aria-label="API key"]').value;
    e2e.button("Cancel");
    return v;
  }`, other.url);
  await until("the dialog to close", `() => !e2e.dialogOpen()`);
  check("a change of endpoint origin clears the key field", cleared === "", JSON.stringify(cleared));

  // Unsaved runs: leaving the page asks first, and staying keeps the machine.
  stay = true;
  await cdp("Page.reload").catch(() => {});
  await waitFor("the leave-page prompt", () => dialogs.includes("beforeunload"), 5_000).catch(() => {});
  stay = false;
  check("with unsaved runs, a reload asks before leaving", dialogs.includes("beforeunload"), JSON.stringify(dialogs));
  check("and staying keeps the machine running", await page$(`async () => window.honeycrisp.running`));

  // 3. Run again; KILL during the (held) model call.
  const before = mock.requests.length;
  await run("print it again");
  await waitFor("run 2's model call", () => mock.requests.length > before);
  await page$(`async () => e2e.button("KILL")`);
  const s2 = await until("the KILL", `() => e2e.status() !== "The agent is running" && e2e.status()`, 5_000);
  check("KILL ends the run at once", s2.startsWith("KILLED"), s2);
  await waitFor("the fetch abort", () => mock.requests.at(-1).aborted, 5_000).catch(() => {});
  check("KILL aborts the model call's fetch", mock.requests.at(-1).aborted);

  // 5. What the page sent.
  const bodies = mock.requests.map((r) => r.body);
  check("every call carried the key", mock.requests.every((r) => r.headers.authorization === `Bearer ${KEY}`));
  check("temperature 0.3, seed 7, max_tokens 16000 (the default) sent", bodies.every((b) => b.temperature === 0.3 && b.seed === 7 && b.max_tokens === 16000), JSON.stringify(bodies.map((b) => [b.temperature, b.top_p, b.max_tokens, b.seed])));
  check("top_p, left off, not sent", bodies.every((b) => !("top_p" in b)));
  check("the screen went with the call after a look", bodies[1].messages[1].content[1]?.type === "image_url");

  // 4. Save Run Logs: two runs, the frame inside, no key anywhere.
  await page$(`async () => e2e.button("Save Run Logs")`);
  await waitFor("the download", () => existsSync(downloads) && readdirSync(downloads).some((f) => f.endsWith(".jsonl")), 10_000);
  const file = readdirSync(downloads).find((f) => f.endsWith(".jsonl"));
  const text = readFileSync(join(downloads, file), "utf8");
  const lines = text.trim().split("\n").map((l) => JSON.parse(l));
  const starts = lines.filter((l) => l.type === "start"), ends = lines.filter((l) => l.type === "end");
  check("the JSONL holds both runs", starts.length === 2 && ends.length === 2, `${starts.length} starts, ${ends.length} ends`);
  check("every run is dated now, not 1970 (a run that powers the machine on)", starts.every((l) => !l.run.startsWith("1970") && !l.time.startsWith("1970")), JSON.stringify(starts.map((l) => [l.run, l.time])));
  check("run 1 ended Done, run 2 Interrupted", ends[0]?.state === "Done" && ends[1]?.state === "Interrupted", JSON.stringify(ends.map((e) => e.state)));
  const turns = lines.filter((l) => l.type === "handback" || l.type === "resume").map((l) => l.type);
  check("run 1's turns are in its log: handback, resume, handback, resume, handback", JSON.stringify(turns) === '["handback","resume","handback","resume","handback"]', JSON.stringify(turns));
  check("the resume after Say carries the words", lines.find((l) => l.type === "resume")?.said?.[0] === "double it");
  check("a call record carries the frame it was shown", lines.some((l) => l.type === "call" && l.messages[1].content[1]?.type === "image_url"));
  check("no key in the JSONL", !text.includes(KEY));
  check("the file is named for its time", /^honeycrisp-runs-\d{8}-\d{6}\.jsonl$/.test(file), file);

  // 6. Remember: the key is stored, apart from the settings.
  await settings({ url: mock.url, key: "", remember: true });
  const stored = await page$(`async (k) => Object.entries(localStorage).filter(([, v]) => v.includes(k)).map(([n]) => n)`, KEY);
  check("a remembered key is in honeycrisp.pythia.key only", JSON.stringify(stored) === '["honeycrisp.pythia.key"]', JSON.stringify(stored));

  // 7. Another origin: no key goes there.
  await settings({ url: other.url, key: null });
  await run("ask the other server");
  await finish("run 3 to end");
  check("the other origin got no key", other.requests.length === 1 && !other.requests[0].headers.authorization, `${other.requests.length} requests; ${JSON.stringify(other.requests[0]?.headers.authorization)}; status ${await page$(`async () => e2e.status()`)}`);
  check("and the stored key was forgotten with the origin change", await page$(`async (k) => !Object.values(localStorage).some((v) => v.includes(k))`, KEY));

  // Review #4.1: Power Off mid-call ends the run, logged; later runs append.
  other.push({ hold: true });
  const n = other.requests.length;
  await run("hold on");
  await waitFor("run 4's call", () => other.requests.length > n);
  await page$(`async () => document.querySelector('#win-machine .strip [data-act="power"]').click()`);
  await until("power off", `() => !window.honeycrisp.running`, 10_000);
  await waitFor("the abort", () => other.requests.at(-1).aborted, 5_000).catch(() => {});
  check("Power Off aborts the call in flight", other.requests.at(-1).aborted);
  rmSync(downloads, { recursive: true, force: true });
  await page$(`async () => e2e.act("pythia-save")`);
  await waitFor("the second download", () => existsSync(downloads) && readdirSync(downloads).some((f) => f.endsWith(".jsonl")), 10_000);
  const after = readFileSync(join(downloads, readdirSync(downloads).find((f) => f.endsWith(".jsonl"))), "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const ends2 = after.filter((l) => l.type === "end").map((l) => l.state);
  check("the run Power Off cut short is logged Interrupted, after the others", JSON.stringify(ends2) === '["Done","Interrupted","Done","Interrupted"]', JSON.stringify(ends2));

  // 7b. Talking to a running agent, and taking over (design P7).
  other.push({ content: reply("exec", ["print(1)"]), delayMs: 1500 }, reply("exec", ["print(2)"]), reply("done", ["Heard you."]));
  const t0 = other.requests.length;
  await run("count");
  await page$(`async () => { const i = document.getElementById("pythia-say"); i.value = "use hex please"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); }`);
  const said = await finish("the talk run to end");
  const heard = other.requests.slice(t0).map((r) => JSON.stringify(r.body.messages[1].content));
  check("what the user types reaches the agent as their words", said === "done: Heard you." && heard.some((t) => t.includes("User says: use hex please")), `${said}; ${heard.at(-1)?.slice(0, 300)}`);
  // Taken over while the model thinks: that reply is dropped, and after
  // Resume the agent looks again and asks anew (design P7 (3)).
  other.push({ content: reply("exec", ["print(1)"]), delayMs: 3000 }, reply("done", ["It resumed and printed 1."]));
  await run("count again");
  await page$(`async () => e2e.button("Take Over")`);
  await until("the take-over", `() => e2e.status() === "You have the machine: Resume hands it back"`, 30_000);
  const frozen = other.requests.length;
  await sleep(1500);
  check("taken over: no model call while the user has the machine", other.requests.length === frozen, `${other.requests.length} vs ${frozen}`);
  await page$(`async () => e2e.button("Resume")`);
  const resumed = await finish("the resumed run to end");
  check("Resume hands it back and the run finishes", resumed === "done: It resumed and printed 1.", `${resumed}; calls ${JSON.stringify(other.requests.slice(t0).map((r) => [r.aborted, JSON.stringify(r.body.messages[1].content).slice(-260)]))}`);

  await page$(`async () => document.querySelector('#win-machine .strip [data-act="power"]').click()`);
  await until("power off after the talk runs", `() => !window.honeycrisp.running`, 10_000);

  // 8. Applesoft, on the visitor's own ROM 01 (from a local file).
  const rom01 = join(root, "roms/rom01.bin");
  if (!existsSync(rom01)) {
    console.log("SKIP Applesoft: no roms/rom01.bin");
  } else {
    await cdp("Page.setInterceptFileChooserDialog", { enabled: true });
    const chosen = new Promise((resolve) => listeners.push((m) => { if (m.method === "Page.fileChooserOpened") resolve(m.params.backendNodeId); }));
    await page$(`async () => e2e.act("open-rom")`);
    const node = await Promise.race([chosen, sleep(10_000).then(() => { throw new Error("no file chooser opened"); })]);
    await cdp("DOM.setFileInputFiles", { files: [rom01], backendNodeId: node });
    await until("the ROM", `() => document.getElementById("label-rom").dataset.text !== "Palimpsest"`, 10_000);
    other.push(reply("type", ["PRINT 6*7"]), reply("done", ["It printed 42."]));
    const k = other.requests.length;
    await run("print 6 times 7", "Applesoft BASIC (your ROM)");
    const s4 = await finish("the Applesoft run to end", 120_000);
    check("Applesoft: the run is done", s4 === "done: It printed 42.", s4);
    const seen = other.requests.slice(k).map((r) => JSON.stringify(r.body.messages[1].content));
    check("Applesoft: the model saw 42 on the text page", seen.some((t) => /\|42/.test(t)), seen.at(-1)?.slice(0, 300));
  }

  // Network: nothing but the page and the two mocks.
  const foreign = urls.filter((u) => !u.startsWith(origin) && !u.startsWith(mock.url) && !u.startsWith(other.url) && !u.startsWith("data:") && !u.startsWith("blob:"));
  check("no request left for anywhere else", foreign.length === 0, JSON.stringify(foreign));

  // 9. Phone: the sheets fit the screen.
  await cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
  await cdp("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  // A phone's first visit opens the tutorial (a dialog of its own) a moment
  // after load; mark it seen so only the sheets under test open.
  await page$(`async () => { const s = JSON.parse(localStorage.getItem("honeycrisp.settings") ?? "{}"); s.tutorialSeen = true; localStorage.setItem("honeycrisp.settings", JSON.stringify(s)); }`);
  await cdp("Page.reload");
  await until("the page again", `() => (${READY})() && document.body.classList.contains("mobile")`);
  await page$(`async () => { ${HELPERS} }`);
  for (const act of ["pythia-settings", "pythia-run"]) {
    await until("no dialog open", `() => !e2e.dialogOpen()`);
    await page$(`async (a) => e2e.act(a)`, act);
    await until(`the ${act} sheet`, `() => e2e.title() === ${JSON.stringify(act === "pythia-run" ? "Run Agent" : "Pythia Settings")}`);
    const fit = await page$(`async () => { const d = document.getElementById("dialog").getBoundingClientRect(); const b = [...document.querySelectorAll("#dialog .buttons .btn")].map((x) => x.getBoundingClientRect()); return { w: d.width, right: d.right, buttons: b.every((r) => r.right <= innerWidth + 1 && r.width > 0) }; }`);
    check(`phone: the ${act} sheet fits and its buttons are on screen`, fit.right <= 391 && fit.buttons, JSON.stringify(fit));
    await page$(`async () => e2e.button("Cancel")`);
    await until("the sheet to close", `() => !e2e.dialogOpen()`);
  }
  await page$(`async () => e2e.act("pythia-log")`);
  const logFit = await page$(`async () => { const r = document.getElementById("win-pythia").getBoundingClientRect(); return r.right <= innerWidth + 1 && r.width > 300; }`);
  check("phone: the log sheet fits", logFit);
} catch (e) {
  check("the run finished", false, e.stack);
} finally {
  ws.close();
  const gone = new Promise((r) => chrome.once("exit", r));
  chrome.kill();
  await Promise.race([gone, sleep(5000)]);
  await mock.close();
  await other.close();
  page.close();
  rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
console.log(failed ? `${failed} FAILED` : "e2e ok");
process.exit(failed ? 1 : 0);

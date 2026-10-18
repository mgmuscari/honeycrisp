# Pythia on the web

**Status:** DRAFT · **Weight:** design + security · **Test command:**
`cargo test --release --workspace && node --test web/tests/ && scripts/build-web.sh && node scripts/web-parity.mjs && node scripts/web-pythia-e2e.mjs`

Binding brief: the feature mailbox, #1 (Maddy's four decisions), #2 (the
reviewer's constraints) and #3 (the verifier's measurements).

## Situation

The web build (docs/design/wasm-web.md) runs the emulator on the page's main
thread: `requestAnimationFrame` → `Emulator::pace` → `Emulator::run(n)`
(web/www/main.js `tick`). It has no Pythia: `Machine::new` inserts no card,
web/src/lib.rs has no agent API, and the agent's modules are compiled out of
wasm (`src/slot/pythia.rs:40-53`: `http`, `machine`, `trajectory`, `profile`,
`palimpsest`). The CSP is `connect-src 'self'` (web/www/index.html:8).

On the desktop, Pythia is split across three threads of control:

- **The card** (`Pythia`, src/slot/pythia.rs) runs inside the emulation. It
  talks to its brain only through `Backend` (src/slot/pythia/backend.rs):
  `submit` a request, `poll` an event, both non-blocking; plus `wants_frame`
  / `frame`, `video_mode`, `drive_busy`, `pause`, `reset`.
- **The agent** (`Machine::run`, src/slot/pythia/machine.rs) is a
  synchronous loop over two seams: `Env` (the model, the card, the screen,
  the clock) and `Profile` (Keyboard, Applesoft, Palimpsest: prompts,
  schema, observation, execution).
- **`Http`** (src/slot/pythia/http.rs) implements `Backend` and runs the
  agent on one long-lived worker thread with `HttpEnv`. Every `Env` wait is
  a thread block: `complete`/`summarize` read a TcpStream/rustls socket
  (`stream`, http.rs:1237); `propose` blocks on a channel for the verdict
  (`await_verdict`, http.rs:1102); `look` spins until the emulation thread
  delivers a frame (`want_fresh`, http.rs:428); `settle` and `sleep` call
  `thread::sleep`.

The host side is the reference driver in `src/pythia_host.rs` (in the
library, wasm-clean): `boot_rom01_to_applesoft`, `grant_input`,
`declare_driver_memory`, `request`, `pump`, `feed_keyboard`, `feed_mouse`,
`start_palimpsest` + `AttachWatch`, `kill`. The desktop's per-frame session
logic that calls them lives in `src/main.rs ~495-988`.

Blocking points, counted outside tests: `Env` has six blocking methods
(`propose`, `complete`, `summarize`, `settle`, `look`, `sleep`), called from
`machine.rs` (run/step/act/hold) and from 15 functions in `profile.rs` and
`palimpsest.rs` (observe, execute, settled, `read_mem`, `read_text_page`,
`applesoft_program`, `applesoft_state`, `guest_pointer`, `steer`): about
30 call sites. `applesoft.rs`, `history.rs` and `context.rs` have none, but
`History::compact` takes the summarizer as a synchronous closure.

The four sampling parameters don't exist yet. `request_body`
(http.rs:440) always sends `max_tokens` (from `PYTHIA_MAX_TOKENS`, default
4000 on the CLI; the launcher's `AgentSettings.max_tokens: u32`, default
4000) and never sends temperature, top_p or seed.

The training log (`trajectory.rs`) writes a file, takes its time from
`SystemTime::now()` and names runs with `process::id()`. Neither works on
wasm32-unknown-unknown.

## Proposal

### 1. How the agent runs in a browser: an async `Env`, polled by the frame loop

**Decision: option (a), an async `Env`.** `Env`'s six blocking methods,
`Profile::observe/execute/settled`, and `Machine::run/step/act/hold` become
`async fn`. The compiler turns the loop into the resumable state machine
that option (b) would have us write by hand, from the same source the
desktop runs.

How each target drives that one future:

- **Native:** nothing changes in behaviour. `HttpEnv`'s async bodies are
  the blocking bodies they are today (the socket read, the channel wait,
  `thread::sleep`), so each future is ready at its first poll. The worker
  runs `block_once(fut)`: one poll with a no-op waker, and `Pending` is a
  bug (it panics, naming the call). No executor crate, no new dependency.
- **Web:** the agent future lives in the `Emulator` and is polled once
  after each emulated frame, inside `Emulator::run`. Every wait is a
  condition re-checked at each poll: a verdict in the link's queue, a frame
  delivered, the emulated clock past a deadline, a model reply finished.
  Nothing blocks and no waker is needed, because the frame loop polls
  anyway. The emulator keeps running between polls, as it does beside the
  native worker thread.

Why not the others, from the code and from #3's measurements:

- **(b) a hand-written resumable state machine.** The six blocking calls
  sit inside nested control flow: a `wait` step's slice loop
  (machine.rs:521-545), Applesoft's six `read_mem` calls per look,
  Palimpsest's EXEC → pause → steer chain. Writing each suspension point
  out by hand means rewriting all three profiles and the machine, and
  keeping a second copy in step with the desktop's. With async, the
  compiler writes it and the desktop and the web run the same source.
- **(c) a Web Worker with sync XHR.** `complete` is the easy one.
  `propose`, `look`, `settle` and `sleep` wait on the emulator, which runs
  on the main thread. A worker can't receive a `postMessage` while blocked,
  so it would need `Atomics.wait` on a SharedArrayBuffer, which needs
  COOP/COEP headers. wasm-web.md rules those out for a static host. Moving
  the emulator into the same worker instead would freeze the machine for
  every model call. A KILLed sync XHR can only be stopped with
  `terminate()`, which skips `interrupted()`, so no `CANCELLED` reaches the
  card and no `end` record reaches the JSONL. Two measurements count
  against it as well (#3): a same-origin worker isn't bound by the page's
  meta CSP, so the CSP can't control where the key goes; and sync XHR
  delivers no partial stream.
- **JSPI** (suspending wasm on a promise) would keep the code synchronous,
  but Safari doesn't ship it, and phone mode has to work on iOS.

The shape of the change:

- `Env` keeps `&self`/`&mut self` and gains `async fn` for the six. Since
  `async fn` in a trait isn't dyn-compatible, `&mut dyn Env` becomes a
  generic `E: Env` in the machine, the profiles and their helpers. `Profile`
  is already used generically (`run<P: Profile>`).
- `History::compact` takes an async closure (`AsyncFnOnce`), so
  summarization awaits like any other call. Rustc is 1.98.
- `settle` becomes one shared async function built on `sleep` and `look`
  (the native algorithm: a 250 ms poll, stable 4 times, at most 32 polls;
  without vision, one 250 ms wait). `HttpEnv` drops its own copy, so both
  targets settle by one rule. The only native difference: each 250 ms wait
  is now `env.sleep`, which already sees a cancel at its 50 ms slices.
- Cancel stays a flag, never a dropped future (#2.2). Every web wait checks
  `cancelled()` at each poll and returns `Err("cancelled")`, so a KILLed
  run still reaches `interrupted()`: CANCELLED goes to the card, and
  `Trace::End` goes to the log.

### 2. The web backend: `Link`, `WebEnv` and the model call through JS

These live in a new library module, `src/slot/pythia/link.rs`. It is
host-neutral (no web-sys), so native tests can drive it end to end.

- **`Link`** (`Arc<Mutex<…>>`, because `Backend: Send`) is what the card's
  backend and the agent share: requests from the card (the job's prompt and
  context, cancel, verdicts), events to the card (tagged with the job's
  generation, as `Out` does: #2.3), the latest frame with its want flag and
  mode, drive busy, the guest's pause, the panel's lines, and the emulated
  clock.
- **`LinkBackend`** implements `Backend` over the link, with `Http`'s exact
  semantics: AGENT starts a new generation, and a stale generation's events
  are dropped; `reset` cancels and bumps the generation; leftover verdicts
  are drained when a job starts.
- **`Driver`** owns the one agent future and starts it when the link has a
  new job (one at a time, #2.3). The `Emulator` polls it after each frame.
- **`WebEnv`** implements the async `Env` over the link. `sleep` and the
  frame timeout count emulated time: 60 frames are one second. Background
  tabs stop the machine and the agent's clock together, and tests are
  deterministic.

**The model call.** `complete` and `summarize` build the request body with
the shared `request_body` (so it's byte-identical to the desktop's), then
post it as the one outstanding call: `{id, body}`. JS takes it with
`emu.agent_request()`, `fetch`es it, and streams the response bytes back
with `emu.agent_chunk(id, bytes)`. It ends with `emu.agent_end(id, status,
error)`. Rust parses the server-sent events with the same delta parser
`stream` uses (moved out of http.rs), so content and `reasoning_content`
split the same way on both targets. A cancel marks the call dead.
`emu.agent_call_live(id)` turns false, and JS aborts the fetch
(`AbortController`). Chunks for a dead id are ignored.

**The key never enters wasm.** Rust builds the body and never sees the
endpoint's key. JS adds `Authorization` and owns the URL. So no Rust error
text, panel line, trace or JSONL record can contain the key, by
construction.

**Moving shared code out of http.rs.** The prompt, schema, parsing, text
page, PNG, base64, request body and SSE-delta code moves to
`src/slot/pythia/wire.rs`, unchanged and compiled everywhere. `http.rs`
keeps only the transport (TcpStream, rustls, the worker thread, `Http`,
`HttpEnv`) and stays native-only. `SessionEnd`, `TakeOver` and
`Interjections` move with it to `wire.rs`, since the web needs
`SessionEnd`. The `cfg` gates in pythia.rs then cover `http` alone.

### 3. The session on the web: `pythia_host::Session`

The desktop's per-frame session logic (main.rs ~495-988) becomes a
library type for the web: `Session::start(m, target, goal)` and
`Session::tick(m) -> Option<Ended>`.

- **Palimpsest:** `start_palimpsest` + `AttachWatch`, with the end read
  from the link.
- **Applesoft:** the visitor's own ROM 01, `boot_rom01_to_applesoft`,
  `grant_input`, `declare_driver_memory`, PROMPT + AGENT, then each frame
  `feed_keyboard`, `feed_mouse` and `pump`.
- **KILL** is `pythia_host::kill`.

`main.rs` keeps its own loop in this feature. Moving it onto `Session` (the
same move `frontend.rs` made for pacing) is noted as a follow-up for the
lead, not done here. Take-over (F4), interjections (F6) and the Palimpsest
debugger are out of scope on the web for now; their UI is absent, not
disabled.

### 4. The Emulator's agent API (web/src/lib.rs)

- `agent_start(target, goal, config_json) -> Result<(), String>`. `target`
  is `"palimpsest"` or `"applesoft"`. `config_json` holds `model`,
  `max_steps`, the four parameters, `reasoning` and `user`. This inserts the
  card in slot 4 on first use. Applesoft needs a ROM 01, and says so
  otherwise.
- `agent_kill()`, `agent_running() -> bool`, `agent_log() -> String`
  (a JSON array of `[kind, text]` lines drained since the last call).
- `agent_request() -> Option<String>`, `agent_chunk(id, bytes)`,
  `agent_end(id, status, error)`, `agent_call_live(id) -> bool`.
- `agent_jsonl() -> String`: every run this tab, as one JSONL text. Each
  line carries its `run`, so concatenated runs are still valid JSONL.
- `set_wall_clock(unix_ms)`: JS calls it each tick. The JSONL's `time`
  fields are wall time; the agent's waits use emulated time.

### 5. The UI (GS/OS homage, phone included)

- **A Pythia card icon** on the desktop, and a **Pythia menu** in the menu
  bar: Pythia Settings…, Run Agent…, Show Log, Save Run Logs, KILL (F5). On
  a phone the menu bar is already one sheet, so the menu comes along.
- **Pythia Settings** is a dialog; on a phone, dialogs are full-width
  sheets (style.css:228).
  - Endpoint: a pop-up with *OpenRouter* (`https://openrouter.ai/api/v1`)
    and *Custom URL…* (a text field). Help text says a local llama.cpp,
    Ollama or LM Studio works if it allows this page's origin, with a link
    to the docs.
  - Model: a text field. The OpenRouter preset fills in the desktop
    launcher's model.
  - API key: a password field; empty means no key, as a local server
    needs. Beside it, a check box, *Remember on this device*, and *Forget
    Key*.
  - Parameters: four rows (Temperature, Top P, Max tokens, Seed). Each is
    a check box and a field. Off reads "provider default" and isn't sent.
    New settings start with Max tokens on at 4000, as the launcher does;
    the others start off.
  - Step limit (default 40) and Reasoning effort (model default, low,
    medium, high), as the launcher has them.
- **Run Agent…** is a dialog. It sets the target (*Palimpsest*, built in,
  full control; or *Applesoft*, which needs your ROM 01) and the goal, and
  says plainly that Palimpsest is full control and that KILL and the audit
  log stay. Run powers the machine on if needed.
- **The Pythia window** holds the agent's log. Its lines are coloured by
  `Kind`, as the desktop panel does, set in the pixel font, and scroll.
  It has a red **KILL** button, **Save Run Logs**, and a status line
  (thinking / acting / done / failed / killed). On a phone it opens as a
  sheet under the machine. F5 is KILL while the canvas has focus.
- **Save Run Logs** downloads `honeycrisp-runs-<time>.jsonl` from
  `agent_jsonl()` through a blob URL, as Save Disk does. Nothing is
  uploaded.

### 6. The four parameters, desktop and web

`wire::Params { temperature: Option<f64>, top_p: Option<f64>, max_tokens:
Option<u32>, seed: Option<u64> }`. `request_body` adds each key only when
it's `Some`, so unset means the provider's default and isn't sent.
`Params::parse` checks the strings both frontends hand it: temperature
0–2, top_p 0–1, max_tokens ≥ 1, seed 0–2^53−1 (JS numbers are exact up to
there). `Config.max_tokens` becomes `Option<u32>`; the panel's "no answer
within max_tokens N" reads "within the provider's limit" when it's unset.

- **CLI:** `--agent-temperature X`, `--agent-top-p X`, `--agent-max-tokens
  N`, `--agent-seed N`. `PYTHIA_MAX_TOKENS` is still read when the flag is
  absent. max_tokens stays 4000 by default, and `--agent-max-tokens
  default` unsets it (review #4.2), so a bare CLI run is unchanged.
- **Launcher:** `AgentSettings` gains `temperature`, `top_p` and `seed`
  (`Option`, `#[serde(default)]`), and `max_tokens` becomes `Option<u32>`
  (an old saved `4000` still loads). The grid shows a check box and a
  DragValue per parameter, and `agent_launch` passes the flags. New
  settings keep max_tokens at 4000.
- **Web:** the settings dialog above, parsed by the same `Params::parse`
  inside `agent_start`.

## Security

**Keys at rest.**
- By default the key is held only in a module-scoped variable in
  `pythia.js`. It isn't on `window`, the DOM, `S` (the settings object) or
  the setups. Closing the tab forgets it.
- *Remember on this device* stores `{origin, key}` under its own
  localStorage entry, `honeycrisp.pythia.key`. It is never part of
  `honeycrisp.settings` or saved setups, so Save As can't copy a key into a
  setup. *Forget Key* and unchecking the box delete it.
- localStorage is readable by any script on the origin. The CSP keeps
  script to `'self'`, so only this site's own files run. The UI says, next
  to the box, that a remembered key is stored unencrypted in this browser.

**Where the key goes.**
- The key is bound to the origin it was entered for (#2.4). `pythia.js`
  sends `Authorization: Bearer` only when the request's origin equals the
  key's origin. Changing the endpoint to another origin clears the key
  from memory and asks for one again. So editing the URL can't send an
  OpenRouter key to some other server.
- The fetch uses `credentials: "omit"`, `referrerPolicy: "no-referrer"`,
  `cache: "no-store"` and `mode: "cors"`. The key never goes into a URL:
  it's a header, and the page has no GET forms (`form-action 'none'`).
- **The key never enters wasm** (see Proposal §2), so the panel, the JSONL
  and Rust's error text can't hold it.
- JS error text (a failed fetch, a non-200 status with the server's
  explanation) passes through `redact(text, key)` before it reaches
  `agent_end` or the screen. `redact` replaces any occurrence of the key
  (and of its `Bearer ` form) with `[key]`. Servers have been known to echo
  headers.
- Nothing is written to `console` with a request, a body or a header.

**CSP.**
- `connect-src` widens from `'self'` to `'self' https:
  http://localhost:* http://127.0.0.1:*` (not `[::1]`, which Chrome rejects: mailbox #5). Nothing else
  changes: `script-src` stays `'self' 'wasm-unsafe-eval'` (#2.4).
- A meta CSP can't be widened at runtime to the one endpoint, so it allows
  any HTTPS origin and local plain HTTP. The control on *where* the key
  goes is the origin binding above. The control on *what code* can send
  anything is `script-src 'self'`.
- Plain HTTP to a LAN address is left out on purpose. An HTTPS page can't
  reach it anyway (mixed content), and it would carry the key in the clear.
- No worker is used, so #3's finding (a worker isn't bound by the page's
  CSP) doesn't open a hole.

**CORS** is the endpoint's to allow. Requests carry `Authorization` and
`Content-Type: application/json`, so every one is preflighted.
- OpenRouter allows browser origins.
- A local server must allow the page's origin. llama.cpp's `llama-server`
  answers CORS by default. Ollama needs `OLLAMA_ORIGINS=<page origin>`.
  LM Studio has *Enable CORS* in its server settings. Chrome also asks the
  visitor's permission before a public page reaches localhost (Local
  Network Access).
- `docs/pythia/web.md` says all this, with the error each case shows.
  A CORS failure reaches JS as a bare `TypeError: Failed to fetch`, so the
  panel line says "the endpoint refused this page (CORS?) or isn't
  running; see Help".

**What's logged.**
- Panel and JSONL: the same as on the desktop (trajectory.rs's records).
- Never logged: the key, the endpoint URL's query string (the URL is
  stripped to origin + path wherever shown), and request headers. The
  model name is logged, as on the desktop.
- `eprintln!` on wasm32-unknown-unknown goes nowhere. The `[pythia] raw:`
  line (machine.rs:430) stays a desktop-terminal line.

## Consequences

- **The desktop agent runs the same source the web does.** The async
  conversion changes the agent's signatures, not its behaviour. Every
  existing test in machine.rs, profile.rs, palimpsest.rs, http.rs,
  pythia_host.rs and tests/ai_card.rs passes unchanged except for wrapping
  `m.run(…)` in `block_once`, and the golden prompts
  (testdata/keyboard_prompts.json) still match. The one intended native
  change is `settle`'s waits seeing a cancel within 50 ms.
- **Merge risk with T5.** Moving code from http.rs to wire.rs and making
  profile.rs/palimpsest.rs async touch files the T5 team may also edit.
  The move is its own commit (U1), with no edits in it, so a conflict
  there is mechanical.
- **The web gets Palimpsest and Applesoft, not Keyboard.** Take-over,
  interjections and the debugger stay desktop-only for now.
- **Main-thread cost.** A step's PNG encode and request build run on the
  main thread, between frames. If that costs more than a frame (16 ms) in
  Chrome, the machine stutters once per step. That would be a measured
  problem, not a design failure (see Verification 6).
- **CSP widening is a one-way-ish door for the page's promise.** "Nothing
  leaves the browser" becomes "nothing leaves except the model calls you
  configure". The About window and the links window change their wording
  to say so.
- **One-way doors:** none in code. The `Emulator` JS API is internal. The
  `AgentSettings` serde change is backward-compatible (old configs load).

## Verification

RED first, for each unit (see Units).

**The mock server** (`scripts/mock-openai.mjs`, node, no dependencies):
- It serves `POST /v1/chat/completions` with CORS for one allowed origin,
  streaming SSE from a script of replies. The script can include a
  `reasoning_content` delta, a 401 whose body echoes the Authorization
  header (to test redaction), and a slow stream (to test KILL mid-call).
- It records every request (headers and body) to a JSON file the e2e test
  reads.
- It listens on 127.0.0.1 only and uses a fake key, `sk-test-NOT-A-KEY`.

**The browser test** (`scripts/web-pythia-e2e.mjs`): headless Chrome over
CDP, the built `dist/web` served statically, the mock on another port.
1. Configure a custom endpoint (the mock), model, fake key and parameters
   (temperature 0.3, seed 7; top_p unset).
2. Run on Palimpsest with the goal "print 42". The mock's script EXECs
   `print(42)` then says done. Check that the screen shows `42`, the log
   shows the action, and the status reads done.
3. Run again with a slow reply, and KILL during the call. Check that the
   status reads killed, the fetch was aborted, and the JSONL's last run
   ends `Interrupted`.
4. Save Run Logs. Check that the downloaded JSONL parses line by line and
   has two runs, `call` records with an `image_url` frame, and no fake key
   anywhere.
5. The mock's request log: every request carried the key and
   `"temperature":0.3,"seed":7`, and none carried `top_p`. No request went
   to any other origin (CDP network events).
6. localStorage holds no key unless *Remember* was checked. With it
   checked, the key is in `honeycrisp.pythia.key` only.
7. Change the endpoint origin, then Run. Check that no Authorization
   header reaches the new origin.
8. Applesoft, with `roms/rom01.bin` loaded from the local file: the mock
   types `PRINT 6*7` and RETURN, then says done. Check that `42` is on the
   screen. Skipped, and said so, when the ROM isn't present.
9. Phone viewport (390×844, touch). Check that the settings sheet, the
   Run sheet and the log sheet open, fit the width, and have buttons in
   reach.

**Measurement 6:** the per-step main-thread cost in Chrome (the
`agent_start` → `agent_request` gap on a step with a frame), reported in ms.

**Parity:** `web-parity.mjs` still passes (the core is untouched). The
request body for a fixed observation is byte-identical between native
`request_body` and the wasm `agent_request` (a parity line added to
`parity::report`).

**Real OpenRouter smoke test:** only when the lead says so. The key comes
from `OPENROUTER_TOKEN` in the environment of the e2e script, which puts it
into the page through CDP `Runtime.evaluate` with no logging. Never in
argv.

What would show this design wrong:
- An `Env` wait that can't be expressed as a condition re-checked per
  frame. That would mean a hidden dependency on threads.
- A `Pending` reaching `block_once` on native. That would mean a native
  future that isn't really blocking-bodied.
- Main-thread cost per step large enough that the machine visibly stalls.

## Units

Each unit is one commit, test first. Every suite stays green.

- **U1. wire.rs: the shared code out of http.rs.** A pure move, with no
  edits. `machine`, `profile`, `palimpsest`, `trajectory` and `wire` then
  compile for wasm32; `http` stays native. RED: `cargo check -p
  honeycrisp --lib --target wasm32-unknown-unknown` with a web-crate
  function that names `machine::Machine` and `wire::request_body` fails
  to build today. The existing tests pass unchanged.
- **U2. The four parameters.** `wire::Params`, `request_body`,
  `Config.max_tokens: Option`, the CLI flags, `AgentSettings` and its UI,
  and `agent_launch`. RED: body tests (each set, each unset, none sent);
  `Params::parse` bounds; CLI flag parsing; `agent_launch` emits the
  flags; an old saved config still loads.
- **U3. Async `Env`.** Env, Profile, Machine and the compact closure
  become async; `block_once`; the shared settle. RED: a test `Env` whose
  `complete` and `propose` return `Pending` for N polls. The machine,
  polled per "frame", finishes the same session (same transitions, same
  prompts) as with the ready Env. That can't compile today. Also: KILL
  while a call is pending ends `Interrupted`, with CANCELLED emitted and
  `Trace::End` traced.
- **U4. The recorder without a filesystem or a clock.** `Recorder` writes
  to a sink (a file, or lines kept in memory) and takes the time from its
  caller. Run ids are `YYYYMMDD-HHMMSS-<pid or "web">-<n>`. RED: the memory
  sink's lines equal the file sink's for one trace sequence; the lib
  compiles for wasm with no `SystemTime`/`process::id` reached
  (`a_platform_call_stays_out` in the style of fmath's test).
- **U5. `link.rs`: `Link`, `LinkBackend`, `Driver`, `WebEnv`, the call
  protocol, the SSE delta parser shared with `stream`.** RED: a native test
  boots Palimpsest with a `LinkBackend` card. A scripted "JS" answers
  `agent_request` with SSE chunks split at awkward byte boundaries; the
  agent EXECs `print(42)`, and the session ends Done with `42` on the
  screen. KILL during a call ends Interrupted, with the call dead and late
  chunks ignored. A second AGENT drops the first job's stale events.
- **U6. `pythia_host::Session` and the Emulator's agent API.** RED: web
  crate native tests. `agent_start("palimpsest", …)`, with the test playing
  JS, reaches done. `agent_kill` mid-run gives killed. `agent_jsonl` parses
  and has start/call/end. Applesoft without ROM 01 is refused with a clear
  error.
- **U7. The page: pythia.js, settings, run, log window, menu, icon, CSP.**
  RED: node tests for pythia.js's pure parts. They cover origin binding;
  `redact`; request init (headers, credentials, referrer); settings ↔
  config (unset parameters absent); the key never in `S`, setups or
  `honeycrisp.settings`; and the stamp lines in build-web.sh for the new
  file.
- **U8. The mock server and the browser e2e** (Verification 1-9), plus
  the request-body parity line.
- **U9. Docs.** `docs/pythia/web.md` (setup, CORS per server, key
  handling, what's logged), `docs/pythia/training-log.md` (the web's
  download), README's "In the browser", and wasm-web.md's
  "Pythia comes in increment 2" pointing here.

Guessed, and needing human review:
- The default model in the OpenRouter preset (the launcher's
  `deepseek/deepseek-v4.1-flash`; since 2026-10-18 `deepseek/deepseek-v4.1-flash-1017`).
- That max_tokens 4000 should be on by default in the web form, given
  that the visitor pays.
- The exact wording of the About change.

## As decided (review #4, 2026-10-14)

- **KILL before free.** Power Off and Reset kill a running agent first.
  `agent_kill()` sets the flag, marks the model call dead and polls the
  Driver to its end in the same call, so the run reaches `interrupted()`
  and its `end` record. JS aborts the fetch in the same handler. The JSONL
  lines drain to JS as they are made: the run store is the page's, and it
  survives Power Off, so later runs append.
- **max_tokens:** 4000 by default on the CLI, the launcher and the web
  form; `--agent-max-tokens default` (or the form's switch off) leaves it to
  the provider.
- **fetch uses `redirect: "error"`**, so a redirect can't carry the
  request (and its key) to another origin.
- **The card is inserted at power on** (slot 4, an idle link backend), not
  at `agent_start`, so Palimpsest's probe at boot sees it.

## As built (2026-10-14)

- **Units:** U1 1407174, U2 d65706e, U3 3816728, U4 6d46009, U5 87e1660,
  U6 ae92101, U7 ca592f5, U8 d68390a, U9 78559d5 (docs), U10 2f88e87,
  main merged at 00cc84d, U10b 82399d1.
- **The page drives the call by id:** `agent_request()` returns the id
  (-1 for none), and `agent_body()` returns the body exactly as built.
- **Driver::poll:** a job started while one runs waits. The old job is
  cancelled by the start and ends at the next poll.
- **A Run after a KILL resets first.** The card latches KILLED until /RST,
  so `agent_start` resets the machine and says so in the panel.
- **The card goes in at power on** once Pythia has been set up
  (`insert_pythia`). Before that, a Run offers to restart the machine.
- **Applesoft boots without freezing the page** (U10). `ToApplesoft`
  steps the ~1930 frames of `boot_rom01_to_applesoft` (the desktop loops
  over the same stepper). While it boots, the Emulator runs 32 extra frames
  a tick and drops their sound, so the prompt is up in about 60 ticks.
- **The key field clears when the endpoint's origin changes** in the
  settings dialog, and **leaving the page asks first** while runs are
  unsaved or an agent runs (U10b).
- **Measurement 6** (the verifier, mailbox #7): the worst frame with a look
  (PNG and body) took 7.7 ms in Chrome.
- **Not done here:**
  - the desktop's own loop (main.rs) still has its session logic and
    could move onto `pythia_host::Session`;
  - take-over, interjections and the debugger aren't on the web;
  - a deployed page reaching a localhost model needs a check by hand;
  - Ollama and LM Studio CORS are documented but untested;
  - no real OpenRouter call has been made.

# Pythia on the web: review

**Reviewer**, 2026-10-14. Branch `feature/pythia-web`, design
`docs/design/pythia-web.md` (e8762f3), units U1–U10b (1407174 … 82399d1),
As built corrected in 0a589f0. Mailbox entries: #2, #4, #9, #10.

## Verdict

**It holds.** The design took the right shape, an async `Env` with one
control flow on both targets, and the build kept it. The one root issue the
review found (the agent's lifetime was tied to the wasm `Emulator`) was fixed
before any UI depended on it. Nothing open blocks merge. What's left is a
check only Maddy can make by hand: a deployed page reaching a local model.

## Before the design (#2)

Read from the code before the doc existed, and adopted by it:

- **The browser's blocking problem wasn't only `Env::complete`.** `propose`
  (`await_verdict`), `look`/`settle` (`want_fresh`) and `sleep` all wait on
  the *emulator*, which on the web runs in rAF on the main thread. That ruled
  out option (c): a Worker would need `Atomics.wait` (COOP/COEP, excluded by
  wasm-web.md), and a KILLed sync XHR can only be stopped by `terminate()`,
  which skips `interrupted()`. The verifier added that a same-origin worker
  isn't bound by the page's meta CSP, and that sync XHR gives no partial
  stream (#3).
- **KILL is a flag, never a dropped future**, so a KILLed run always reaches
  `interrupted()`: CANCELLED to the card, `end` in the JSONL.
- **One job at a time**, with native's generation tags and stale-verdict
  drain carried over.
- **The CSP widens `connect-src` only.** `script-src 'self'` is what protects
  a localStorage key, and the key is bound to the origin it was entered for.

## Findings on the design (#4) and what changed

1. **Root issue: the agent died with the Emulator.** The design put the
   agent future, the link and the run store inside `Emulator`, and the page
   calls `emu.free()` on Power Off. That broke three of the design's own
   commitments: the future was dropped mid-call (no `interrupted()`, no
   `end` record), the tab's runs were lost (against decision 4), and a KILL's
   fetch abort waited for the next frame.
   *Changed:* `agent_kill()` polls the run to its end in the same call, and
   Power Off and Reset kill first (`Emulator::reset`, `pythiaStop`). The run
   store lives in the page (`Runs`, pythia.js) and survives Power Off.
   *Verified* (Chrome): a KILL mid-call ends the run in ≤300 ms, aborts the
   fetch, and the last JSONL record is `end`/`Interrupted`/`cancelled`.
2. **The bare CLI's max_tokens default contradicted "native unchanged".**
   Every frontend but the CLI kept 4000. Decision 3 makes each parameter
   *optional*; it doesn't make unset the default.
   *Changed:* the CLI keeps 4000, and `--agent-max-tokens default` unsets it.
3. **A redirect could step around the origin binding.**
   *Changed:* `redirect: "error"`, pinned in the request-init test.
4. **Card insertion.** The design hot-inserted the card at the first Run.
   The verifier showed that Palimpsest probes for it as each prompt starts,
   so a card inserted at `>>>` isn't served (#6).
   *Changed:* the card goes in at power on, and only once Pythia is set up,
   so a visitor who never uses it gets the same machine as before.

Held under pressure: the shared `settle` (a cancel only shortens a wait
whose result is thrown away; the verifier confirmed no test pins its timing),
and the CSP's `https:` with origin binding.

## Findings on the units (#9, #10) and what changed

1. **The run store was rescanned every frame.** `Runs.count()` joined and
   regex-scanned the whole tab's JSONL twice a frame. Measured: ~1 ms a
   frame at 5 runs (1.15 MB), linear at ~0.85 ms per MB, ~140 MB/s of
   garbage, and no fps loss at that size. The first report overstated it;
   the measurement set it at non-blocking.
   *Changed* (U10): runs are counted in `add()`, and the log is joined only
   on Save.
2. **KILL didn't abort the fetch in its own handler.**
   *Changed:* `pythiaKill` calls `caller.abortAll()`.
3. **Call ids restart with each Emulator,** so an old call's late end could
   end a new call with the same id.
   *Changed:* a call acts only while `calls.get(id) === ctl`.
4. **The docs claimed only what was tested.** Headless Chrome denied a
   public page reaching loopback (Local Network Access), even with the
   permission granted, and Safari and Firefox were untested.
   *Changed* (U10): docs/pythia/web.md marks a deployed page reaching a
   local model UNVERIFIED, and Ollama, LM Studio, Firefox and Safari
   untested.
5. **Two guards from the verifier (#10).** A key pasted under one endpoint
   could be saved with another in the same dialog, and a reload (F5 off the
   canvas) silently lost unsaved runs.
   *Changed* (U10b): changing the endpoint's origin in the dialog clears
   the key field, and a beforeunload guard asks while runs are unsaved or
   an agent runs. Both are pinned in the e2e.

U10's Applesoft boot stepper (`ToApplesoft`) runs the same frame sequence
as the old boot (1500, then 400, then 30), so the desktop boot is unchanged
by construction. Dropping the boot frames' sound is right: queueing it would
play ~30 s of boot audio late, and nothing downstream reads that buffer's
length.

## Against the design's Consequences

- **"The desktop agent runs the same source; behaviour unchanged except
  settle."** Holds. `block_once` panics on a Pending, and none has reached
  it. The verifier's native A/B through U3 showed identical request bodies,
  including a look and a wait. With finding 2 fixed, the CLI is unchanged
  too.
- **"Merge risk with T5."** Holds. U1 was a pure move (checked: only
  visibility and import paths), and main merged cleanly at 00cc84d.
- **"The web gets Palimpsest and Applesoft, not Keyboard."** As stated.
  Take-over, interjections and the debugger are absent, not disabled.
- **"Main-thread cost."** Measured: the worst frame with a look took
  7.7 ms in Chrome, under the 16.7 ms budget. Not yet measured on a phone.
- **"CSP widening is a one-way-ish door for the page's promise."** Holds
  as written. The control on what code can send is `script-src 'self'`
  (unchanged), and the control on where the key goes is the origin binding,
  `redirect: "error"`, and the key never entering wasm.
- **"One-way doors: none in code."** Holds. The `AgentSettings` serde
  change loads old configs.

## Open

- **A deployed (public HTTPS) page reaching a model on localhost**: one
  headed Chrome check by Maddy. Safari and Firefox are untested. This
  doesn't block merge; the docs say so.
- **Follow-up, not a defect:** the desktop's own session loop (main.rs)
  could move onto `pythia_host::Session`, so both hosts run one.
- **Pre-existing, not this feature's:** `tests/ai_card.rs` c8 (a 1 ms
  card-call bound) fails about 2 runs in 10 under load, on main too.

## Verification (verifier)

**Verifier**, 2026-10-14. Every unit, and the tip 95b9a1d, was checked in a clean export (`git archive | tar -x -m`, its own CARGO_TARGET_DIR): the cargo workspace, `node --test web/tests/`, `scripts/build-web.sh`, `scripts/web-parity.mjs`, and from U8 on `web-pythia-e2e.mjs` (with `roms/` linked for Applesoft). Mailbox #3, #5–#8, #10–#13.

**Tip 95b9a1d:** cargo 742/0, node 40/40, wasm, parity (fmath 92dc63a8). The e2e passed 28/28 in two of three runs. The third failed at the phone step's Cancel after measuring the Run sheet (web-pythia-e2e.mjs:294), a test timing issue; the e2e's dialog waits were fixed after this pass. c8 (`tests/ai_card.rs:678`) flakes 2/10 on main too, so it predates this feature.

**Measured, not argued:**
- *Before the design:* the shipped CSP blocked the endpoint. A same-origin Worker isn't bound by the page's meta CSP. Sync XHR delivers no partial stream. Those facts went into rejecting option (c). `http://[::1]:*` was an invalid CSP source and was dropped.
- *Hot insert:* a card inserted at `>>>` is never served (Palimpsest checks for it as each prompt starts, bridge.s:111-114), so the card goes in at power on.
- *Native unchanged by the async Env:* a native Palimpsest session at d65706e (pre-U3) and 3816728 gave byte-identical request bodies (exec, eval, look, wait, done), apart from the boot clock and the PNG bytes. The goldens are unchanged.
- *What is sent:* parameters only when set (temperature 0.3 and seed 7 present, top_p and max_tokens absent), on the wire, in Chrome. Authorization goes only to the configured endpoint's origin; 0 requests to any other origin in any probe.
- *What is stored:* without Remember, no key in localStorage, sessionStorage or IndexedDB, and gone after a reload. With Remember, `honeycrisp.pythia.key` only, as {origin, key}. A key saved for OpenRouter is forgotten when the endpoint moves to another origin. U10b: a key typed under one endpoint and saved with another in the same dialog isn't sent there; beforeunload fires only with unsaved runs.
- *KILL and Power Off:* each aborts the streaming fetch within 2–4 ms (ERR_ABORTED). The run ends Interrupted in the JSONL, and runs append across Power Off.
- *JSONL:* valid, no key, no "Bearer"; frames (image_url) appear when the agent used `look`.
- *Main thread:* the worst agent frame (look + PNG + body) took 7.7 ms. Runs.count on a 1.15 MB log went from 0.49 ms per call to under timer resolution (U10); 60.2 fps either way. Applesoft's stepped boot: Run to first call 1.8 s, frames at worst 33.4 ms (1–2 dropped), none over 50 ms, plus one ~73–111 ms long task at the Run click.
- *Endpoints:* OpenRouter's preflight allows any origin with Authorization. llama-server 0.4.1 works from the page with and without a key.
- *One real OpenRouter run* (google/gemma-3-12b-it, max_tokens 300, 6 steps): it ran through the page and the agent acted (`exec print(6 * 7)` printed 42). The model then failed to use `done` and hit the step limit; the page behaved correctly. 6 calls, about $0.001. The key reached only openrouter.ai, and the JSONL holds no key.

**Untested:** a deployed public page reaching a localhost model (Chrome's Local Network Access; headless denied it even with grants, so it needs a headed check); Firefox; Safari (including https-to-http-localhost); Ollama; LM Studio.

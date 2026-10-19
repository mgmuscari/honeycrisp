# Pythia in the browser

The web build (`scripts/build-web.sh`) has the Pythia card too. You bring
the model: any OpenAI-compatible endpoint, your key, and your choice of
model. The page makes the model calls itself. There is no server of ours in
between. Design: `docs/design/pythia-web.md`.

## Using it

1. **Pythia → Pythia Settings…** (or double-click the Pythia icon). Set:
   - the endpoint: the *OpenRouter* preset, or *Custom URL…*;
   - the model;
   - the key;
   - the parameters. Each of temperature, top_p, max_tokens and seed has
     a switch. Off means the provider's default, and the value isn't sent.
     max_tokens starts on, at 16000.
2. **Pythia → Run Agent…**: choose a target and type a goal.
   - **Palimpsest's Threadsnake** is built in. The agent runs code there
     with full control. KILL and the audit log are its limits.
   - **Applesoft BASIC** needs Apple's ROM 01, from your own file (File →
     Choose ROM…).

   The card goes in at power on. If the machine is running without it, Run
   offers to restart it.
3. The **Pythia window** shows what the agent thinks and does. **KILL**
   (or F5 while the machine's screen has focus; elsewhere F5 is the
   browser's reload, which asks first if runs are unsaved) stops it at
   once. After a KILL, the next Run resets the machine
   to revive the card, as F12 does on the desktop.

   A session is a conversation. When the agent is done it hands the
   machine back, its message on the screen, and the status line says
   *Your turn*: try what it made, then type a reply in the Say field
   (Return resumes it, with your words and its whole history) or press
   **Resume** to let it go on. **End** (or Pythia → End Session, or F3 on
   the screen) ends the session; its answer is the last hand-back's. One
   session is one run in the log, its turns marked by `handback` and
   `resume` records. The step limit counts per turn, with a cap of ten
   turns' worth for the session.
4. **Save Run Logs** downloads every run this tab has made, as one JSONL
   file in the training-log format (`docs/pythia/training-log.md`), frames
   included. The runs stay in the tab until you close it, even through
   Power Off. Nothing is uploaded.

## Endpoints and CORS

The browser asks the endpoint whether this page's origin may call it, with
a CORS preflight, because the requests carry `Authorization` and JSON.

What has been tested, and what hasn't:

- **OpenRouter: works.** Its preflight answers any origin, allowing
  `Authorization` and `Content-Type` (checked 2026-10-14). Make a key at
  openrouter.ai.
- **A local server from a page served on this computer** (for example
  `python3 -m http.server -d dist/web`, then http://localhost:8000): works.
  - **llama.cpp** (`llama-server`) allows any origin by default. Verified
    with 0.4.1, with and without a key.
  - **Ollama**: start it with the page's origin allowed, for example
    `OLLAMA_ORIGINS=http://localhost:8000 ollama serve`, and use
    `http://localhost:11434/v1`. Not yet tested here.
  - **LM Studio**: turn on *Enable CORS* in its server settings, and use
    `http://localhost:1234/v1`. Not yet tested here.
- **A deployed page (public HTTPS) reaching a model on your computer:
  UNVERIFIED.** Chrome's Local Network Access may ask your permission, or
  deny the request outright. Headless Chrome denied it even with the
  permission granted, so whether a normal Chrome window prompts needs a
  check by hand. Until then, use OpenRouter, or serve the page locally.
- **Firefox and Safari: untested.** That includes Safari's handling of an
  HTTPS page calling plain-HTTP localhost.

The endpoint must be HTTPS, or plain HTTP to `localhost` or `127.0.0.1`.
An HTTPS page can't reach other plain-HTTP addresses, and the key would
travel in the clear. IPv6 `[::1]` isn't accepted: use `localhost`.

When a call fails with no response at all, the panel says so. The browser
gives no detail, so the cause is either CORS or nothing listening at that
address.

## Your key

- It is held in the page's memory for this tab. Closing the tab forgets it.
- **Remember on this device** stores it in this browser's localStorage,
  unencrypted, under its own entry (`honeycrisp.pythia.key`), apart from
  the settings. **Forget Key**, or unchecking the box, deletes it.
- It is sent only to the origin it was entered for, as an `Authorization`
  header. Change the endpoint to another origin and the key is forgotten,
  so you enter one again. Requests send no cookies and no referrer, and
  refuse redirects.
- It never enters the emulator core (wasm). So it can't appear in the
  agent's log, the run logs, or a URL. Error text from the server has the
  key taken out before it is shown.
- The page's Content-Security-Policy runs scripts from this site only, and
  connects only to this site, HTTPS origins and localhost.

## Testing without spending anything

`scripts/mock-openai.mjs` is an OpenAI-compatible server that answers from
a script, with CORS. `node scripts/web-pythia-e2e.mjs`, after
`scripts/build-web.sh`, drives the built page in headless Chrome against it,
with a fake key.

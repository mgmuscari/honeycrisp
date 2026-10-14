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
     max_tokens starts on, at 4000.
2. **Pythia → Run Agent…**: choose a target and type a goal.
   - **Palimpsest's Threadsnake** is built in. The agent runs code there
     with full control. KILL and the audit log are its limits.
   - **Applesoft BASIC** needs Apple's ROM 01, from your own file (File →
     Choose ROM…).

   The card goes in at power on. If the machine is running without it, Run
   offers to restart it.
3. The **Pythia window** shows what the agent thinks and does. **KILL**
   (or F5) stops it at once. After a KILL, the next Run resets the machine
   to revive the card, as F12 does on the desktop.
4. **Save Run Logs** downloads every run this tab has made, as one JSONL
   file in the training-log format (`docs/pythia/training-log.md`), frames
   included. The runs stay in the tab until you close it, even through
   Power Off. Nothing is uploaded.

## Endpoints and CORS

The browser asks the endpoint whether this page's origin may call it, with
a CORS preflight, because the requests carry `Authorization` and JSON.

- **OpenRouter** allows browser calls. Make a key at openrouter.ai.
- **llama.cpp** (`llama-server`) allows any origin. Verified with 0.4.1, with
  and without a key.
- **Ollama**: start it with `OLLAMA_ORIGINS=<the page's origin>`, for
  example `OLLAMA_ORIGINS=https://example.org ollama serve`. Use
  `http://localhost:11434/v1`. Not yet tested here.
- **LM Studio**: turn on *Enable CORS* in the server settings, and use
  `http://localhost:1234/v1`. Not yet tested here.

The endpoint must be HTTPS, or plain HTTP to `localhost` or `127.0.0.1`.
An HTTPS page can't reach other plain-HTTP addresses, and the key would
travel in the clear.

**A page on a public site reaching a model on your computer.** Chrome asks
your permission first (Local Network Access). This case has not been
checked automatically. Headless Chrome refuses it even when permission is
granted. It needs a check by hand in a normal browser window.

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

// Pythia, the AI card, on the page: the visitor's endpoint, key and model,
// the model calls the core asks for, and the runs' training logs.
//
// The key: held here, in memory, for this tab. "Remember on this device"
// stores it in localStorage under its own name, never with the settings.
// It goes only to the origin it was entered for, as a header, and never
// into the core (wasm), a URL, the panel, the log or an error message.

export const SETTINGS_STORE = "honeycrisp.pythia";
export const KEY_STORE = "honeycrisp.pythia.key";

export const OPENROUTER = { url: "https://openrouter.ai/api/v1", model: "deepseek/deepseek-v4.1-flash-1017" };

/** The settings a new visitor starts with: OpenRouter, max_tokens 16000,
 *  the other parameters the provider's own. */
export function defaultSettings() {
  return {
    preset: "openrouter", endpoint: OPENROUTER.url, model: OPENROUTER.model, reasoning: "", maxSteps: 80, user: "",
    // The agent's context size in tokens: every part of its prompt gets a
    // share of it (src/slot/pythia/budget.rs).
    contextTokens: 32000,
    params: {
      temperature: { on: false, value: "0.7" }, top_p: { on: false, value: "0.9" },
      max_tokens: { on: true, value: "16000" }, seed: { on: false, value: "0" },
    },
    target: "palimpsest", goal: "",
  };
}

/** What may be saved: the settings, never a key, whatever got into them. */
export function savable(s) {
  const d = defaultSettings();
  const pick = (o, keys) => Object.fromEntries(keys.filter((k) => k in o).map((k) => [k, o[k]]));
  const out = { ...d, ...pick(s, Object.keys(d)) };
  out.params = Object.fromEntries(Object.entries(d.params).map(([k, def]) => {
    const p = s.params?.[k];
    return [k, p ? { on: !!p.on, value: String(p.value ?? def.value) } : { ...def }];
  }));
  return out;
}

/** The settings' format: 2 from 0.2.4, 3 from 0.2.5, 4 with contextTokens
 *  (a format before it loads the default, 32000). Before 2, a value equal to
 *  that version's default (40 steps, 4000 tokens) was the default, not a
 *  choice, and moves to today's. */
const SETTINGS_VERSION = 4;
/** OpenRouter's default model before 3 (Maddy moved it to -1017). */
const OLD_MODEL = "deepseek/deepseek-v4.1-flash";

export function loadSettings(storage = globalThis.localStorage) {
  try {
    const raw = JSON.parse(storage.getItem(SETTINGS_STORE)) ?? {};
    const s = savable(raw);
    if ((raw.v ?? 1) < 3 && s.model === OLD_MODEL) s.model = OPENROUTER.model;
    if ((raw.v ?? 1) < 4) s.contextTokens = defaultSettings().contextTokens;
    if ((raw.v ?? 1) < 2 && Object.keys(raw).length) {
      if (Number(s.maxSteps) === 40) s.maxSteps = defaultSettings().maxSteps;
      if (s.params.max_tokens.value === "4000") s.params.max_tokens.value = defaultSettings().params.max_tokens.value;
    }
    return s;
  } catch { return defaultSettings(); }
}

export function saveSettings(s, storage = globalThis.localStorage) {
  storage.setItem(SETTINGS_STORE, JSON.stringify({ ...savable(s), v: SETTINGS_VERSION }));
}

/** The settings as the core's agent_start takes them: the parameters as
 *  text, "" for one left to the provider. */
export function coreConfig(s) {
  const p = (k) => (s.params[k].on ? String(s.params[k].value).trim() : "");
  return JSON.stringify({ model: s.model.trim(), reasoning: s.reasoning, user: s.user.trim(), max_steps: Number(s.maxSteps) || 80,
    context_tokens: Number(s.contextTokens) || 32000,
    temperature: p("temperature"), top_p: p("top_p"), max_tokens: p("max_tokens"), seed: p("seed") });
}

/** `<base>/chat/completions`, from an API base written any usual way. */
export function chatUrl(base) {
  return base.trim().replace(/\/+$/, "").replace(/\/chat\/completions$/, "") + "/chat/completions";
}

const LOCAL = new Set(["localhost", "127.0.0.1"]);

/** Why an endpoint can't be used, or null. HTTPS anywhere; plain HTTP only
 *  to this computer (an HTTPS page can't reach anything else over HTTP, and
 *  it would carry the key in the clear). */
export function endpointProblem(url) {
  let u;
  try { u = new URL(url.trim()); } catch { return "That isn't a URL: use one like https://openrouter.ai/api/v1."; }
  if (u.username || u.password) return "Leave the user name and password out of the URL: the key goes in its own field.";
  if (u.protocol === "https:") return null;
  if (u.protocol === "http:" && LOCAL.has(u.hostname)) return null;
  return "Use HTTPS, or plain HTTP to localhost or 127.0.0.1 only.";
}

function originOf(url) {
  try { return new URL(url.trim()).origin; } catch { return ""; }
}

/** The visitor's key, bound to the origin it was entered for. */
export class Keyring {
  constructor(storage = globalThis.localStorage) {
    this.storage = storage;
    this.key = "";
    this.origin = "";
    try {
      const saved = JSON.parse(storage.getItem(KEY_STORE));
      if (saved?.key && saved?.origin) { this.key = saved.key; this.origin = saved.origin; }
    } catch { /* nothing remembered */ }
  }

  /** A key for `endpoint`; `remember` stores it on this device (else any
   *  stored copy is forgotten). */
  set(key, endpoint, remember) {
    this.key = key.trim();
    this.origin = this.key ? originOf(endpoint) : "";
    if (remember && this.key) this.storage.setItem(KEY_STORE, JSON.stringify({ origin: this.origin, key: this.key }));
    else this.storage.removeItem(KEY_STORE);
  }

  remembered() {
    return this.storage.getItem(KEY_STORE) !== null;
  }

  /** The endpoint changed: a new origin forgets the key, here and stored. */
  retarget(endpoint) {
    if (this.key && originOf(endpoint) !== this.origin) this.forget();
  }

  forget() {
    this.key = "";
    this.origin = "";
    this.storage.removeItem(KEY_STORE);
  }

  /** The key, if `endpoint` is where it belongs; else "". */
  keyFor(endpoint) {
    return this.key && originOf(endpoint) === this.origin ? this.key : "";
  }
}

/** Whether two endpoint URLs share an origin (a key's binding). */
export function sameOrigin(a, b) {
  const o = originOf(a);
  return !!o && o === originOf(b);
}

/** The key field's placeholder for `endpoint`: never the key itself. */
export function keyHint(ring, endpoint) {
  if (ring.keyFor(endpoint)) return "a key is set (blank keeps it)";
  const local = LOCAL.has((() => { try { return new URL(endpoint.trim()).hostname; } catch { return ""; } })());
  return local ? "none (a local server may need none)" : "paste your key";
}

/** A model call's fetch options: the core's body as is, the key only for
 *  its own origin, no cookies, no referrer, no redirects, no cache. */
export function requestInit(body, ring, endpoint, signal) {
  const headers = { "Content-Type": "application/json", Accept: "text/event-stream" };
  const key = ring.keyFor(endpoint);
  if (key) headers.Authorization = `Bearer ${key}`;
  return { method: "POST", headers, body, credentials: "omit", referrerPolicy: "no-referrer", redirect: "error", cache: "no-store", mode: "cors", signal };
}

/** Text the page shows or hands the core, with the key taken out (a server
 *  may echo it back), and kept short. */
export function redact(text, key) {
  let t = String(text);
  if (key) t = t.split(key).join("[key]").replace(/Bearer \[key\]/g, "[key]");
  return t.slice(0, 300);
}

/** What a fetch that never got a response means, for the panel. */
export function networkProblem(endpoint) {
  const local = LOCAL.has((() => { try { return new URL(endpoint).hostname; } catch { return ""; } })());
  return local
    ? "No answer from the local server: is it running, and does it allow this page's origin (CORS)? See Help, Pythia Endpoints."
    : "Couldn't reach the endpoint, or it refused this page (CORS). Check the URL; see Help, Pythia Endpoints.";
}

/** The model calls the core asks for, made with fetch, one at a time.
 *  `emu()` is the running Emulator (null once powered off). */
export class Caller {
  constructor(ring, settings) {
    this.ring = ring;
    this.settings = settings;
    this.calls = new Map(); // id -> AbortController
  }

  /** Once a frame: start a call the core asks for; abort one it gave up.
   *  `current()` is the running Emulator, or null once it's powered off. */
  tick(current) {
    const emu = current();
    for (const [id, ctl] of this.calls) if (!emu.agent_call_live(id)) { ctl.abort(); this.calls.delete(id); }
    const id = emu.agent_request();
    if (id >= 0) this.call(current, id, emu.agent_body());
  }

  /** Abort every call (power off). */
  abortAll() {
    for (const ctl of this.calls.values()) ctl.abort();
    this.calls.clear();
  }

  async call(emu, id, body) {
    const endpoint = this.settings().endpoint;
    const key = this.ring.keyFor(endpoint);
    const ctl = new AbortController();
    this.calls.set(id, ctl);
    // Only while this call is still the one tracked under its id: ids
    // restart with each Emulator, so an old call's late end must not touch
    // a new call 1 (review #9).
    const mine = () => this.calls.get(id) === ctl;
    const end = (status, error) => { if (mine()) { this.calls.delete(id); emu()?.agent_end(id, status, redact(error, key)); } };
    let res;
    try {
      res = await fetch(chatUrl(endpoint), requestInit(body, this.ring, endpoint, ctl.signal));
    } catch {
      return end(0, ctl.signal.aborted ? "aborted" : networkProblem(endpoint));
    }
    if (!res.ok) {
      let why = "";
      try { why = (await res.text()).slice(0, 2000); } catch { /* nothing more */ }
      return end(res.status, `${res.statusText} ${why}`.trim());
    }
    try {
      const reader = res.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        const e = emu();
        if (!e || !mine()) { ctl.abort(); return; }
        e.agent_chunk(id, value);
      }
    } catch {
      return end(0, ctl.signal.aborted ? "aborted" : "the connection broke during the reply");
    }
    end(200, "");
  }
}

/** The training logs of this tab's runs, kept on the page: they outlive a
 *  Power Off, and leave only when the visitor saves them. */
export class Runs {
  constructor() { this.parts = []; this.runs = 0; }
  /** New lines; runs are counted here, once, not by rescanning (each call
   *  record carries a PNG, so the whole log is megabytes). */
  add(jsonl) {
    if (!jsonl) return;
    this.parts.push(jsonl);
    this.runs += (jsonl.match(/"type":"start"/g) ?? []).length;
  }
  text() { return this.parts.join(""); }
  count() { return this.runs; }
  /** Saved as far as here: leaving the page then loses nothing. */
  markSaved() { this.saved = this.parts.length; }
  unsaved() { return this.parts.length > (this.saved ?? 0); }
}

export function runsFileName(d = new Date()) {
  const p = (n) => String(n).padStart(2, "0");
  return `honeycrisp-runs-${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}-${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}.jsonl`;
}

//! OpenAI-compatible streaming backend: POST {url}/chat/completions with
//! `"stream": true`, server-sent events back. Plain HTTP/1.1 over std's
//! TcpStream (a local llama.cpp / Ollama on the tailnet; no TLS, no new
//! dependencies). All network I/O happens on a worker thread; `poll` only
//! drains a channel, so the emulation thread never waits on the network.

use crate::slot::vmode;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::backend::{Backend, Event, Request};
use super::machine::{Config, Env, Machine, State, Verdict};
use super::profile::{Applesoft, Keyboard};
#[cfg(test)]
use super::machine::{goal_section, retry_note};

/// Room for a reasoning model's thinking before the answer.
pub const MAX_TOKENS: u32 = 2000;

/// A display frame: pixels 0x00RRGGBB, width, height.
pub(super) type Frame = (Vec<u32>, usize, usize);

/// Default agent-loop step cap (configurable via with_max_steps).
pub const MAX_STEPS: usize = 8;
struct Job {
    model: String,
    max_tokens: u32,
    max_steps: usize,
    listing: bool,
    line_mode: bool,
    dma: bool,
    /// Per-program notes for the system prompt.
    notes: String,
    /// Bearer key for a hosted API (never logged).
    api_key: String,
    /// Reasoning effort to request ("" = model default).
    reasoning: String,
    prompt: String,
    context: String,
    agent: bool,
    /// Offer `revise`: the model may restate its own goal.
    revise: bool,
    /// Drive Threadsnake (the Palimpsest profile) instead of the keyboard.
    palimpsest: bool,
    /// The user's name in the history (mailbox #22); empty means "User".
    user: String,
    /// Where each agent run's training log goes (`trajectory.rs`), if anywhere.
    log_dir: Option<std::path::PathBuf>,
    cancel: Arc<AtomicBool>,
    /// The generation `start` gave this job; its events carry it.
    generation: u64,
}

/// Events out of one job, tagged with its generation: `poll` passes only the
/// latest job's, so a killed job that ends late (its CANCELLED, say) can't
/// end the session that replaced it. A cancel keeps the generation, so the
/// cancelled job's own end still arrives.
struct Out {
    tx: Sender<(u64, Event)>,
    generation: u64,
}

impl Out {
    fn send(&self, ev: Event) { let _ = self.tx.send((self.generation, ev)); }
}

/// What the network thread shares with the emulation thread.
#[derive(Clone)]
struct Shared {
    vision: Arc<AtomicBool>,
    /// The latest delivered frame.
    latest: Arc<Mutex<Option<Frame>>>,
    /// Set by the worker when it needs a fresh frame; the card delivers one
    /// and clears it. The whole point of the pull: false means no copy.
    want: Arc<AtomicBool>,
    /// What the agent thinks and does, for the window's side panel.
    log: crate::agent_panel::AgentLog,
    /// The display mode of `latest` (`slot::vmode` bits).
    mode: Arc<std::sync::atomic::AtomicU8>,
    /// How the last agent session ended (None while one runs).
    end: Arc<Mutex<Option<SessionEnd>>>,
    /// A drive motor runs (published each frame).
    busy: Arc<AtomicBool>,
    /// The guest's open pause, as the card last told it (P6).
    pause: Arc<Mutex<Option<super::Pause>>>,
    /// The user's messages to the running session (P7), from the host only.
    said: Interjections,
    /// The user's take-over (P7).
    take_over: TakeOver,
}

/// The host's take-over (design P7 (3)): it asks with `set`, and the machine
/// says with `held` when it has stopped, nothing in flight, so the host
/// hands the keyboard and mouse over then. Host-only, as `Interjections`.
#[derive(Clone, Default)]
pub struct TakeOver {
    want: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
}

impl TakeOver {
    pub fn set(&self, on: bool) { self.want.store(on, Ordering::Relaxed); }
    pub fn wanted(&self) -> bool { self.want.load(Ordering::Relaxed) }
    /// The machine is holding: the keyboard and mouse can be the user's.
    pub fn held(&self) -> bool { self.held.load(Ordering::Relaxed) }
    fn hold(&self, on: bool) { self.held.store(on, Ordering::Relaxed); }
}

/// The host's handle for typing into a running session (design P7): the
/// machine takes what's queued at its next Observe. Host-only: nothing on
/// the bus reaches it, so guest code can't speak for the user.
#[derive(Clone, Default)]
pub struct Interjections(Arc<Mutex<std::collections::VecDeque<String>>>);

impl Interjections {
    pub fn push(&self, message: impl Into<String>) {
        self.0.lock().unwrap().push_back(message.into());
    }

    fn drain(&self) -> Vec<String> {
        self.0.lock().unwrap().drain(..).collect()
    }
}

/// How an agent session ended: the host's way to know when it can't read
/// the mailbox (the Palimpsest target, whose driver is the guest's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// done, with its answer.
    Done(String),
    /// An error, or the step limit.
    Failed(String),
    /// Cancelled or KILLed.
    Interrupted,
}

/// Print an agent event, and log it for the side panel.
/// Through model_text: no escape sequence reaches the panel or stderr.
fn note(sh: &Shared, kind: crate::agent_panel::Kind, text: impl Into<String>) {
    let text = super::machine::model_text(&text.into());
    eprintln!("[pythia] {text}");
    sh.log.lock().unwrap().push_back((kind, text));
}

pub struct Http {
    model: String,
    max_tokens: u32,
    prompt: Vec<u8>,
    /// History context from the card, prepended to the next prompt.
    context: Vec<u8>,
    max_steps: usize,
    /// List the Applesoft program into each agent step's prompt.
    listing: bool,
    /// `type` takes `lines` (each + RETURN); a `wait` action.
    line_mode: bool,
    /// Offer peek/poke (poke = DMA; the card still needs switch + grant).
    dma: bool,
    notes: String,
    api_key: String,
    reasoning: String,
    /// Offer the model a `revise` action for its own goal.
    revise: bool,
    /// The Palimpsest profile: EXEC/EVAL/STATE through the guest's driver.
    palimpsest: bool,
    /// The user's name for the history (`with_user_name`).
    user: String,
    /// The training log's directory (`with_log_dir`).
    log_dir: Option<std::path::PathBuf>,
    /// The display mode of the next frame, kept with it once stored.
    next_mode: u8,
    /// Work for the network thread.
    jobs: Sender<Job>,
    /// Driver verdicts on proposals, for the agent loop.
    results: Sender<(u8, u8, Vec<u8>)>,
    shared: Shared,
    rx: Receiver<(u64, Event)>,
    /// The latest job's generation (see `Out`).
    generation: u64,
    /// Cancel flag of the stream in flight.
    cancel: Arc<AtomicBool>,
}

impl Http {
    /// `url` is the API base, e.g. `http://localhost:8080/v1`.
    pub fn new(url: &str, model: &str) -> Self {
        let (tx, rx) = channel();
        let (jobs, job_rx) = channel::<Job>();
        let (results, result_rx) = channel::<(u8, u8, Vec<u8>)>();
        let url = url.trim_end_matches('/').to_string();
        let shared = Shared { vision: Arc::default(), latest: Arc::default(), want: Arc::default(), log: Arc::default(), mode: Arc::default(), end: Arc::default(), busy: Arc::default(), pause: Arc::default(), said: Interjections::default(), take_over: TakeOver::default() };
        let worker_shared = shared.clone();
        // One long-lived worker: GENERATE on the emulation thread is just a
        // channel send (spawning a thread there can be preempted for >1 ms).
        std::thread::spawn(move || {
            for job in job_rx {
                let out = Out { tx: tx.clone(), generation: job.generation };
                let r = if job.agent {
                    while result_rx.try_recv().is_ok() {}
                    *worker_shared.end.lock().unwrap() = None;
                    agent(&url, &job, &worker_shared, &out, &result_rx)
                } else {
                    chat(&url, &job, &worker_shared, &out)
                };
                if let Err(e) = r {
                    if !job.cancel.load(Ordering::Relaxed) {
                        out.send(Event::Error(e.into_bytes()));
                    }
                }
            }
        });
        Http {
            model: model.to_string(),
            max_tokens: MAX_TOKENS,
            prompt: Vec::new(),
            context: Vec::new(),
            max_steps: MAX_STEPS,
            listing: false,
            line_mode: false,
            dma: false,
            notes: String::new(),
            api_key: String::new(),
            reasoning: String::new(),
            revise: false,
            palimpsest: false,
            user: String::new(),
            log_dir: None,
            next_mode: 0,
            jobs,
            results,
            shared,
            rx,
            generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Send the latest display frame with each request (a vision model).
    /// Needed for agent mode, which looks before every action.
    pub fn with_vision(self) -> Self {
        self.shared.vision.store(true, Ordering::Relaxed);
        self
    }

    /// Token budget per request. A reasoning model spends it on thinking
    /// first; too small and `content` comes back empty.
    pub fn with_max_tokens(mut self, n: u32) -> Self {
        self.max_tokens = n;
        self
    }

    /// Read the Applesoft program (READ_MEM, through the card and driver)
    /// before each agent step and show the model its listing.
    pub fn with_applesoft_listing(mut self) -> Self {
        self.listing = true;
        self
    }

    /// Line-oriented input (a command line, an adventure game): `type`
    /// takes `lines`, each entered with RETURN, and there is a `wait`.
    pub fn with_line_mode(mut self) -> Self {
        self.line_mode = true;
        self
    }

    /// What the user is called when they type into a session or take over
    /// ("<name> says: ..."): a setting, never built in (mailbox #22).
    pub fn with_user_name(mut self, name: impl Into<String>) -> Self {
        self.user = name.into();
        self
    }

    /// A bearer key for a hosted OpenAI-compatible API (OpenRouter, say).
    pub fn with_api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = key.into();
        self
    }

    /// How hard the model should think per step: "low", "medium", "high"
    /// (OpenRouter's reasoning effort).
    pub fn with_reasoning(mut self, effort: impl Into<String>) -> Self {
        self.reasoning = effort.into();
        self
    }

    /// Notes for the program being operated (keys, menus, hints), added to
    /// the system prompt: what makes the generic agent fit one program.
    pub fn with_notes(mut self, notes: impl Into<String>) -> Self {
        self.notes = notes.into();
        self
    }

    /// Offer the model peek (mediated READ_MEM) and poke (DMA write) actions.
    /// The card still decides: no switch edge or no CAP_DMA, no write.
    pub fn with_dma(mut self) -> Self {
        self.dma = true;
        self
    }

    /// How the last agent session ended, once it has (None before and
    /// while one runs).
    pub fn session_end(&self) -> Arc<Mutex<Option<SessionEnd>>> {
        self.shared.end.clone()
    }

    /// Where the host takes over from the running session and resumes it.
    pub fn take_over(&self) -> TakeOver {
        self.shared.take_over.clone()
    }

    /// Where the host queues the user's messages to the running session.
    pub fn interjections(&self) -> Interjections {
        self.shared.said.clone()
    }

    /// The agent's running log (thoughts, actions, problems) for a UI.
    pub fn log(&self) -> crate::agent_panel::AgentLog {
        self.shared.log.clone()
    }

    /// Let the model revise its own goal (`do "revise"`): sharpen a vague
    /// goal, or aim at a nearer target. The user's goal stays in every
    /// prompt beside the revision, and `done` still answers to it.
    pub fn with_goal_revision(mut self) -> Self {
        self.revise = true;
        self
    }

    /// Drive Threadsnake on Palimpsest (design P4): the model runs code
    /// through EXEC, EVAL and STATE, which the guest's own driver serves.
    /// Full control: no per-action policy; KILL and the audit log stay.
    pub fn with_palimpsest(mut self) -> Self {
        self.palimpsest = true;
        self
    }

    /// Log each agent run for training (`trajectory.rs`): one JSONL file per
    /// run in `dir`, with the frames it was shown beside it.
    pub fn with_log_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.log_dir = Some(dir.into());
        self
    }

    /// Cap on agent-loop steps before it gives up.
    pub fn with_max_steps(mut self, n: usize) -> Self {
        self.max_steps = n;
        self
    }

    fn start(&mut self, agent: bool) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation += 1;
        // Through the card: the guest's bytes, as every one is (mailbox #32).
        let prompt = super::guest_lines(&std::mem::take(&mut self.prompt));
        let context = super::guest_lines(&std::mem::take(&mut self.context));
        let _ = self.jobs.send(Job { model: self.model.clone(), max_tokens: self.max_tokens, max_steps: self.max_steps, listing: self.listing, line_mode: self.line_mode || self.listing, dma: self.dma, notes: self.notes.clone(), api_key: self.api_key.clone(), reasoning: self.reasoning.clone(), prompt, context, agent, revise: self.revise, palimpsest: self.palimpsest, user: self.user.clone(), log_dir: self.log_dir.clone(), cancel: self.cancel.clone(), generation: self.generation });
    }
}

impl Backend for Http {
    fn submit(&mut self, req: Request) {
        match req {
            Request::Prompt(t) => self.prompt.extend(t),
            Request::Generate => self.start(false),
            Request::Agent => self.start(true),
            Request::Cancel => self.cancel.store(true, Ordering::Relaxed),
            Request::Result { verdict, value, data, .. } => { let _ = self.results.send((verdict, value, data)); }
            Request::History(c) => self.context = c,
        }
    }

    fn poll(&mut self) -> Option<Event> {
        // An older job's events are stale: drop them.
        while let Ok((generation, ev)) = self.rx.try_recv() {
            if generation == self.generation { return Some(ev); }
        }
        None
    }

    fn wants_frame(&self) -> bool {
        self.shared.vision.load(Ordering::Relaxed) && self.shared.want.load(Ordering::Relaxed)
    }

    fn frame(&mut self, px: &[u32], w: usize, h: usize) {
        // A memcpy under an uncontended lock; PNG work happens on the worker.
        // Busy lock: skip, and stay wanted, so the next frame is stored
        // (clearing `want` here handed the model the previous screen).
        if let Ok(mut f) = self.shared.latest.try_lock() {
            match &mut *f {
                Some((buf, fw, fh)) if buf.len() == px.len() => { buf.copy_from_slice(px); (*fw, *fh) = (w, h); }
                f => *f = Some((px.to_vec(), w, h)),
            }
            self.shared.mode.store(self.next_mode, Ordering::Relaxed);
            self.shared.want.store(false, Ordering::Relaxed);
        }
    }

    fn video_mode(&mut self, mode: u8) {
        self.next_mode = mode;
    }

    fn drive_busy(&mut self, on: bool) {
        self.shared.busy.store(on, Ordering::Relaxed);
    }

    fn pause(&mut self, p: Option<&super::Pause>) {
        *self.shared.pause.lock().unwrap() = p.cloned();
    }

    /// Stop the job in flight and move to a new generation: whatever it
    /// still sends is stale, whether or not a new job follows.
    fn reset(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.generation += 1;
        while self.rx.try_recv().is_ok() {}
        self.shared.said.drain(); // the user's words were for the session that's gone
        self.shared.take_over.set(false);
        self.shared.take_over.hold(false);
    }
}

/// Ask the card for a fresh frame and wait for it (the emulation thread
/// delivers one on its next frame wrap). No-op without vision.
fn want_fresh(sh: &Shared, cancel: &AtomicBool) {
    if !sh.vision.load(Ordering::Relaxed) { return; }
    sh.want.store(true, Ordering::Relaxed);
    let t = std::time::Instant::now();
    while sh.want.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A chat request body: optional system text, user text, and the frame
/// as a PNG image_url part when there is one. Built on the worker thread,
/// since PNG-encoding a frame takes milliseconds.
fn request_body(model: &str, max_tokens: u32, system: Option<&str>, user: &str, frame: Option<&Frame>, schema: Option<&serde_json::Value>) -> String {
    let content = match frame {
        None => serde_json::json!(user),
        Some((px, w, h)) => {
            let img = frame_png(px, *w, *h);
            // PYTHIA_FRAME_DUMP=path: save exactly what the model is shown.
            if let Ok(path) = std::env::var("PYTHIA_FRAME_DUMP") { let _ = std::fs::write(path, &img); }
            serde_json::json!([
                { "type": "text", "text": user },
                { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", base64(&img)) } },
            ])
        }
    };
    let mut messages = vec![];
    if let Some(sys) = system { messages.push(serde_json::json!({ "role": "system", "content": sys })); }
    messages.push(serde_json::json!({ "role": "user", "content": content }));
    let mut body = serde_json::json!({ "model": model, "messages": messages, "max_tokens": max_tokens, "stream": true });
    let dump = std::env::var("PYTHIA_REQUEST_DUMP").ok();
    if let Some(schema) = schema {
        body["provider"] = serde_json::json!({ "require_parameters": true });
        body["response_format"] = serde_json::json!({
            "type": "json_schema",
            "json_schema": { "name": "agent_action", "strict": true, "schema": schema },
        });
    }
    // PYTHIA_REQUEST_DUMP=path: save exactly what the model is sent.
    if let Some(path) = dump { let _ = std::fs::write(path, body.to_string()); }
    body.to_string()
}

/// Every key the agent may press: each printable ASCII character, plus the
/// named keys. The schema's enum, so a word can't be sent as a "key".
#[cfg(test)]
fn key_names() -> Vec<String> {
    let mut v: Vec<String> = (0x20u8..0x7F).map(|c| (c as char).to_string()).collect();
    v.extend(["RETURN", "ESC", "SPACE", "CTRL-C", "LEFT", "RIGHT"].map(String::from));
    v
}

/// The agent's reply, enforced by the server's constrained decoding. `thought`
/// comes first so the model reasons briefly before it commits to an action
/// (structured output suppresses free-form thinking on some models).
#[cfg(test)]
fn action_schema(dma: bool) -> serde_json::Value {
    action_schema_for(dma, false)
}

#[cfg(test)]
fn action_schema_for(dma: bool, line_mode: bool) -> serde_json::Value {
    action_schema_with(dma, line_mode, false)
}

#[cfg(test)]
fn action_schema_with(dma: bool, line_mode: bool, revise: bool) -> serde_json::Value {
    action_schema_mouse(dma, line_mode, revise, false)
}

/// The schema, with the mouse's kinds when `mouse`.
pub(super) fn action_schema_mouse(dma: bool, line_mode: bool, revise: bool, mouse: bool) -> serde_json::Value {
    // Four flat fields, all required, no unions: some providers mis-decode
    // anyOf (the thought said "press RETURN", the action came out done "x"),
    // and with many optional fields the model typed its screen description.
    // `input` means one thing per `do` (see `parse`).
    let mut kinds = vec!["type", "key"];
    if mouse { kinds.extend(["move", "click", "double", "drag", "down", "up"]); }
    if dma { kinds.extend(["peek", "poke"]); }
    if line_mode { kinds.push("wait"); }
    kinds.extend(["note", "patch"]);
    if revise { kinds.push("revise"); }
    kinds.push("done");
    serde_json::json!({
        "type": "object",
        "properties": {
            "screen": { "type": "string", "maxLength": 400 },
            "thought": { "type": "string", "maxLength": 400 },
            "do": { "type": "string", "enum": kinds },
            "input": { "type": "array", "items": { "type": "string", "maxLength": 239 }, "maxItems": 60 },
        },
        "required": ["screen", "thought", "do", "input"],
        "additionalProperties": false,
    })
}

/// The reply text: `content`, or, when the server routed the constrained
/// answer into `reasoning_content` (LM Studio does for some models), that.
pub(super) fn answer_text<'a>(content: &'a str, reasoning: &'a str) -> &'a str {
    if content.trim().is_empty() { reasoning } else { content }
}

/// The `thought` field of a structured reply, if any.
pub(super) fn thought_of(reply: &str) -> Option<String> {
    let a = reply.find('{')?;
    let v: serde_json::Value = serde_json::Deserializer::from_str(&reply[a..]).into_iter().next()?.ok()?;
    v["thought"].as_str().map(str::to_string)
}

fn latest(sh: &Shared) -> Option<Frame> {
    if !sh.vision.load(Ordering::Relaxed) { return None; }
    sh.latest.lock().ok()?.clone()
}

/// GENERATE: stream the answer back as TOKENS.
fn chat(url: &str, job: &Job, sh: &Shared, tx: &Out) -> Result<(), String> {
    want_fresh(sh, &job.cancel);
    let user = if job.context.is_empty() { job.prompt.clone() } else { format!("{}\n{}", job.context, job.prompt) };
    let body = request_body(&job.model, job.max_tokens, None, &user, latest(sh).as_ref(), None);
    stream(url, &job.api_key, &body, &job.cancel, &mut |c, _r| { tx.send(Event::Tokens { text: chat_bytes(c), last: false }); })?;
    if !job.cancel.load(Ordering::Relaxed) {
        tx.send(Event::Tokens { text: Vec::new(), last: true });
    }
    Ok(())
}

/// The system prompt, from what this run offers: the same core for any
/// program; Applesoft, DMA and per-program notes added as given.
#[cfg(test)]
fn system_prompt(job: &Job) -> String {
    system_prompt_for(job.listing, job.line_mode, job.dma, job.revise, &job.notes, false)
}

/// The system prompt for a run that offers these: `listing` (Applesoft),
/// line mode, DMA, goal revision, the program's notes, and the mouse.
pub(super) fn system_prompt_for(listing: bool, line_mode: bool, dma: bool, revise: bool, notes: &str, mouse: bool) -> String {
    let mut p = String::from("You operate an Apple IIgs computer. Each turn you are presented with:\n\
- SCREEN: one screenshot of the Apple IIgs display as it is now (the attached image), its display mode, \
and whether it changed since your last action.\n\
- TEXT PAGE: when the display shows text, the exact characters on the screen, read from memory. \
Trust it over your reading of the image for any text; use the image for graphics.\n");
    if mouse {
        p.push_str(&format!("  Points on the screen are pixels of this screenshot, {SHOT_W} x {SHOT_H}: x across from its left \
edge, y down from its top. The picture inside its border spans {}; points in the border are refused. \
In super hi-res you are also told where the mouse pointer is.\n", picture_span()));
    }
    if listing {
        p.push_str("- MACHINE STATE: whether Applesoft is running, and the BASIC program in memory as LIST shows it. \
Trust it over what you remember typing.\n");
    }
    p.push_str("- NOTEBOOK: notes you wrote yourself with do \"note\", kept across turns.\n\
- HISTORY: your earlier actions and their results, oldest first. It is the past: \
never assume the screen still shows what it showed before.\n\n\
You act through commands of your own: ");
    p.push_str(match (mouse, dma) {
        (false, false) => "the keyboard.\n\n",
        (false, true) => "the keyboard, and reading and writing memory.\n\n",
        (true, false) => "the keyboard and the mouse.\n\n",
        (true, true) => "the keyboard, the mouse, and reading and writing memory.\n\n",
    });
    p.push_str("Reply with one JSON object of four fields: \"screen\" (what this image shows now, read fresh), \
\"thought\" (briefly: what to do next and why), \"do\" (the kind of action), and \"input\" (a list of strings: \
its argument, one line per string):\n");
    if line_mode {
        p.push_str("- do \"type\": input is what to type, one command or program line per string, e.g. \
[\"10 PRINT 1\",\"20 GOTO 10\",\"RUN\"]; each is entered with RETURN. Never join lines with | or ;. \
Only what to type: commands, never descriptions.\n");
    } else {
        p.push_str("- do \"type\": input is the text to type (a newline is RETURN).\n");
    }
    p.push_str("- do \"key\": input is one key: a character, or RETURN, ESC, SPACE, CTRL-C, LEFT, RIGHT.\n");
    if mouse {
        p.push_str("- do \"move\": input is \"x y\", a point of the screenshot: move the mouse pointer there.\n\
- do \"click\": input is \"x y\": move there, press and release the button: select an icon, press a button, \
bring a window forward, put the cursor in a text field.\n\
- do \"double\": input is \"x y\": double-click there: open an icon (a disk, folder, document or application).\n\
- do \"drag\": input is \"x1 y1 x2 y2\": press at the first point, move to the second with the button held, \
release there: move an icon or a window, drag a scroll bar.\n\
- do \"down\" and do \"up\": press or release the button where the pointer is (input empty, or \"x y\" to move \
there first). Menus open only while the button is held: down on a menu's title in the menu bar, look at \
the menu, then up on the item you want (up away from the menu chooses nothing).\n");
    }
    if dma {
        p.push_str("- do \"peek\": input is a hex address and a hex length, e.g. \"$0400 28\" (40 bytes): reads up to $F0 bytes \
(E1:2000 for other banks).\n\
- do \"poke\": input is a hex address and hex bytes, e.g. \"$2000 FF 7F 00\": writes up to 240 bytes in bank 0 \
by direct memory access, even while a program runs; the I/O page $C000-$CFFF cannot be poked. \
Text page 1 is $0400-$07FF (screen codes A0-DF are normal text), hi-res page 1 $2000-$3FFF.\n");
    }
    if line_mode {
        p.push_str("- do \"wait\": input is seconds to let the machine run (loading, an animation), 1-30.\n");
    }
    p.push_str("- do \"note\": input is a note for your notebook (a plan, a memory layout, addresses, findings). \
The notebook is shown to you every turn; your thoughts are not, so write down anything you will need later.\n\
- do \"patch\": input is a unified diff that edits the notebook: one or more hunks, each starting with @@, \
lines beginning with a space are unchanged context, \"-\" removes a line, \"+\" adds one; context and \
removed lines must match the notebook exactly. A hunk with only \"+\" lines appends.\n");
    if revise {
        p.push_str("- do \"revise\": input is your goal restated: sharper where the user's is vague, or a nearer \
target when you learn the goal as given cannot be reached directly. It replaces GOAL from the next turn; the \
user's ORIGINAL GOAL stays shown and is what you answer to. Revise to aim better, never to make done easier.\n");
    }
    p.push_str("- do \"done\": input says in a sentence what was achieved. It ends the session for good: \
only when the goal is fully and visibly reached.\n\n\
Rules: one action per turn. Describe only what is actually on the screen, not what you expect from \
knowing the program. A command typed at a prompt runs only after RETURN. If the screen did not change \
after your action, the machine may still be busy: wait rather than repeat it.");
    // Persistence, with an honest account of what the card can reach.
    p.push_str("\n\nDo not stop until the goal is reached: done ends the session for good, and nothing \
resumes it. ");
    p.push_str(match (mouse, dma) {
        (false, false) => "Your only reach into the machine is the keyboard. ",
        (false, true) => "Your only reach into the machine is the keyboard and memory (peek and poke): ",
        (true, false) => "Your only reach into the machine is the keyboard and the mouse. ",
        (true, true) => "Your only reach into the machine is the keyboard, the mouse and memory (peek and poke): ",
    });
    p.push_str(if mouse { "you cannot reset or restart the machine, power it off, or change disks. " } else {
        "you cannot reset or restart the machine, power it off, use the mouse, or change disks. "
    });
    p.push_str("\
When stuck, change approach rather than repeat: re-read the screen and text page, press ESC or RETURN \
to dismiss a prompt or menu, wait if the machine is busy, try a different command");
    p.push_str(if listing { ", or press CTRL-C to stop a running BASIC program." } else { "." });
    if listing { p.push_str("\n\n"); p.push_str(APPLESOFT_NOTES); }
    if !notes.trim().is_empty() {
        p.push_str("\n\nNotes for this program:\n");
        p.push_str(notes.trim());
    }
    p
}

/// Applesoft facts the model gets wrong, appended in Applesoft mode.
const APPLESOFT_NOTES: &str = "Applesoft BASIC notes: \
To delete line N, type just N then RETURN (there is no DELETE command). \
To change a line, retype the whole line with the same number. NEW erases the program. \
There is no LINE, CIRCLE, ELSE, WHILE or END IF. IF ... THEN applies to the rest of the line. \
Hi-res: HGR (280x160 with 4 text lines below) or HGR2 (full 280x192, no text). \
HCOLOR=0 to 7 (3 = white, 0/4 = black). HPLOT X,Y draws a point; HPLOT X1,Y1 TO X2,Y2 draws a line; \
X must be 0-279 and Y 0-159 (HGR) or 0-191 (HGR2), else ?ILLEGAL QUANTITY ERROR. \
Arrays over 10 elements need DIM, e.g. DIM X(8),Y(8). Variable names: only the first 2 characters count. \
CTRL-C stops a running program; TEXT returns to the text screen.";

/// One model decision, in the keyboard targets' vocabulary.
#[derive(Debug, PartialEq)]
pub(super) enum Step {
    Keys(Vec<u8>),
    /// Read `len` bytes at a 24-bit address (mediated READ_MEM).
    Peek(u32, u16),
    /// Write bytes at an address by DMA (needs the switch and the grant).
    Poke(u32, Vec<u8>),
    /// Let the machine run this many seconds (1-30), then look again.
    Wait(u64),
    /// Write to the notebook, kept across turns.
    Note(String),
    /// Edit the notebook with unified-diff hunks.
    Patch(String),
    /// Restate the goal (only when the run offers it).
    Revise(String),
    Done(String),
    /// A mouse action (only when the run offers the mouse).
    Pointer(Pointer),
}

/// A mouse action, at points of the screenshot the model sees (704 x 464:
/// the framebuffer with its scanlines doubled).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pointer {
    Move(u16, u16),
    Click(u16, u16),
    Double(u16, u16),
    Drag(u16, u16, u16, u16),
    /// Press or release, where the pointer is, or after moving to a point.
    Down(Option<(u16, u16)>),
    Up(Option<(u16, u16)>),
}

/// The screenshot's size: the framebuffer, scanlines doubled.
pub const SHOT_W: u16 = crate::video::FB_W as u16;
pub const SHOT_H: u16 = 2 * crate::video::FB_H as u16;
/// The picture inside the screenshot's border, in its pixels (inclusive):
/// the only places the guest's pointer can go.
pub const PICTURE_X: (u16, u16) = (crate::video::BORDER_X as u16, (crate::video::BORDER_X + crate::video::ACTIVE_W) as u16 - 1);
pub const PICTURE_Y: (u16, u16) = (2 * crate::video::BORDER_Y as u16, 2 * (crate::video::BORDER_Y + crate::video::ACTIVE_H) as u16 - 1);

/// "x 32-671, y 32-431": where points may be.
fn picture_span() -> String {
    format!("x {}-{}, y {}-{}", PICTURE_X.0, PICTURE_X.1, PICTURE_Y.0, PICTURE_Y.1)
}

/// "x y" (any separators) → points of the screenshot, `n` numbers.
fn points(input: &str, n: &[usize]) -> Result<Vec<u16>, String> {
    let v: Vec<u16> = input.split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect();
    if !n.contains(&v.len()) {
        return Err(format!("{input:?}: give {} numbers, x then y, pixels of the screenshot", n.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(" or ")));
    }
    for xy in v.chunks(2) {
        let inside = |v: u16, (lo, hi): (u16, u16)| (lo..=hi).contains(&v);
        if !inside(xy[0], PICTURE_X) || !inside(xy[1], PICTURE_Y) {
            return Err(format!("point {} {} is outside the picture, which spans {} (the screenshot is {SHOT_W} x {SHOT_H} with a border)",
                xy[0], xy[1], picture_span()));
        }
    }
    Ok(v)
}

/// "$0400", "0x0400", "0400", "E1:2000", "$E1/2000" → 24-bit address.
fn parse_addr(a: &str) -> Result<u32, String> {
    let h: String = a.trim().trim_start_matches('$').trim_start_matches("0x").chars().filter(|c| !matches!(c, ':' | '/')).collect();
    u32::from_str_radix(&h, 16).ok().filter(|&v| v <= 0xFF_FFFF).ok_or_else(|| format!("bad address {a:?}: use hex like $0400"))
}

/// "FF 7f,00" → bytes.
fn parse_bytes(b: &str) -> Result<Vec<u8>, String> {
    let v: Result<Vec<u8>, _> = b.split(|c: char| c == ' ' || c == ',').filter(|t| !t.is_empty())
        .map(|t| u8::from_str_radix(t.trim_start_matches('$'), 16)).collect();
    v.ok().filter(|v| !v.is_empty() && v.len() <= 240).ok_or_else(|| format!("bad bytes {b:?}: use hex like \"A0 C1 FF\" (1-240 bytes)"))
}

/// The first {...} in the model's reply, as an action. Prose around it is
/// tolerated; anything outside the vocabulary is an error.
#[cfg(test)]
fn parse_step(content: &str) -> Result<Step, String> {
    parse(content, false)
}

/// `line_mode` (Applesoft): `lines` are each typed with RETURN, a `text`
/// gets a final RETURN if it lacks one, and a key name typed as text is
/// that key. Raw mode types exactly what it is given.
#[cfg(test)]
fn parse(content: &str, line_mode: bool) -> Result<Step, String> {
    parse_with(content, line_mode, false)
}

/// Applesoft has no use for "|": outside quotes it separates lines the
/// model ran together ("10 PRINT 1 | 20 GOTO 10").
fn split_pipes(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (vec![], String::new(), false);
    for c in line.chars() {
        match c {
            '"' => { quoted = !quoted; cur.push(c) }
            '|' if !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out.retain(|l| !l.is_empty());
    out
}

pub(super) fn parse_with(content: &str, line_mode: bool, applesoft: bool) -> Result<Step, String> {
    // Take the first complete JSON object; models sometimes follow it with a
    // second action or prose, which is ignored (one action per step).
    let Some(a) = content.find('{') else { return Err(format!("no JSON action in {content:?}")) };
    let v: serde_json::Value = serde_json::Deserializer::from_str(&content[a..])
        .into_iter::<serde_json::Value>()
        .next()
        .ok_or_else(|| format!("no JSON action in {content:?}"))?
        .map_err(|e| format!("bad action JSON: {e}"))?;
    // The schema's shape is {do, input}; older shapes ({"action":{"do":..}}
    // and {"action":"type",...}) are still accepted.
    // `input` is a list of lines (a bare string is accepted too).
    let input_lines: Option<Vec<String>> = match &v["input"] {
        serde_json::Value::Array(a) => Some(a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()),
        serde_json::Value::String(t) => Some(t.split('\n').map(str::to_string).collect()),
        _ => None,
    };
    let v = if let (Some(d), Some(lines)) = (v["do"].as_str(), input_lines) {
        let lines: Vec<String> = if applesoft { lines.iter().flat_map(|l| split_pipes(l)).collect() } else { lines };
        let joined = lines.join("\n");
        let input = joined.as_str();
        let mut f = serde_json::json!({ "action": d });
        match d {
            "type" if line_mode => {
                let lines: Vec<&String> = if input.trim().is_empty() { vec![] } else { lines.iter().collect() };
                f["lines"] = serde_json::json!(lines);
            }
            "type" => f["text"] = serde_json::json!(input),
            "key" => f["key"] = serde_json::json!(input.trim()),
            "wait" => f["seconds"] = serde_json::json!(input.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty()).and_then(|t| t.parse::<u64>().ok())),
            "done" => f["answer"] = serde_json::json!(lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ")),
            "note" | "patch" => f["note"] = serde_json::json!(input),
            "move" | "click" | "double" | "drag" | "down" | "up" => f["point"] = serde_json::json!(lines.join(" ")),
            "revise" => f["goal"] = serde_json::json!(lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ").trim()),
            "peek" | "poke" => {
                let flat = lines.join(" ");
                let (addr, rest) = flat.trim().split_once(char::is_whitespace).unwrap_or((flat.trim(), ""));
                f["addr"] = serde_json::json!(addr);
                // The length is hex, like every number on this machine.
                if d == "peek" { f["len"] = serde_json::json!(u64::from_str_radix(rest.trim().trim_start_matches('$'), 16).ok()); } else { f["bytes"] = serde_json::json!(rest.trim()); }
            }
            _ => {}
        }
        f
    } else {
        match v.get("action") {
            Some(a) if a.is_object() => { let mut f = a.clone(); f["action"] = a["do"].clone(); f }
            _ => v,
        }
    };
    let key = |k: &str| -> Result<u8, String> {
        match k.to_ascii_uppercase().as_str() {
            "RETURN" | "ENTER" => Ok(0x0D),
            "ESC" | "ESCAPE" => Ok(0x1B),
            "SPACE" => Ok(b' '),
            "CTRL-C" | "CTRL+C" | "^C" => Ok(0x03),
            "LEFT" => Ok(0x08),
            "RIGHT" => Ok(0x15),
            _ if k.len() == 1 && k.is_ascii() => Ok(k.as_bytes()[0]),
            _ => Err(format!("unknown key {k:?}")),
        }
    };
    match v["action"].as_str() {
        Some("key") => Ok(Step::Keys(vec![key(v["key"].as_str().unwrap_or(""))?])),
        // A newline is RETURN; so is a literal backslash-n, which models
        // sometimes produce by escaping twice.
        Some("type") if line_mode => {
            if let Some(lines) = v["lines"].as_array().filter(|l| !l.is_empty()) {
                let mut keys = Vec::new();
                for l in lines {
                    for part in l.as_str().unwrap_or("").replace("\\n", "\n").split('\n') {
                        keys.extend(to_ascii(part.trim_end_matches('\r')));
                        keys.push(0x0D);
                    }
                }
                return Ok(Step::Keys(keys));
            }
            let t = v["text"].as_str().unwrap_or("");
            if t.is_empty() { return Err(NOTHING_TO_TYPE.into()); }
            if t.trim().len() > 1 {
                if let Ok(k) = key(t.trim()) { return Ok(Step::Keys(vec![k])); }
            }
            let mut keys = typed(t);
            if keys.last() != Some(&0x0D) { keys.push(0x0D); }
            Ok(Step::Keys(keys))
        }
        Some("type") => {
            let keys = typed(v["text"].as_str().unwrap_or(""));
            if keys.is_empty() { Err(NOTHING_TO_TYPE.into()) } else { Ok(Step::Keys(keys)) }
        }
        Some("done") => {
            // A real answer says something; "x" or "Placeholder" is a decoder
            // falling through, not the model finishing.
            let a = v["answer"].as_str().unwrap_or("").trim();
            if a.split_whitespace().count() < 2 || a.eq_ignore_ascii_case("placeholder") {
                return Err(format!("done with answer {a:?}: done ends the session for good; \
if the goal is reached, say in a sentence what was achieved, otherwise choose another action"));
            }
            Ok(Step::Done(a.to_string()))
        }
        Some("note") => match v["note"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => Ok(Step::Note(n.to_string())),
            None => Err("a note with nothing in it".into()),
        },
        Some("patch") => match v["note"].as_str().filter(|n| !n.trim().is_empty()) {
            Some(d) => Ok(Step::Patch(d.to_string())),
            None => Err("a patch with nothing in it".into()),
        },
        Some("revise") => match v["goal"].as_str().map(str::trim).filter(|g| !g.is_empty()) {
            Some(g) => Ok(Step::Revise(g.to_string())),
            None => Err("a revised goal with nothing in it".into()),
        },
        Some(d @ ("move" | "click" | "double" | "drag" | "down" | "up")) => {
            let input = v["point"].as_str().unwrap_or("");
            let at = |n: &[usize]| points(input, n);
            Ok(Step::Pointer(match d {
                "move" => { let p = at(&[2])?; Pointer::Move(p[0], p[1]) }
                "click" => { let p = at(&[2])?; Pointer::Click(p[0], p[1]) }
                "double" => { let p = at(&[2])?; Pointer::Double(p[0], p[1]) }
                "drag" => { let p = at(&[4])?; Pointer::Drag(p[0], p[1], p[2], p[3]) }
                _ => {
                    let p = at(&[0, 2])?;
                    let p = (p.len() == 2).then(|| (p[0], p[1]));
                    if d == "down" { Pointer::Down(p) } else { Pointer::Up(p) }
                }
            }))
        }
        Some("wait") => Ok(Step::Wait(v["seconds"].as_u64().unwrap_or(2).clamp(1, 30))),
        Some("peek") => {
            let len = v["len"].as_u64().filter(|&n| (1..=240).contains(&n)).ok_or("peek length must be 1-F0 (hex)")?;
            Ok(Step::Peek(parse_addr(v["addr"].as_str().unwrap_or(""))?, len as u16))
        }
        Some("poke") => Ok(Step::Poke(parse_addr(v["addr"].as_str().unwrap_or(""))?, parse_bytes(v["bytes"].as_str().unwrap_or(""))?)),
        _ => Err(format!("unknown action in {v}")),
    }
}

const NOTHING_TO_TYPE: &str = "a type action with nothing to type: put the command in input, \
e.g. \"do\":\"type\",\"input\":\"EXAMINE TREE\", or use do \"key\" with input RETURN";

/// Text as keys: newline (or a literal backslash-n, which models produce
/// by escaping twice) is RETURN.
fn typed(t: &str) -> Vec<u8> {
    to_ascii(&t.replace("\\n", "\n")).iter().map(|&c| if c == b'\n' { 0x0D } else { c }).collect()
}

/// Rows of a text page (`main`, plus `aux` in 80-column mode, where aux
/// holds the even columns), trailing spaces trimmed.
pub(super) fn text_rows(main: &[u8], aux: Option<&[u8]>, page2: bool) -> Vec<String> {
    let base = if page2 { 0x800 } else { 0x400 };
    (0..24).map(|r| {
        let a = crate::video::text_addr(page2, r) - base;
        let row: String = match aux {
            Some(aux) => (0..40).flat_map(|i| [screen_char(aux[a + i]), screen_char(main[a + i])]).collect(),
            None => main[a..a + 40].iter().map(|&b| screen_char(b)).collect(),
        };
        row.trim_end().to_string()
    }).collect()
}

/// Rows as a block: leading and trailing blank rows dropped, the rest kept.
/// The screen's rows from the first used to the last, each set off by
/// "  |", so no row starts a line of the prompt: a program PRINTing at
/// column 0 can't pass for the user's words (mailbox #32).
pub(super) fn text_block(rows: &[String]) -> String {
    let first = rows.iter().position(|r| !r.is_empty()).unwrap_or(rows.len());
    let last = rows.iter().rposition(|r| !r.is_empty()).map_or(0, |i| i + 1);
    rows.get(first..last).map(|r| r.iter().map(|l| format!("  |{l}")).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// The display mode in words.
pub(super) fn display_name(mode: u8) -> String {
    if mode & vmode::SHR != 0 { return "super hi-res graphics".into(); }
    let page = if mode & vmode::PAGE2 != 0 { " (page 2)" } else { "" };
    if mode & vmode::TEXT != 0 {
        return format!("{}-column text{page}", if mode & vmode::COL80 != 0 { 80 } else { 40 });
    }
    let g = if mode & vmode::DHIRES != 0 { "double hi-res graphics" } else if mode & vmode::HIRES != 0 { "hi-res graphics" } else { "lo-res graphics" };
    let mixed = if mode & vmode::MIXED != 0 { " with 4 lines of text below" } else { "" };
    format!("{g}{page}{mixed}")
}

/// An Apple II text-screen byte as the ASCII character it shows.
fn screen_char(b: u8) -> char {
    let c = match b {
        0x00..=0x7F => { let c = b & 0x3F; if c < 0x20 { c + 0x40 } else { c } } // inverse/flash
        0x80..=0x9F => b - 0x40,
        _ => b & 0x7F,
    };
    if (0x20..0x7F).contains(&c) { c as char } else { ' ' }
}

/// Poll `next` (a frame hash) until it repeats `stable` times in a row or
/// `max` polls pass; returns the polls used.
fn settle_on<T>(mut next: impl FnMut() -> Option<T>, same_as: impl Fn(&T, &T) -> bool, stable: usize, max: usize) -> usize {
    let (mut last, mut same): (Option<T>, usize) = (None, 0);
    for n in 1..=max {
        let h = next();
        if matches!((&h, &last), (Some(a), Some(b)) if same_as(a, b)) { same += 1 } else { same = 1 }
        if same >= stable { return n; }
        last = h;
    }
    max
}

/// Pixels that may differ while the screen counts as unchanged: a flashing
/// cursor (a 7x8 cell, ~56 px) must not read as "changed".
const SAME_SCREEN_PX: usize = 400;

pub(super) fn same_screen(a: &Frame, b: &Frame) -> bool {
    a.0.len() == b.0.len() && a.0.iter().zip(&b.0).filter(|(x, y)| x != y).count() <= SAME_SCREEN_PX
}

/// After an action: let the machine finish typing and answering before
/// the next look (screen still for ~1 s; at most 8 s). Without vision
/// there is no screen to watch: one poll's wait for typing to land.
fn settle(sh: &Shared, cancel: &Arc<AtomicBool>) {
    if !sh.vision.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        return;
    }
    settle_on(|| {
        std::thread::sleep(Duration::from_millis(250));
        want_fresh(sh, cancel);
        latest(sh)
    }, same_screen, 4, 32);
}

/// Whether the screen moved since the last step's look: ground truth for
/// "still loading?" and "did that command do anything?", which the model
/// can't judge from one image.
pub(super) fn screen_change(prev: Option<&Frame>, now: &Frame) -> Option<String> {
    let p = prev?;
    Some(if same_screen(p, now) {
        "Screen: UNCHANGED since your last action (nothing new is shown).".into()
    } else {
        "Screen: changed since your last action.".into()
    })
}

/// Fold aged-out history into the running summary: a plain call to the
/// same model, no image, no schema.
fn summarize(url: &str, job: &Job, goal: &str, old: &str) -> Result<String, String> {
    const SYSTEM: &str = "You keep the notes of an agent operating an Apple IIgs. \
Rewrite the earlier summary plus the new steps into one concise summary (at most 200 words) \
of what matters for the goal: what has been learned (places, items, facts, errors), what worked \
and what did not, and the current situation. Plain text, no preamble.";
    let user = format!("Goal: {goal}\n\nEarlier summary and new steps:\n{old}");
    let body = request_body(&job.model, job.max_tokens, Some(SYSTEM), &user, None, None);
    let (mut content, mut reasoning) = (String::new(), String::new());
    stream(url, &job.api_key, &body, &job.cancel, &mut |c, r| { content.push_str(c); reasoning.push_str(r); })?;
    if content.trim().is_empty() { return Err("empty summary".into()); }
    Ok(content.trim().chars().take(2000).collect())
}

/// The machine's outside world over HTTP: the model through `stream`,
/// the card through the event and verdict channels, the screen through
/// the vision tap.
struct HttpEnv<'a> {
    url: &'a str,
    job: &'a Job,
    sh: &'a Shared,
    tx: &'a Out,
    results: &'a Receiver<(u8, u8, Vec<u8>)>,
    /// This run's training log, when the backend has a log directory.
    log: Option<super::trajectory::Recorder>,
}

impl Env for HttpEnv<'_> {
    fn cancelled(&self) -> bool { self.job.cancel.load(Ordering::Relaxed) }

    fn panel(&mut self, kind: crate::agent_panel::Kind, text: String) { note(self.sh, kind, text) }

    fn emit(&mut self, ev: Event) { self.tx.send(ev) }

    fn propose(&mut self, a: crate::slot::pythia::Action) -> Result<Verdict, String> {
        if self.cancelled() { return Err("cancelled".into()); }
        self.tx.send(Event::Propose(a));
        let cancel = &self.job.cancel;
        await_verdict(self.results, &|| cancel.load(Ordering::Relaxed), VERDICT_SLICES)
    }

    fn complete(&mut self, system: &str, user: &str, frame: Option<&Frame>, schema: &serde_json::Value) -> Result<(String, String), String> {
        let job = self.job;
        let body = add_reasoning(request_body(&job.model, job.max_tokens, Some(system), user, frame, Some(schema)), &job.reasoning);
        let (mut content, mut reasoning) = (String::new(), String::new());
        stream(self.url, &job.api_key, &body, &job.cancel, &mut |c, r| { content.push_str(c); reasoning.push_str(r); })?;
        Ok((content, reasoning))
    }

    fn summarize(&mut self, goal: &str, old: &str) -> Result<String, String> { summarize(self.url, self.job, goal, old) }

    fn settle(&mut self) { settle(self.sh, &self.job.cancel) }

    fn look(&mut self) -> (Option<Frame>, u8) {
        want_fresh(self.sh, &self.job.cancel);
        (latest(self.sh), self.sh.mode.load(Ordering::Relaxed))
    }

    fn busy(&self) -> bool { self.sh.busy.load(Ordering::Relaxed) }

    fn pause(&self) -> Option<super::Pause> { self.sh.pause.lock().unwrap().clone() }

    fn interjections(&mut self) -> Vec<String> { self.sh.said.drain() }

    fn taken_over(&self) -> bool { self.sh.take_over.wanted() }

    fn holding(&mut self, on: bool) { self.sh.take_over.hold(on) }

    fn trace(&mut self, t: super::machine::Trace) {
        if let Some(r) = self.log.as_mut() { r.record(&t); }
    }

    fn sleep(&mut self, d: Duration) {
        // In slices: KILL beats a long wait.
        let t = std::time::Instant::now();
        while t.elapsed() < d && !self.cancelled() { std::thread::sleep((d - t.elapsed()).min(Duration::from_millis(50))); }
    }
}

/// A verdict wait looks for a cancel or KILL once per slice: 60 s in all.
const VERDICT_SLICE: Duration = Duration::from_millis(20);
const VERDICT_SLICES: u32 = 3000;

/// Wait for the driver's verdict, in slices, so a cancel or KILL is seen at
/// the next look (one slice), never after the whole wait.
fn await_verdict(results: &Receiver<(u8, u8, Vec<u8>)>, cancelled: &dyn Fn() -> bool, slices: u32) -> Result<Verdict, String> {
    for _ in 0..slices {
        if let Ok(v) = results.recv_timeout(VERDICT_SLICE) { return Ok(v); }
        if cancelled() { return Err("cancelled".into()); }
    }
    Err("no verdict from the driver".into())
}

/// AGENT: look, decide one action, propose it, wait for the driver's
/// verdict, let the screen settle, repeat (`machine::Machine`). The model
/// only ever *proposes*: the card's deny set and the driver's allowlist
/// decide.
fn agent(url: &str, job: &Job, sh: &Shared, tx: &Out, results: &Receiver<(u8, u8, Vec<u8>)>) -> Result<(), String> {
    let cfg = Config {
        goal: job.prompt.clone(), context: job.context.clone(), max_steps: job.max_steps, max_tokens: job.max_tokens,
        line_mode: job.line_mode, dma: job.dma, revise: job.revise, notes: job.notes.clone(), user: job.user.clone(),
    };
    let target = if job.palimpsest { "palimpsest" } else if job.listing { "applesoft" } else { "keyboard" };
    let log = job.log_dir.as_deref().and_then(|dir| match super::trajectory::Recorder::create(dir, &job.model, target) {
        Ok(r) => { eprintln!("[pythia] training log: {}", r.path().display()); Some(r) }
        Err(e) => { eprintln!("[pythia] training log: can't create one in {}: {e}; this run isn't logged", dir.display()); None }
    });
    let mut env = HttpEnv { url, job, sh, tx, results, log };
    let mut m = Machine::new(cfg);
    let r = if job.palimpsest {
        m.run(&mut env, &mut super::palimpsest::Palimpsest::new(sh.vision.load(Ordering::Relaxed)))
    } else if job.listing {
        m.run(&mut env, &mut Applesoft::default())
    } else {
        m.run(&mut env, &mut Keyboard::default())
    };
    // The host prints and shows it: through model_text, as every line is (#33).
    let why = super::machine::model_text(&m.transitions.last().map(|t| t.why.clone()).unwrap_or_default());
    *sh.end.lock().unwrap() = Some(match m.state {
        State::Done => SessionEnd::Done(why),
        State::Interrupted => SessionEnd::Interrupted,
        _ => SessionEnd::Failed(why),
    });
    r
}

/// The frame as the display shows it: each scanline twice (4:3 aspect).
pub(super) fn frame_png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let doubled: Vec<u32> = px.chunks(w).flat_map(|row| row.iter().chain(row.iter()).copied().collect::<Vec<_>>()).collect();
    png(&doubled, w, 2 * h)
}

fn png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut wr = enc.write_header().expect("png header");
    wr.write_image_data(&rgb).expect("png data");
    drop(wr);
    out
}

pub(super) fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// The IIgs text screen is 7-bit: keep ASCII, turn anything else into '?'.
/// A chat answer for the guest's screen: printable ASCII and newlines;
/// a \r\n is one newline, and anything else is '?' (mailbox #34).
fn chat_bytes(s: &str) -> Vec<u8> {
    s.replace("\r\n", "\n").chars()
        .map(|c| if c == '\n' || (' '..='~').contains(&c) { c as u8 } else { b'?' }).collect()
}

pub(super) fn to_ascii(s: &str) -> Vec<u8> {
    s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect()
}

/// POST `body`, calling `on_delta(content, reasoning_content)` with each
/// streamed delta. A plain chat model sends only `content`; a reasoning
/// model also sends `reasoning_content`, which the agent loop records but
/// never acts on.
/// OpenRouter's reasoning control ({"reasoning":{"effort":...}}); other
/// servers ignore it. Empty = leave the model's default.
fn add_reasoning(body: String, effort: &str) -> String {
    if effort.is_empty() { return body; }
    let mut v: serde_json::Value = serde_json::from_str(&body).expect("own JSON");
    v["reasoning"] = serde_json::json!({ "effort": effort });
    v.to_string()
}

/// (https?, host, port, path to /chat/completions) from an API base URL.
fn split_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") { (true, r) }
        else if let Some(r) = url.strip_prefix("http://") { (false, r) }
        else { return Err(format!("unsupported URL {url:?}: use http:// or https://")) };
    let (hostport, base) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    let (host, port) = match hostport.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| format!("bad port in {url:?}"))?),
        None => (hostport, if tls { 443 } else { 80 }),
    };
    let path = format!("/{}/chat/completions", base.trim_matches('/')).replace("//", "/");
    Ok((tls, host.to_string(), port, path))
}

/// The HTTP request head; the bearer key only when there is one.
fn request_head(path: &str, host: &str, len: usize, key: &str) -> String {
    let auth = if key.is_empty() { String::new() } else { format!("Authorization: Bearer {key}\r\n") };
    format!("POST {path} HTTP/1.1\r\nHost: {host}\r\n{auth}Content-Type: application/json\r\n\
Accept: text/event-stream\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n")
}

trait Conn: Read + Write + Send {}
impl<T: Read + Write + Send> Conn for T {}

/// TCP, or TLS over it (rustls, Mozilla's roots) for https.
fn connect(tls: bool, host: &str, port: u16) -> Result<Box<dyn Conn>, String> {
    let sock = TcpStream::connect((host, port)).map_err(|e| format!("connect {host}:{port}: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_secs(300))).ok();
    if !tls { return Ok(Box::new(sock)); }
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| format!("{host}: {e}"))?;
    let conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    Ok(Box::new(rustls::StreamOwned::new(conn, sock)))
}

fn stream(url: &str, key: &str, body: &str, cancel: &AtomicBool, on_delta: &mut dyn FnMut(&str, &str)) -> Result<(), String> {
    let (tls, host, port, path) = split_url(url)?;
    let mut sock = connect(tls, &host, port)?;
    sock.write_all(request_head(&path, &host, body.len(), key).as_bytes()).map_err(|e| e.to_string())?;
    sock.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    sock.flush().map_err(|e| e.to_string())?;

    let mut r = BufReader::new(sock);
    let mut line = String::new();
    r.read_line(&mut line).map_err(|e| e.to_string())?;
    if !line.split_whitespace().nth(1).is_some_and(|c| c == "200") {
        // The server's explanation is in the body; keep a little of it.
        let mut rest = String::new();
        let _ = r.by_ref().take(4096).read_to_string(&mut rest);
        let why = rest.split("\r\n\r\n").nth(1).unwrap_or("").trim().chars().take(300).collect::<String>();
        return Err(format!("HTTP status: {} {why}", line.trim()));
    }
    let mut chunked = false;
    loop {
        line.clear();
        r.read_line(&mut line).map_err(|e| e.to_string())?;
        let h = line.trim();
        if h.is_empty() { break; }
        if h.to_ascii_lowercase().starts_with("transfer-encoding:") && h.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        }
    }
    let body: Box<dyn BufRead> = if chunked { Box::new(BufReader::new(Chunked { inner: r, left: 0, done: false })) } else { Box::new(r) };
    for l in body.lines() {
        if cancel.load(Ordering::Relaxed) { return Ok(()); }
        let l = l.map_err(|e| e.to_string())?;
        let Some(data) = l.strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" { break; }
        let v: serde_json::Value = serde_json::from_str(data).map_err(|e| format!("bad SSE JSON: {e}"))?;
        let d = &v["choices"][0]["delta"];
        let (c, r) = (d["content"].as_str().unwrap_or(""), d["reasoning_content"].as_str().unwrap_or(""));
        if !c.is_empty() || !r.is_empty() { on_delta(c, r); }
    }
    Ok(())
}

/// HTTP/1.1 chunked transfer decoding.
struct Chunked<R: BufRead> {
    inner: R,
    left: usize,
    done: bool,
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done { return Ok(0); }
        if self.left == 0 {
            let mut size = String::new();
            self.inner.read_line(&mut size)?;
            if size.trim().is_empty() {
                // CRLF closing the previous chunk.
                size.clear();
                self.inner.read_line(&mut size)?;
            }
            let hex = size.trim().split(';').next().unwrap_or("");
            self.left = usize::from_str_radix(hex, 16)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad chunk size"))?;
            if self.left == 0 {
                self.done = true;
                return Ok(0);
            }
        }
        let want = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..want])?;
        self.left -= n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn nothing_reaches_the_panel_or_the_terminal_with_a_raw_escape() {
        // Mailbox #33: note() is where every Http line to the panel and
        // stderr passes (a server's error text too).
        let h = Http::new("http://localhost:1", "m");
        note(&h.shared, crate::agent_panel::Kind::Problem, "failed: \x1b[2J\u{2028}x");
        let (_, t) = h.shared.log.lock().unwrap().pop_back().unwrap();
        assert!(!t.contains('\x1b') && !t.contains('\u{2028}'), "{t:?}");
        assert!(t.contains(r"\x1B[2J"), "{t:?}");
    }

    #[test]
    fn the_take_over_switch_is_the_hosts_and_a_reset_clears_it() {
        // Design P7 (3).
        let mut h = Http::new("http://localhost:1", "m");
        let switch = h.take_over();
        assert!(!switch.held());
        switch.set(true);
        assert!(h.shared.take_over.wanted());
        h.shared.take_over.hold(true);
        assert!(switch.held(), "the host sees the machine holding");
        h.reset();
        assert!(!switch.wanted() && !switch.held(), "a reset ends the take-over with the session");
    }

    #[test]
    fn interjections_are_drained_once_and_none_cross_a_reset() {
        // Design P7 (1); nothing from before a reset reaches the next session (#51).
        let mut h = Http::new("http://localhost:1", "m");
        let said = h.interjections();
        said.push("look at line 3");
        said.push("then stop");
        assert_eq!(h.shared.said.drain(), ["look at line 3", "then stop"]);
        assert!(h.shared.said.drain().is_empty(), "once");
        said.push("stale");
        h.reset();
        assert!(h.shared.said.drain().is_empty(), "a reset drops it");
    }
    #[test]
    fn input_is_a_list_of_lines() {
        // One string made the model invent a separator ("10 ... | 20 ...").
        let s = action_schema_for(false, true);
        assert_eq!(s["properties"]["input"]["type"], "array");
        assert_eq!(s["properties"]["input"]["items"]["type"], "string");
        let p = |d: &str, i: serde_json::Value| parse(&serde_json::json!({"screen":"s","thought":"t","do":d,"input":i}).to_string(), true);
        assert_eq!(p("type", serde_json::json!(["10 PRINT 1", "RUN"])), Ok(Step::Keys(b"10 PRINT 1\rRUN\r".to_vec())));
        assert_eq!(p("key", serde_json::json!(["RETURN"])), Ok(Step::Keys(vec![0x0D])));
        assert_eq!(p("wait", serde_json::json!(["5"])), Ok(Step::Wait(5)));
        assert_eq!(p("done", serde_json::json!(["It runs", "and draws."])), Ok(Step::Done("It runs and draws.".into())));
        assert_eq!(p("note", serde_json::json!(["Layout:", "code at $6000"])), Ok(Step::Note("Layout:\ncode at $6000".into())));
        assert!(p("type", serde_json::json!([])).is_err());
    }

    #[test]
    fn in_applesoft_a_pipe_before_a_line_number_separates_lines() {
        let job_line = |c: &str| parse_with(c, true, true);
        let c = serde_json::json!({"screen":"s","thought":"t","do":"type","input":["10 PRINT 1 | 20 GOTO 10 | RUN"]}).to_string();
        assert_eq!(job_line(&c), Ok(Step::Keys(b"10 PRINT 1\r20 GOTO 10\rRUN\r".to_vec())));
        // Elsewhere a pipe is just a character.
        assert_eq!(parse_with(&c, true, false), Ok(Step::Keys(b"10 PRINT 1 | 20 GOTO 10 | RUN\r".to_vec())));
    }

    #[test]
    fn the_agent_may_revise_its_goal_when_allowed() {
        let kinds = |revise| action_schema_with(false, true, revise)["properties"]["do"]["enum"].clone();
        assert_eq!(kinds(true), serde_json::json!(["type", "key", "wait", "note", "patch", "revise", "done"]));
        assert!(!kinds(false).as_array().unwrap().contains(&serde_json::json!("revise")));
        let p = |i: serde_json::Value| parse(&serde_json::json!({"screen":"s","thought":"t","do":"revise","input":i}).to_string(), true);
        assert_eq!(p(serde_json::json!(["Get the lamp", "before the cellar."])), Ok(Step::Revise("Get the lamp before the cellar.".into())));
        assert!(p(serde_json::json!([" "])).is_err());
    }

    #[test]
    fn a_revised_goal_is_shown_beside_the_users_own() {
        assert_eq!(goal_section("Win", "Win"), "GOAL: Win\n\n");
        let g = goal_section("Win", "Find the key first");
        assert!(g.starts_with("GOAL (as you revised it): Find the key first\n"));
        assert!(g.contains("ORIGINAL GOAL (the user's, which you answer to): Win"));
    }

    #[test]
    fn note_is_an_action_in_every_mode() {
        for (dma, line) in [(false, false), (false, true), (true, true)] {
            let kinds = action_schema_for(dma, line)["properties"]["do"]["enum"].clone();
            assert!(kinds.as_array().unwrap().contains(&serde_json::json!("note")));
        }
        let p = |d: &str, i: &str| parse(&serde_json::json!({"screen":"s","thought":"t","do":d,"input":i}).to_string(), true);
        assert_eq!(p("note", "Code at $6000."), Ok(Step::Note("Code at $6000.".into())));
        assert_eq!(p("patch", "@@\n-a\n+b"), Ok(Step::Patch("@@\n-a\n+b".into())));
        assert!(action_schema_for(false, true)["properties"]["do"]["enum"].as_array().unwrap().contains(&serde_json::json!("patch")));
        assert!(p("note", " ").is_err());
    }

    #[test]
    fn a_reasoning_effort_is_sent_when_set() {
        let body = request_body("m", 1, None, "u", None, None);
        let v: serde_json::Value = serde_json::from_str(&add_reasoning(body.clone(), "high")).unwrap();
        assert_eq!(v["reasoning"]["effort"], "high");
        assert_eq!(add_reasoning(body.clone(), ""), body, "unset: unchanged");
    }

    #[test]
    fn the_reply_is_four_flat_fields_with_no_unions() {
        // Some providers mis-decode anyOf: the thought said "press RETURN",
        // the action came out done "x" (first variant or last, either way).
        let s = action_schema_for(false, true);
        let keys: Vec<&String> = s["properties"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["screen", "thought", "do", "input"], "read, think, choose, then the one payload");
        assert_eq!(s["required"], serde_json::json!(["screen", "thought", "do", "input"]));
        assert!(!s.to_string().contains("anyOf"));
        assert_eq!(s["properties"]["do"]["enum"], serde_json::json!(["type", "key", "wait", "note", "patch", "done"]));
        assert_eq!(action_schema_for(false, false)["properties"]["do"]["enum"], serde_json::json!(["type", "key", "note", "patch", "done"]));
        assert_eq!(action_schema_for(true, true)["properties"]["do"]["enum"], serde_json::json!(["type", "key", "peek", "poke", "wait", "note", "patch", "done"]));
        assert_eq!(s["properties"]["screen"]["maxLength"], 400);
        assert_eq!(s["properties"]["thought"]["maxLength"], 400);
        assert_eq!(s["properties"]["input"]["items"]["maxLength"], 239, "a line, at Applesoft's own limit");
    }

    #[test]
    fn input_means_one_thing_per_kind() {
        let p = |d: &str, i: &str| parse(&serde_json::json!({"screen":"s","thought":"t","do":d,"input":i}).to_string(), true);
        assert_eq!(p("type", "EXAMINE TREE"), Ok(Step::Keys(b"EXAMINE TREE\r".to_vec())));
        assert_eq!(p("type", "10 HGR\n20 GOTO 10\nRUN"), Ok(Step::Keys(b"10 HGR\r20 GOTO 10\rRUN\r".to_vec())), "one line per line");
        assert!(p("type", "").is_err(), "nothing to type");
        assert_eq!(p("key", "RETURN"), Ok(Step::Keys(vec![0x0D])));
        assert_eq!(p("key", "y"), Ok(Step::Keys(vec![b'y'])));
        assert!(p("key", "RUN").is_err(), "a word is not a key");
        assert_eq!(p("wait", "12"), Ok(Step::Wait(12)));
        assert_eq!(p("wait", "a while"), Ok(Step::Wait(2)));
        assert_eq!(p("done", "Reached the village inn."), Ok(Step::Done("Reached the village inn.".into())));
        assert!(p("done", "x").is_err() && p("done", "Placeholder").is_err() && p("done", "").is_err());
        // Lengths are hex, like every number on this machine ("60" = 96 bytes).
        assert_eq!(p("peek", "$0400 40"), Ok(Step::Peek(0x400, 0x40)));
        assert_eq!(p("peek", "$006040 60"), Ok(Step::Peek(0x6040, 0x60)));
        assert_eq!(p("peek", "$2000 $F0"), Ok(Step::Peek(0x2000, 0xF0)));
        assert!(p("peek", "$2000 100").is_err(), "over F0 (240)");
        assert_eq!(p("poke", "$2000 FF 7F 00"), Ok(Step::Poke(0x2000, vec![0xFF, 0x7F, 0])));
        assert!(p("teleport", "x").is_err());
        // Older shapes still parse (other servers, older replies).
        assert_eq!(parse(r#"{"action":{"do":"type","lines":["LOOK"]}}"#, true), Ok(Step::Keys(b"LOOK\r".to_vec())));
        assert_eq!(parse(r#"{"action":"type","lines":["LOOK"]}"#, true), Ok(Step::Keys(b"LOOK\r".to_vec())));
    }

    #[test]
    fn nested_actions_parse_and_flat_ones_still_do() {
        let p = |c: &str| parse(c, true);
        assert_eq!(p(r#"{"screen":"s","thought":"t","action":{"do":"type","lines":["EXAMINE TREE"]}}"#), Ok(Step::Keys(b"EXAMINE TREE\r".to_vec())));
        assert_eq!(p(r#"{"screen":"s","thought":"t","action":{"do":"key","key":"RETURN"}}"#), Ok(Step::Keys(vec![0x0D])));
        assert_eq!(p(r#"{"screen":"s","thought":"t","action":{"do":"wait","seconds":12}}"#), Ok(Step::Wait(12)));
        assert_eq!(p(r#"{"screen":"s","thought":"t","action":{"do":"done","answer":"All done."}}"#), Ok(Step::Done("All done.".into())));
        assert_eq!(parse(r#"{"screen":"s","thought":"t","action":{"do":"peek","addr":"$0400","len":2}}"#, true), Ok(Step::Peek(0x400, 2)));
        assert_eq!(p(r#"{"action":"type","lines":["LOOK"]}"#), Ok(Step::Keys(b"LOOK\r".to_vec())), "flat still accepted");
    }

    #[test]
    fn agent_requests_use_a_strict_json_schema() {
        let body: serde_json::Value = serde_json::from_str(&request_body("m", 100, Some("sys"), "u", None, Some(&action_schema(false)))).unwrap();
        let rf = &body["response_format"];
        assert_eq!(rf["type"], "json_schema");
        assert_eq!(rf["json_schema"]["strict"], true);
        let plain: serde_json::Value = serde_json::from_str(&request_body("m", 100, None, "u", None, None)).unwrap();
        assert!(plain.get("response_format").is_none(), "plain GENERATE stays unconstrained");
        // OpenRouter: only providers that enforce the schema. Some accept
        // response_format but don't constrain, and the model invents a
        // reply ("done: Placeholder"). LM Studio ignores the field.
        assert_eq!(body["provider"]["require_parameters"], true);
        assert!(plain.get("provider").is_none());
    }

    #[test]
    fn a_type_with_nothing_to_type_is_an_invalid_reply() {
        assert!(parse(r#"{"action":"type"}"#, true).is_err());
        assert!(parse(r#"{"action":"type","lines":null,"text":null}"#, true).is_err());
        assert!(parse(r#"{"action":"type","lines":[]}"#, true).is_err());
        assert_eq!(parse(r#"{"action":"type","lines":[""]}"#, true), Ok(Step::Keys(vec![0x0D])), "an explicit empty line is a RETURN");
    }

    #[test]
    fn the_request_head_carries_the_key_only_when_there_is_one() {
        let h = request_head("/v1/chat/completions", "openrouter.ai", 42, "sk-secret");
        assert!(h.starts_with("POST /v1/chat/completions HTTP/1.1\r\nHost: openrouter.ai\r\n"));
        assert!(h.contains("Authorization: Bearer sk-secret\r\n"));
        assert!(h.ends_with("Content-Length: 42\r\nConnection: close\r\n\r\n"));
        assert!(!request_head("/x", "h", 1, "").contains("Authorization"));
    }

    #[test]
    fn urls_split_into_scheme_host_port_and_path() {
        assert_eq!(split_url("https://openrouter.ai/api/v1").unwrap(), (true, "openrouter.ai".into(), 443, "/api/v1/chat/completions".into()));
        assert_eq!(split_url("http://100.1.2.3:1234/v1").unwrap(), (false, "100.1.2.3".into(), 1234, "/v1/chat/completions".into()));
        assert!(split_url("ftp://x").is_err());
    }

    #[test]
    fn the_system_prompt_is_one_core_plus_what_this_run_offers() {
        let job = |listing, line_mode, dma, notes: &str| Job {
            model: "m".into(), max_tokens: 1, max_steps: 1, listing, line_mode, dma, notes: notes.into(), api_key: String::new(), reasoning: String::new(),
            prompt: String::new(), context: String::new(), agent: true, revise: false, palimpsest: false, user: String::new(), log_dir: None, cancel: Arc::default(), generation: 1,
        };
        let plain = system_prompt(&job(false, true, false, ""));
        assert!(!plain.contains("do \"revise\""), "revision is opt-in");
        let revising = system_prompt(&Job { revise: true, ..job(false, true, false, "") });
        assert!(revising.contains("do \"revise\""));
        assert!(plain.starts_with("You operate an Apple IIgs computer. Each turn you are presented with:"));
        assert!(plain.contains("SCREEN:") && plain.contains("TEXT PAGE:") && plain.contains("HISTORY:"));
        assert!(!plain.contains("MACHINE STATE") && !plain.contains("Applesoft") && !plain.contains("peek"));
        let game = system_prompt(&job(false, true, false, "Infocom parser."));
        assert!(game.ends_with("Notes for this program:\nInfocom parser."));
        // Persist, with an accurate account of its reach.
        assert!(plain.contains("Do not stop until the goal is reached"));
        assert!(plain.contains("cannot reset or restart the machine"));
        assert!(plain.contains("Your only reach into the machine is the keyboard."));
        assert!(system_prompt(&job(false, true, true, "")).contains("Your only reach into the machine is the keyboard and memory"));
        let basic = system_prompt(&job(true, true, true, ""));
        assert!(basic.contains("MACHINE STATE") && basic.contains("Applesoft BASIC notes") && basic.contains("peek"));
    }

    #[test]
    fn eighty_columns_interleave_aux_even_and_main_odd() {
        let (mut main, mut aux) = (vec![0xA0u8; 0x400], vec![0xA0u8; 0x400]);
        aux[0] = 0xC8; main[0] = 0xC9; aux[1] = 0xA1 | 0x80; // "HI!" at row 0
        assert_eq!(text_rows(&main, Some(&aux), false)[0], "HI!");
        assert_eq!(text_rows(&main, None, false)[0], "I");
        assert_eq!(display_name(vmode::TEXT | vmode::COL80), "80-column text");
        assert_eq!(display_name(vmode::HIRES | vmode::MIXED), "hi-res graphics with 4 lines of text below");
        assert_eq!(display_name(vmode::SHR | vmode::TEXT), "super hi-res graphics");
    }

    #[test]
    fn a_frame_that_could_not_be_stored_is_still_wanted() {
        // Clearing `want` without storing the frame handed the model the
        // previous screen as if it were new.
        let mut h = Http::new("http://127.0.0.1:9/v1", "m").with_vision();
        h.shared.want.store(true, Ordering::Relaxed);
        let lock = h.shared.latest.clone();
        let guard = lock.lock().unwrap();
        h.frame(&[1, 2, 3], 3, 1);
        assert!(h.shared.want.load(Ordering::Relaxed), "still wanted: nothing was stored");
        drop(guard);
        h.frame(&[1, 2, 3], 3, 1);
        assert!(!h.shared.want.load(Ordering::Relaxed));
        assert_eq!(h.shared.latest.lock().unwrap().as_ref().unwrap().0, vec![1, 2, 3]);
    }

    #[test]
    fn mouse_actions_parse_as_points_in_the_screenshot() {
        let p = |d: &str, i: serde_json::Value| parse(&serde_json::json!({"screen":"s","thought":"t","do":d,"input":i}).to_string(), true);
        assert_eq!(p("click", serde_json::json!(["120 80"])), Ok(Step::Pointer(Pointer::Click(120, 80))));
        assert_eq!(p("double", serde_json::json!(["(120, 80)"])), Ok(Step::Pointer(Pointer::Double(120, 80))), "any separators");
        assert_eq!(p("move", serde_json::json!(["671", "431"])), Ok(Step::Pointer(Pointer::Move(671, 431))), "split across lines");
        assert_eq!(p("drag", serde_json::json!(["40 40 300 400"])), Ok(Step::Pointer(Pointer::Drag(40, 40, 300, 400))));
        assert_eq!(p("down", serde_json::json!([])), Ok(Step::Pointer(Pointer::Down(None))));
        assert_eq!(p("up", serde_json::json!(["50 60"])), Ok(Step::Pointer(Pointer::Up(Some((50, 60))))));
        assert!(p("click", serde_json::json!(["672 100"])).is_err(), "in the border");
        assert!(p("click", serde_json::json!(["100 432"])).is_err());
        assert!(p("drag", serde_json::json!(["40 40 300 450"])).is_err(), "either end");
        assert!(p("click", serde_json::json!(["the trash"])).is_err());
        assert!(p("drag", serde_json::json!(["1 2 3"])).is_err());
    }

    #[test]
    fn a_point_in_the_border_is_refused_with_the_pictures_bounds() {
        // The screenshot has a border; the guest's pointer can't go there,
        // and a click there landed silently on the picture's edge (#44).
        let e = parse(&serde_json::json!({"screen":"s","thought":"t","do":"click","input":["5 5"]}).to_string(), true).unwrap_err();
        assert!(e.contains("outside the picture, which spans x 32-671, y 32-431"), "{e}");
        assert!(system_prompt_for(false, true, false, false, "", true).contains("x 32-671, y 32-431"), "the prompt says so");
    }

    #[test]
    fn the_mouse_is_offered_only_where_asked() {
        let kinds = |mouse| action_schema_mouse(false, true, false, mouse)["properties"]["do"]["enum"].clone();
        assert_eq!(kinds(true), serde_json::json!(["type", "key", "move", "click", "double", "drag", "down", "up", "wait", "note", "patch", "done"]));
        assert_eq!(kinds(false), action_schema_with(false, true, false)["properties"]["do"]["enum"]);
        let with = system_prompt_for(false, true, false, false, "", true);
        let without = system_prompt_for(false, true, false, false, "", false);
        assert!(without.contains("use the mouse, or change disks"), "{without}");
        assert!(!with.contains("use the mouse"), "{with}");
        assert!(with.contains("do \"click\"") && with.contains("do \"double\"") && with.contains("do \"drag\""));
        assert!(with.contains("704 x 464"), "the coordinates are the screenshot's");
        assert!(with.contains("Your only reach into the machine is the keyboard and the mouse."), "{with}");
        assert!(with.contains("held"), "menus open while the button is held");
    }

    #[test]
    fn without_vision_settling_is_a_short_fixed_wait() {
        // With no frame to compare, settle_on never saw two alike and ran
        // to its cap: 32 x 250 ms, 8 s a step.
        let sh = Shared { vision: Arc::default(), latest: Arc::default(), want: Arc::default(), log: Arc::default(), mode: Arc::default(), end: Arc::default(), busy: Arc::default(), pause: Arc::default(), said: Interjections::default(), take_over: TakeOver::default() };
        let t = std::time::Instant::now();
        settle(&sh, &Arc::default());
        assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
    }

    #[test]
    fn settling_waits_for_the_screen_to_hold_still() {
        // Typing echoes, then the game thinks (disk), then answers: look
        // only once the picture has held still for `stable` polls.
        let seq = [1u64, 2, 3, 3, 4, 5, 5, 5, 5, 9];
        let mut it = seq.iter().copied();
        let polls = settle_on(|| it.next(), |a, b| a == b, 3, 20);
        assert_eq!(polls, 8, "stopped once 5 was seen 3 polls running");
        let mut busy = (0u64..).map(Some);
        assert_eq!(settle_on(|| busy.next().flatten(), |a, b| a == b, 3, 20), 20, "an animation gives up at the cap");
    }

    #[test]
    fn the_model_is_told_whether_the_screen_changed() {
        let a = (vec![1u32, 2, 3], 3, 1);
        let b = (vec![1u32, 2, 4], 3, 1);
        assert_eq!(screen_change(None, &a), None, "nothing to compare on the first look");
        assert!(screen_change(Some(&a), &a).unwrap().contains("UNCHANGED"));
        assert!(screen_change(Some(&a), &b).unwrap().contains("UNCHANGED"), "one pixel (a cursor) is not a change");
        let big = (vec![0u32; 1000], 1000, 1);
        let moved = (vec![1u32; 1000], 1000, 1);
        assert!(screen_change(Some(&big), &moved).unwrap().contains("changed since"));
    }

    #[test]
    fn the_model_sees_the_frame_at_display_aspect_with_scanlines_doubled() {
        // One framebuffer row per scanline; sent as-is the picture is half
        // height (a square drawn in hi-res arrives as a flat rectangle).
        let (w, h) = (4, 2);
        let px = vec![0xFF0000, 0, 0, 0, 0, 0, 0, 0x0000FF];
        let img = frame_png(&px, w, h);
        let dims = (u32::from_be_bytes(img[16..20].try_into().unwrap()), u32::from_be_bytes(img[20..24].try_into().unwrap()));
        assert_eq!(dims, (4, 4));
        let mut r = png::Decoder::new(std::io::Cursor::new(img)).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut buf).unwrap();
        assert_eq!(&buf[0..3], &[0xFF, 0, 0]);
        assert_eq!(&buf[12..15], &[0xFF, 0, 0], "row 0 doubled");
        assert_eq!(&buf[45..48], &[0, 0, 0xFF], "last row doubled");
    }

    #[test]
    fn in_line_mode_every_typed_line_ends_with_return() {
        let p = |c: &str| parse(c, true);
        assert_eq!(p(r#"{"action":"type","lines":["10 HGR","20 GOTO 10","RUN"]}"#),
            Ok(Step::Keys(b"10 HGR\r20 GOTO 10\rRUN\r".to_vec())));
        assert_eq!(p(r#"{"action":"type","text":"RUN"}"#), Ok(Step::Keys(b"RUN\r".to_vec())), "a missing final RETURN is added");
        assert_eq!(p(r#"{"action":"type","text":"LIST\n"}"#), Ok(Step::Keys(b"LIST\r".to_vec())), "not doubled");
        assert_eq!(p(r#"{"action":"type","text":"CTRL-C"}"#), Ok(Step::Keys(vec![0x03])), "a key name is the key");
        assert_eq!(p(r#"{"action":"type","text":"RETURN"}"#), Ok(Step::Keys(vec![0x0D])));
        assert_eq!(parse(r#"{"action":"type","text":"Y"}"#, false), Ok(Step::Keys(b"Y".to_vec())), "raw mode types exactly");
    }

    #[test]
    fn peek_and_poke_parse_hex_addresses_and_bytes() {
        assert_eq!(parse_step(r#"{"action":"peek","addr":"$0400","len":8}"#), Ok(Step::Peek(0x0400, 8)));
        assert_eq!(parse_step(r#"{"action":"peek","addr":"E1:2000","len":4}"#), Ok(Step::Peek(0xE1_2000, 4)));
        assert_eq!(parse_step(r#"{"action":"poke","addr":"0x2000","bytes":"FF 7f,00"}"#), Ok(Step::Poke(0x2000, vec![0xFF, 0x7F, 0])));
        assert!(parse_step(r#"{"action":"poke","addr":"2000","bytes":"GG"}"#).is_err());
        assert!(parse_step(r#"{"action":"peek","addr":"2000","len":0}"#).is_err());
    }

    #[test]
    fn chunked_decoding_joins_chunks() {
        let raw = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let mut s = String::new();
        Chunked { inner: &raw[..], left: 0, done: false }.read_to_string(&mut s).unwrap();
        assert_eq!(s, "hello world");
    }

    #[test]
    fn agent_actions_parse_from_model_replies() {
        assert_eq!(parse_step(r#"{"action":"key","key":"I"}"#), Ok(Step::Keys(vec![b'I'])));
        assert_eq!(parse_step(r#"Pressing return. {"action":"key","key":"return"}"#), Ok(Step::Keys(vec![0x0D])));
        assert_eq!(parse_step(r#"{"action":"type","text":"I\n"}"#), Ok(Step::Keys(vec![b'I', 0x0D])));
        assert_eq!(parse_step(r#"{"action":"done","answer":"it is ok"}"#), Ok(Step::Done("it is ok".into())));
        assert!(parse_step(r#"{"action":"run","code":"..."}"#).is_err(), "outside the vocabulary");
        assert!(parse_step("no json").is_err());
    }

    #[test]
    fn structured_answer_may_arrive_in_reasoning_content() {
        // LM Studio routes constrained output for some models into reasoning_content.
        assert_eq!(answer_text("", r#"{"thought":"t","action":"key","key":"I"}"#), r#"{"thought":"t","action":"key","key":"I"}"#);
        assert_eq!(answer_text("{}", "thinking"), "{}");
        assert_eq!(parse_step(r#"{"thought":"press I","action":"key","key":"I"}"#), Ok(Step::Keys(vec![b'I'])));
        assert_eq!(thought_of(r#"{"thought":"press I","action":"key","key":"I"}"#).as_deref(), Some("press I"));
    }

    #[test]
    fn an_invalid_reply_is_fed_back_not_fatal() {
        assert_eq!(retry_note("unknown key \"RUN\""),
            "your last reply was invalid (unknown key \"RUN\"); reply with one valid action");
    }

    #[test]
    fn literal_backslash_n_in_typed_text_is_return() {
        assert_eq!(parse_step(r#"{"thought":"t","action":"type","text":"GR\\n"}"#), Ok(Step::Keys(b"GR\r".to_vec())));
    }

    #[test]
    fn first_json_object_wins_over_trailing_text() {
        // Models sometimes add a second action or prose after the object.
        assert_eq!(parse_step(r#"{"action":"key","key":"I"} {"action":"key","key":"J"}"#), Ok(Step::Keys(vec![b'I'])));
        assert_eq!(parse_step("{\"action\":\"type\",\"text\":\"RUN\\n\"}\nThat runs it."), Ok(Step::Keys(b"RUN\r".to_vec())));
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(i.as_bytes()), o);
        }
    }

    #[test]
    fn a_chat_answer_reaches_the_guest_as_printable_ascii_and_newlines() {
        // Mailbox #34 (cosmetic: it reaches only the guest's screen).
        assert_eq!(chat_bytes("a\x1b[2J\u{2028}b\r\nc\n"), b"a?[2J?b\nc\n");
    }

    #[test]
    fn non_ascii_becomes_question_marks() {
        assert_eq!(to_ascii("caf\u{e9} ok"), b"caf? ok");
    }

    #[test]
    fn kill_while_awaiting_a_verdict_is_seen_within_one_poll() {
        let job = Job {
            model: "m".into(), max_tokens: 1, max_steps: 1, listing: false, line_mode: false, dma: false, notes: String::new(), api_key: String::new(),
            reasoning: String::new(), prompt: String::new(), context: String::new(), agent: true, revise: false, palimpsest: false, user: String::new(), log_dir: None, cancel: Arc::default(), generation: 1,
        };
        let sh = Shared { vision: Arc::default(), latest: Arc::default(), want: Arc::default(), log: Arc::default(), mode: Arc::default(), end: Arc::default(), busy: Arc::default(), pause: Arc::default(), said: Interjections::default(), take_over: TakeOver::default() };
        let (tx, events) = channel();
        let tx = Out { tx, generation: 1 };
        let (_verdicts, results) = channel();
        let mut env = HttpEnv { url: "http://127.0.0.1:9/v1", job: &job, sh: &sh, tx: &tx, results: &results, log: None };
        let cancel = job.cancel.clone();
        let killer = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(100)); cancel.store(true, Ordering::Relaxed); });
        let t = std::time::Instant::now();
        assert_eq!(env.propose(crate::slot::pythia::Action::KeyInject(b'A')), Err("cancelled".into()));
        killer.join().unwrap();
        // Only "not the 60 s wait" by the clock (it once failed a 170 ms
        // bound under load, mailbox #66); within one poll is counted in
        // a_verdict_wait_sees_a_cancel_at_the_next_poll.
        assert!(t.elapsed() < Duration::from_secs(5), "not the 60 s verdict wait: {:?}", t.elapsed());
        assert_eq!(env.propose(crate::slot::pythia::Action::KeyInject(b'B')), Err("cancelled".into()));
        assert_eq!(events.try_iter().count(), 1, "nothing proposed once cancelled");
    }

    #[test]
    fn a_verdict_wait_sees_a_cancel_at_the_next_poll() {
        // Counted, not timed (mailbox #66): cancel turns true at the 4th
        // look, and the wait ends at that look, not a slice later.
        let (_verdicts, results) = channel::<(u8, u8, Vec<u8>)>();
        let polls = std::cell::Cell::new(0);
        let cancelled = || { polls.set(polls.get() + 1); polls.get() >= 4 };
        assert_eq!(await_verdict(&results, &cancelled, 10), Err("cancelled".into()));
        assert_eq!(polls.get(), 4);
        // A verdict waiting is taken before cancel is looked at.
        let (verdicts, results) = channel();
        verdicts.send((0, 0, vec![])).unwrap();
        assert_eq!(await_verdict(&results, &|| true, 3000), Ok((0, 0, vec![])));
        // And the wait has an end.
        let (_verdicts, results) = channel::<(u8, u8, Vec<u8>)>();
        assert_eq!(await_verdict(&results, &|| false, 2), Err("no verdict from the driver".into()));
    }

    #[test]
    fn unreachable_server_is_an_error_event_not_a_hang() {
        let mut h = Http::new("http://127.0.0.1:1/v1", "m");
        h.submit(Request::Generate);
        let t = std::time::Instant::now();
        loop {
            if let Some(e) = h.poll() {
                assert!(matches!(e, Event::Error(_)), "{e:?}");
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

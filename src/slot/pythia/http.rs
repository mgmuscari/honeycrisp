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

/// Room for a reasoning model's thinking before the answer.
pub const MAX_TOKENS: u32 = 2000;

/// A display frame: pixels 0x00RRGGBB, width, height.
type Frame = (Vec<u32>, usize, usize);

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
    cancel: Arc<AtomicBool>,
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
}

/// Print an agent event, and log it for the side panel.
fn note(sh: &Shared, kind: crate::agent_panel::Kind, text: impl Into<String>) {
    let text = text.into();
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
    /// The display mode of the next frame, kept with it once stored.
    next_mode: u8,
    /// Work for the network thread.
    jobs: Sender<Job>,
    /// Driver verdicts on proposals, for the agent loop.
    results: Sender<(u8, u8, Vec<u8>)>,
    shared: Shared,
    rx: Receiver<Event>,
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
        let shared = Shared { vision: Arc::default(), latest: Arc::default(), want: Arc::default(), log: Arc::default(), mode: Arc::default() };
        let worker_shared = shared.clone();
        // One long-lived worker: GENERATE on the emulation thread is just a
        // channel send (spawning a thread there can be preempted for >1 ms).
        std::thread::spawn(move || {
            for job in job_rx {
                let r = if job.agent {
                    while result_rx.try_recv().is_ok() {}
                    agent(&url, &job, &worker_shared, &tx, &result_rx)
                } else {
                    chat(&url, &job, &worker_shared, &tx)
                };
                if let Err(e) = r {
                    if !job.cancel.load(Ordering::Relaxed) {
                        let _ = tx.send(Event::Error(e.into_bytes()));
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
            next_mode: 0,
            jobs,
            results,
            shared,
            rx,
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

    /// Cap on agent-loop steps before it gives up.
    pub fn with_max_steps(mut self, n: usize) -> Self {
        self.max_steps = n;
        self
    }

    fn start(&mut self, agent: bool) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let prompt = String::from_utf8_lossy(&std::mem::take(&mut self.prompt)).into_owned();
        let context = String::from_utf8_lossy(&std::mem::take(&mut self.context)).into_owned();
        let _ = self.jobs.send(Job { model: self.model.clone(), max_tokens: self.max_tokens, max_steps: self.max_steps, listing: self.listing, line_mode: self.line_mode || self.listing, dma: self.dma, notes: self.notes.clone(), api_key: self.api_key.clone(), reasoning: self.reasoning.clone(), prompt, context, agent, revise: self.revise, cancel: self.cancel.clone() });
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
        self.rx.try_recv().ok()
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

/// History line telling the model its last reply couldn't be used.
fn retry_note(err: &str) -> String {
    format!("your last reply was invalid ({err}); reply with one valid action")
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

fn action_schema_with(dma: bool, line_mode: bool, revise: bool) -> serde_json::Value {
    // Four flat fields, all required, no unions: some providers mis-decode
    // anyOf (the thought said "press RETURN", the action came out done "x"),
    // and with many optional fields the model typed its screen description.
    // `input` means one thing per `do` (see `parse`).
    let mut kinds = vec!["type", "key"];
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
fn answer_text<'a>(content: &'a str, reasoning: &'a str) -> &'a str {
    if content.trim().is_empty() { reasoning } else { content }
}

/// The `thought` field of a structured reply, if any.
fn thought_of(reply: &str) -> Option<String> {
    let a = reply.find('{')?;
    let v: serde_json::Value = serde_json::Deserializer::from_str(&reply[a..]).into_iter().next()?.ok()?;
    v["thought"].as_str().map(str::to_string)
}

fn latest(sh: &Shared) -> Option<Frame> {
    if !sh.vision.load(Ordering::Relaxed) { return None; }
    sh.latest.lock().ok()?.clone()
}

/// GENERATE: stream the answer back as TOKENS.
fn chat(url: &str, job: &Job, sh: &Shared, tx: &Sender<Event>) -> Result<(), String> {
    want_fresh(sh, &job.cancel);
    let user = if job.context.is_empty() { job.prompt.clone() } else { format!("{}\n{}", job.context, job.prompt) };
    let body = request_body(&job.model, job.max_tokens, None, &user, latest(sh).as_ref(), None);
    stream(url, &job.api_key, &body, &job.cancel, &mut |c, _r| { let _ = tx.send(Event::Tokens { text: to_ascii(c), last: false }); })?;
    if !job.cancel.load(Ordering::Relaxed) {
        let _ = tx.send(Event::Tokens { text: Vec::new(), last: true });
    }
    Ok(())
}

/// The system prompt, from what this run offers: the same core for any
/// program; Applesoft, DMA and per-program notes added as given.
fn system_prompt(job: &Job) -> String {
    let mut p = String::from("You operate an Apple IIgs computer. Each turn you are presented with:\n\
- SCREEN: one screenshot of the Apple IIgs display as it is now (the attached image), its display mode, \
and whether it changed since your last action.\n\
- TEXT PAGE: when the display shows text, the exact characters on the screen, read from memory. \
Trust it over your reading of the image for any text; use the image for graphics.\n");
    if job.listing {
        p.push_str("- MACHINE STATE: whether Applesoft is running, and the BASIC program in memory as LIST shows it. \
Trust it over what you remember typing.\n");
    }
    p.push_str("- NOTEBOOK: notes you wrote yourself with do \"note\", kept across turns.\n\
- HISTORY: your earlier actions and their results, oldest first. It is the past: \
never assume the screen still shows what it showed before.\n\n\
You act through commands of your own: ");
    p.push_str(if job.dma { "the keyboard, and reading and writing memory.\n\n" } else { "the keyboard.\n\n" });
    p.push_str("Reply with one JSON object of four fields: \"screen\" (what this image shows now, read fresh), \
\"thought\" (briefly: what to do next and why), \"do\" (the kind of action), and \"input\" (a list of strings: \
its argument, one line per string):\n");
    if job.line_mode {
        p.push_str("- do \"type\": input is what to type, one command or program line per string, e.g. \
[\"10 PRINT 1\",\"20 GOTO 10\",\"RUN\"]; each is entered with RETURN. Never join lines with | or ;. \
Only what to type: commands, never descriptions.\n");
    } else {
        p.push_str("- do \"type\": input is the text to type (a newline is RETURN).\n");
    }
    p.push_str("- do \"key\": input is one key: a character, or RETURN, ESC, SPACE, CTRL-C, LEFT, RIGHT.\n");
    if job.dma {
        p.push_str("- do \"peek\": input is a hex address and a hex length, e.g. \"$0400 28\" (40 bytes): reads up to $F0 bytes \
(E1:2000 for other banks).\n\
- do \"poke\": input is a hex address and hex bytes, e.g. \"$2000 FF 7F 00\": writes up to 240 bytes in bank 0 \
by direct memory access, even while a program runs; the I/O page $C000-$CFFF cannot be poked. \
Text page 1 is $0400-$07FF (screen codes A0-DF are normal text), hi-res page 1 $2000-$3FFF.\n");
    }
    if job.line_mode {
        p.push_str("- do \"wait\": input is seconds to let the machine run (loading, an animation), 1-30.\n");
    }
    p.push_str("- do \"note\": input is a note for your notebook (a plan, a memory layout, addresses, findings). \
The notebook is shown to you every turn; your thoughts are not, so write down anything you will need later.\n\
- do \"patch\": input is a unified diff that edits the notebook: one or more hunks, each starting with @@, \
lines beginning with a space are unchanged context, \"-\" removes a line, \"+\" adds one; context and \
removed lines must match the notebook exactly. A hunk with only \"+\" lines appends.\n");
    if job.revise {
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
    p.push_str(if job.dma {
        "Your only reach into the machine is the keyboard and memory (peek and poke): "
    } else {
        "Your only reach into the machine is the keyboard. "
    });
    p.push_str("you cannot reset or restart the machine, power it off, use the mouse, or change disks. \
When stuck, change approach rather than repeat: re-read the screen and text page, press ESC or RETURN \
to dismiss a prompt or menu, wait if the machine is busy, try a different command");
    p.push_str(if job.listing { ", or press CTRL-C to stop a running BASIC program." } else { "." });
    if job.listing { p.push_str("\n\n"); p.push_str(APPLESOFT_NOTES); }
    if !job.notes.trim().is_empty() {
        p.push_str("\n\nNotes for this program:\n");
        p.push_str(job.notes.trim());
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

/// One model decision.
#[derive(Debug, PartialEq)]
enum Step {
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

fn parse_with(content: &str, line_mode: bool, applesoft: bool) -> Result<Step, String> {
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
        Some("wait") => Ok(Step::Wait(v["seconds"].as_u64().unwrap_or(2).clamp(1, 30))),
        Some("peek") => {
            let len = v["len"].as_u64().filter(|&n| (1..=240).contains(&n)).ok_or("peek length must be 1-F0 (hex)")?;
            Ok(Step::Peek(parse_addr(v["addr"].as_str().unwrap_or(""))?, len as u16))
        }
        Some("poke") => Ok(Step::Poke(parse_addr(v["addr"].as_str().unwrap_or(""))?, parse_bytes(v["bytes"].as_str().unwrap_or(""))?)),
        _ => Err(format!("unknown action in {v}")),
    }
}

fn key_name(k: u8) -> String {
    match k { 0x0D => "RETURN".into(), 0x03 => "CTRL-C".into(), 0x1B => "ESC".into(), b' ' => "SPACE".into(), c => (c as char).to_string() }
}

const NOTHING_TO_TYPE: &str = "a type action with nothing to type: put the command in input, \
e.g. \"do\":\"type\",\"input\":\"EXAMINE TREE\", or use do \"key\" with input RETURN";

/// Text as keys: newline (or a literal backslash-n, which models produce
/// by escaping twice) is RETURN.
fn typed(t: &str) -> Vec<u8> {
    to_ascii(&t.replace("\\n", "\n")).iter().map(|&c| if c == b'\n' { 0x0D } else { c }).collect()
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Keys as the model would write them in a `type` action.
fn typed_text(keys: &[u8]) -> String {
    keys.iter().map(|&k| match k {
        0x0D => "\\n".to_string(),
        b'"' => "\\\"".to_string(),
        0x20..=0x7E => (k as char).to_string(),
        _ => format!("<{}>", key_name(k)),
    }).collect()
}

/// READ_MEM through the card and the driver; the bytes it returned.
fn read_mem(tx: &Sender<Event>, results: &Receiver<(u8, u8, Vec<u8>)>, addr: u32, len: u16) -> Result<Vec<u8>, String> {
    let _ = tx.send(Event::Propose(crate::slot::pythia::Action::ReadMem { addr, len }));
    let (verdict, why, data) = results.recv_timeout(Duration::from_secs(60))
        .map_err(|_| "no verdict from the driver".to_string())?;
    if verdict != 0 { return Err(format!("READ_MEM {addr:06X} refused (verdict {verdict}, reason {why})")); }
    Ok(data)
}

/// The Applesoft program in memory, listed (empty if there is none).
fn applesoft_program(tx: &Sender<Event>, results: &Receiver<(u8, u8, Vec<u8>)>) -> Result<String, String> {
    use crate::slot::pythia::applesoft::{list, TXTTAB};
    let p = read_mem(tx, results, TXTTAB, 4)?;
    if p.len() < 4 { return Ok(String::new()); }
    let (start, end) = (u16::from_le_bytes([p[0], p[1]]), u16::from_le_bytes([p[2], p[3]]));
    if end <= start || end - start > 0x4000 { return Ok(String::new()); }
    let mut mem = Vec::new();
    while mem.len() < (end - start) as usize {
        let at = start as u32 + mem.len() as u32;
        let chunk = read_mem(tx, results, at, ((end - start) as usize - mem.len()).min(200) as u16)?;
        if chunk.is_empty() { break; }
        mem.extend(chunk);
    }
    Ok(list(&mem, start))
}

/// Applesoft's run state (CURLIN $75/$76: high byte $FF = direct mode) and
/// text page 1 as text: it holds error messages even while HGR hides it.
fn applesoft_state(tx: &Sender<Event>, results: &Receiver<(u8, u8, Vec<u8>)>, rows: &[String]) -> Result<String, String> {
    let c = read_mem(tx, results, 0x75, 2)?;
    let waiting = read_mem(tx, results, crate::pythia_host::WAITING as u32, 1)?.first() == Some(&0xFF);
    let cv = read_mem(tx, results, 0x25, 1)?.first().copied().unwrap_or(0) as usize; // cursor row
    // CURLIN keeps the last line run until the next direct-mode line is
    // read, so "at the prompt" comes from the hook's waiting flag plus a
    // ] at the start of the cursor's row.
    let prompt = rows.get(cv).is_some_and(|r| r.starts_with(']'));
    Ok(match (waiting, c.as_slice()) {
        (true, _) if prompt => "stopped at the ] prompt (no program running)".to_string(),
        (true, [lo, hi]) => format!("running line {}, waiting for keyboard input (GET/INPUT)", u16::from_le_bytes([*lo, *hi])),
        (false, [lo, hi]) if *hi != 0xFF => format!("running (line {})", u16::from_le_bytes([*lo, *hi])),
        _ => "busy".to_string(),
    })
}

/// The text page the display uses, as 24 rows (40 or 80 columns): from
/// the video banks, aux ($E1) holding the even columns in 80-column mode.
/// Page 2 only when text is on display: hidden messages print to page 1.
fn read_text_page(tx: &Sender<Event>, results: &Receiver<(u8, u8, Vec<u8>)>, mode: u8) -> Result<Vec<String>, String> {
    let page2 = mode & vmode::PAGE2 != 0 && mode & (vmode::TEXT | vmode::MIXED) != 0;
    let base = if page2 { 0x800 } else { 0x400 };
    let read = |bank: u32| -> Result<Vec<u8>, String> {
        let mut page = Vec::new();
        while page.len() < 0x400 {
            page.extend(read_mem(tx, results, bank << 16 | (base + page.len()) as u32, (0x400 - page.len()).min(200) as u16)?);
        }
        Ok(page)
    };
    let main = read(0xE0)?;
    let aux = if mode & vmode::COL80 != 0 { Some(read(0xE1)?) } else { None };
    Ok(text_rows(&main, aux.as_deref(), page2))
}

/// Rows of a text page (`main`, plus `aux` in 80-column mode, where aux
/// holds the even columns), trailing spaces trimmed.
fn text_rows(main: &[u8], aux: Option<&[u8]>, page2: bool) -> Vec<String> {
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
fn text_block(rows: &[String]) -> String {
    let first = rows.iter().position(|r| !r.is_empty()).unwrap_or(rows.len());
    let last = rows.iter().rposition(|r| !r.is_empty()).map_or(0, |i| i + 1);
    rows.get(first..last).map(|r| r.join("\n")).unwrap_or_default()
}

/// The display mode in words.
fn display_name(mode: u8) -> String {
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

fn same_screen(a: &Frame, b: &Frame) -> bool {
    a.0.len() == b.0.len() && a.0.iter().zip(&b.0).filter(|(x, y)| x != y).count() <= SAME_SCREEN_PX
}

/// After an action: let the machine finish typing and answering before
/// the next look (screen still for ~1 s; at most 8 s).
fn settle(sh: &Shared, cancel: &Arc<AtomicBool>) {
    settle_on(|| {
        std::thread::sleep(Duration::from_millis(250));
        want_fresh(sh, cancel);
        latest(sh)
    }, same_screen, 4, 32);
}

/// Whether the screen moved since the last step's look: ground truth for
/// "still loading?" and "did that command do anything?", which the model
/// can't judge from one image.
fn screen_change(prev: Option<&Frame>, now: &Frame) -> Option<String> {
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

/// The goal lines of a step's prompt: once revised, the model's version
/// leads and the user's stays beside it.
fn goal_section(original: &str, current: &str) -> String {
    if current == original { return format!("GOAL: {original}\n\n"); }
    format!("GOAL (as you revised it): {current}\nORIGINAL GOAL (the user's, which you answer to): {original}\n\n")
}

/// Consecutive stuck-key rewinds before the failure is kept in the history.
const REWINDS: u32 = 3;

/// AGENT: look, decide one action, propose it, wait for the driver's
/// verdict, let the screen settle, repeat. The model only ever *proposes*:
/// the card's deny set and the driver's allowlist decide.
fn agent(url: &str, job: &Job, sh: &Shared, tx: &Sender<Event>, results: &Receiver<(u8, u8, Vec<u8>)>) -> Result<(), String> {
    use crate::agent_panel::Kind::*;
    let mut history = super::history::History::default();
    let mut last_frame: Option<Frame> = None;
    let mut notebook = super::history::Notebook::default();
    let mut rewinds = 0;
    // The error visible on the text screen this step, and how many `done`s
    // in a row were turned back over one.
    let mut error_line: Option<String> = None;
    let mut turned_back = 0;
    let mut goal = job.prompt.clone();
    for _ in 0..job.max_steps {
        if history.needs_compaction() {
            note(sh, Info, "compacting history into a summary");
            history.compact(|old| summarize(url, job, &goal, old));
        }
        // Settle, then one fresh look; everything below describes that moment.
        if !history.is_empty() { settle(sh, &job.cancel); } // the last action has played out
        want_fresh(sh, &job.cancel);
        let frame = latest(sh);
        let mode = sh.mode.load(Ordering::Relaxed);
        let change = frame.as_ref().and_then(|f| screen_change(last_frame.as_ref(), f));
        last_frame = frame.clone();

        let mut user = String::new();
        if !job.context.is_empty() { user.push_str(&format!("EARLIER SESSIONS:\n{}\n\n", job.context)); }
        user.push_str(&goal_section(&job.prompt, &goal));
        let notes = notebook.render();
        user.push_str(&format!("NOTEBOOK (your own notes, kept across turns):\n{}\n\n", if notes.is_empty() { "(empty)" } else { &notes }));
        if frame.is_some() {
            user.push_str(&format!("SCREEN (the attached image, as it is now):\nDisplay: {}\n", display_name(mode)));
            if let Some(c) = &change { user.push_str(&format!("{c}\n")); }
            user.push('\n');
        }
        // The text page: shown text, or (Applesoft) where messages print
        // behind graphics. Super hi-res leaves it stale, so it is left out.
        let shown = mode & vmode::SHR == 0 && mode & (vmode::TEXT | vmode::MIXED) != 0;
        // Unreadable (a driver that refuses READ_MEM): left out, not fatal.
        let rows = if shown || (job.listing && mode & vmode::SHR == 0) { read_text_page(tx, results, mode).ok() } else { None };
        if let Some(rows) = &rows {
            let (label, body) = if mode & vmode::TEXT != 0 {
                ("TEXT PAGE (the exact characters on screen, read from memory):", text_block(rows))
            } else if mode & vmode::MIXED != 0 {
                ("TEXT PAGE (the 4 text lines below the graphics, read from memory):", text_block(&rows[20..]))
            } else {
                ("TEXT PAGE (not displayed now: graphics cover it; messages still print here):", text_block(rows))
            };
            user.push_str(&format!("{label}\n{}\n\n", if body.is_empty() { "(blank)".into() } else { body }));
        }
        if job.listing {
            let p = applesoft_program(tx, results)?;
            // Let what was just typed take effect: a program that stops
            // within ~2 s (an error, say) is reported stopped, not running.
            let mut state = applesoft_state(tx, results, rows.as_deref().unwrap_or(&[]))?;
            for _ in 0..8 {
                if !state.starts_with("running") { break; }
                std::thread::sleep(Duration::from_millis(250));
                let rows = read_text_page(tx, results, mode)?;
                state = applesoft_state(tx, results, &rows)?;
            }
            // An error counts only once the program has stopped: one left on
            // screen under a running program is stale.
            error_line = if state.starts_with("running") { None } else {
                let rows = read_text_page(tx, results, mode)?;
                rows.iter().rev().find(|l| l.contains("ERROR")).map(|l| l.trim().to_string())
            };
            user.push_str(&format!("MACHINE STATE:\nApplesoft: {state}\nProgram in memory (LIST):\n{}\n\n",
                if p.trim().is_empty() { "(none)" } else { p.trim_end() }));
        }
        user.push_str(&format!("HISTORY (your earlier actions and their results; the screen may have changed since):\n{}",
            if history.is_empty() { "(none)".into() } else { history.render() }));
        let system = system_prompt(job);
        let body = add_reasoning(request_body(&job.model, job.max_tokens, Some(&system), &user, frame.as_ref(), Some(&action_schema_with(job.dma, job.line_mode, job.revise))), &job.reasoning);
        let (mut content, mut reasoning) = (String::new(), String::new());
        stream(url, &job.api_key, &body, &job.cancel, &mut |c, r| { content.push_str(c); reasoning.push_str(r); })?;
        if job.cancel.load(Ordering::Relaxed) { return Ok(()); }
        let reply = answer_text(&content, &reasoning).to_string();
        eprintln!("[pythia] raw: {}", reply.chars().take(600).collect::<String>().replace('\n', " "));
        if reply.trim().is_empty() {
            // The whole budget went to thinking. Ask again, not give up.
            note(sh, Problem, format!("no answer within max_tokens {}; asking again", job.max_tokens));
            history.note("(your last turn ran out of tokens while thinking without answering; decide sooner: think briefly, then give one action)");
            continue;
        }
        // Record the model's reasoning for this step (untrusted; history only):
        // its free-form thinking if any, else the schema's `thought` field.
        let reason = if !content.trim().is_empty() && !reasoning.trim().is_empty() {
            reasoning
        } else {
            thought_of(&reply).unwrap_or_else(|| reply.clone())
        };
        let thought = thought_of(&reply).unwrap_or_default();
        if let Some(seen) = serde_json::from_str::<serde_json::Value>(reply.trim()).ok().and_then(|v| v["screen"].as_str().map(str::to_string)) {
            note(sh, Info, format!("sees: {seen}"));
        }
        note(sh, Thought, if thought.trim().is_empty() { reason.trim().to_string() } else { thought.trim().to_string() });
        let _ = tx.send(Event::Reasoning(to_ascii(reason.trim())));
        let step = match parse_with(&reply, job.line_mode, job.listing) {
            Ok(step) => step,
            Err(e) => {
                // One bad reply shouldn't end the run: tell the model and go on.
                note(sh, Problem, format!("invalid reply: {e}"));
                history.note(retry_note(&e));
                continue;
            }
        };
        note(sh, Action, match &step {
            Step::Keys(k) => format!("type \"{}\"", typed_text(k)),
            Step::Done(a) => format!("done: {a}"),
            Step::Peek(a, n) => format!("peek ${a:06X} {n}"),
            Step::Wait(n) => format!("wait {n} s"),
            Step::Note(n) => format!("note: {n}"),
            Step::Patch(d) => format!("patch notebook:\n{d}"),
            Step::Revise(g) => format!("revise goal: {g}"),
            Step::Poke(a, d) => format!("poke ${a:06X} {}", hex(d)),
        });
        match step {
            Step::Done(answer) => {
                // Not done while the screen shows an error, unless the model
                // insists (twice in a row).
                if let Some(err) = error_line.as_ref().filter(|_| turned_back < 2) {
                    turned_back += 1;
                    note(sh, Problem, format!("not done: the text screen shows {err}"));
                    history.note(format!("reported done, but not done: the text screen shows \"{err}\". Fix the program, RUN it, and check again."));
                    continue;
                }
                let _ = tx.send(Event::Tokens { text: to_ascii(&answer), last: true });
                return Ok(());
            }
            Step::Patch(d) => {
                match notebook.patch(&d) {
                    Ok(()) => history.push(&thought, "patched the notebook"),
                    Err(e) => {
                        note(sh, Problem, format!("patch failed: {e}"));
                        history.push(&thought, format!("notebook patch failed: {e}"));
                    }
                }
            }
            // Without the option the schema has no "revise"; a model that
            // sends one anyway (no constrained decoding) is told so.
            Step::Revise(_) if !job.revise => {
                note(sh, Problem, "revise refused: this run keeps the user's goal");
                history.note(retry_note("revise is not offered in this run: the goal stays as given"));
            }
            Step::Revise(g) => {
                history.push(&thought, format!("revised the goal: {g}"));
                goal = g;
            }
            Step::Note(n) => {
                notebook.add(&n);
                history.push(&thought, format!("noted: {}", n.chars().take(60).collect::<String>()));
            }
            Step::Wait(n) => {
                std::thread::sleep(Duration::from_secs(n));
                history.push(&thought, format!("waited {n} s"));
            }
            Step::Peek(addr, len) => {
                turned_back = 0;
                let line = match read_mem(tx, results, addr, len) {
                    Ok(d) => format!("peek ${addr:06X} {len}: {}", hex(&d)),
                    Err(e) => format!("peek ${addr:06X} {len}: {e}"),
                };
                note(sh, Info, line.clone());
                history.push(&thought, line);
            }
            Step::Poke(addr, data) => {
                turned_back = 0;
                let line = if addr > 0xFFFF {
                    format!("poke ${addr:06X}: not done: DMA reaches bank 0 only ($0000-$FFFF)")
                } else {
                    let _ = tx.send(Event::Dma { addr: addr as u16, data: data.clone() });
                    std::thread::sleep(Duration::from_millis(100)); // a few frames for the bus
                    let now = read_mem(tx, results, addr, data.len() as u16).unwrap_or_default();
                    if now == data {
                        format!("poke ${addr:06X} {}: memory now holds it", hex(&data))
                    } else {
                        format!("poke ${addr:06X} {}: did NOT take; memory holds {} (the card refuses DMA into $C000-$CFFF)", hex(&data), hex(&now))
                    }
                };
                note(sh, Info, line.clone());
                history.push(&thought, line);
            }
            Step::Keys(keys) => {
                turned_back = 0;
                let mut outcome = "executed".to_string();
                let mut sent = Vec::new();
                let mut stuck = false;
                for &k in &keys {
                    let _ = tx.send(Event::Propose(crate::slot::pythia::Action::KeyInject(k)));
                    let (verdict, why, _) = results.recv_timeout(Duration::from_secs(60))
                        .map_err(|_| "no verdict from the driver".to_string())?;
                    if verdict == 0 { sent.push(k); continue; }
                    let v = match verdict { 1 => "denied", 2 => "declined by the user", _ => "failed" };
                    note(sh, Problem, format!("{v}: key {} (reason {why})", key_name(k)));
                    stuck = verdict == 3 && why == 4;
                    outcome = format!("{v} at key {}{}", key_name(k), if stuck {
                        " (input not being read: a program is probably running; press CTRL-C to stop it)"
                    } else { "" });
                    if stuck { break; } // the rest of the burst would land wrong
                }
                // Nothing read the key even after the driver's hold: rewind
                // this step and ask again with a fresh look. After REWINDS in
                // a row, keep the failure so the model can see it (and break
                // a running program).
                if stuck && rewinds < REWINDS {
                    rewinds += 1;
                    note(sh, Problem, format!("rewind {rewinds}/{REWINDS}: a key wasn't read; asking again"));
                    continue;
                }
                rewinds = 0;
                history.push(&thought, format!("typed \"{}\": {outcome}", typed_text(&keys)));
            }
        }
    }
    let _ = tx.send(Event::Tokens { text: b"STEP LIMIT".to_vec(), last: true });
    Ok(())
}

/// The frame as the display shows it: each scanline twice (4:3 aspect).
fn frame_png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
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

fn base64(data: &[u8]) -> String {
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
fn to_ascii(s: &str) -> Vec<u8> {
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
            prompt: String::new(), context: String::new(), agent: true, revise: false, cancel: Arc::default(),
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
    fn non_ascii_becomes_question_marks() {
        assert_eq!(to_ascii("caf\u{e9} ok"), b"caf? ok");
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

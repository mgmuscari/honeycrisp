//! Pythia in the browser (design pythia-web §2): the card's backend and the
//! agent share a `Link`; a `Driver` owns the one agent future and is
//! polled once a frame; the model is called by the page.
//!
//! Nothing here blocks. Every wait (a verdict, a frame, a sleep, a model
//! reply) is a condition the next poll checks again, cancel first, so a
//! KILL ends the run at its next poll, through `interrupted`, never by
//! dropping the future. Time is the emulated clock (60 frames a second):
//! a background tab stops the machine and the agent together.
//!
//! The model call: the agent posts `{id, body}`; the page takes it
//! (`Driver::request`), adds the endpoint and the key, fetches, and hands
//! the response bytes back (`chunk`, then `end`). The key never enters
//! here, so nothing here can log or show it.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::agent_panel::Kind;
use crate::pythia_host::Target;

use super::backend::{Backend, Event, Request};
use super::machine::{model_text, Config, Env, Machine, Trace, Verdict, NO_VERDICT};
use super::profile::{run_target, session_end, target_name};
use super::trajectory::Recorder;
use super::wire::{add_reasoning, chat_bytes, request_body, sse_line, summary_body, summary_of, Frame, Params, SessionEnd, SseLine, Talk};
use super::{guest_lines, Pause};

/// Emulated frames a second: the agent's clock.
pub const FPS: u64 = 60;
/// A verdict wait gives up after 60 s, as the desktop's does.
const VERDICT_FRAMES: u64 = 60 * FPS;
/// A look waits at most 5 s for its frame, as the desktop's does.
const FRAME_FRAMES: u64 = 5 * FPS;

/// What a run is set up with: the page's settings, applied at the next job.
#[derive(Clone, Debug)]
pub struct Settings {
    pub model: String,
    pub params: Params,
    /// Reasoning effort ("" = the model's default).
    pub reasoning: String,
    pub max_steps: usize,
    /// What the history calls the user (mailbox #22).
    pub user: String,
    pub target: Target,
    /// Send the screen with each request.
    pub vision: bool,
    /// Sessions are conversations: done hands back (Maddy, 2026-10-18).
    pub conversation: bool,
    /// The agent's context size in tokens (`budget`).
    pub context_tokens: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { model: String::new(), params: Params::default(), reasoning: String::new(), max_steps: super::machine::DEFAULT_STEPS, user: String::new(), target: Target::Palimpsest, vision: true, conversation: false, context_tokens: super::budget::DEFAULT_TOKENS }
    }
}

/// A job the card started (AGENT or GENERATE), waiting for the driver.
struct Job {
    agent: bool,
    prompt: String,
    context: String,
    generation: u64,
}

/// The one model call in flight.
struct Call {
    id: u64,
    body: String,
    taken: bool,
    /// Response bytes not yet a whole line.
    partial: Vec<u8>,
    content: String,
    reasoning: String,
    /// Content not yet handed to a streaming reader (GENERATE).
    unread: String,
    done: Option<Result<(), String>>,
}

#[derive(Default)]
struct Shared {
    // From the card.
    prompt: Vec<u8>,
    context: Vec<u8>,
    job: Option<Job>,
    generation: u64,
    /// Jobs up to this generation are cancelled.
    cancelled_through: u64,
    results: VecDeque<Verdict>,
    // To the card, tagged with their job's generation.
    out: VecDeque<(u64, Event)>,
    // The screen.
    vision: bool,
    want: bool,
    latest: Option<Frame>,
    mode: u8,
    next_mode: u8,
    busy: bool,
    pause: Option<Pause>,
    // For the page.
    panel: VecDeque<(Kind, String)>,
    lines: Vec<String>,
    end: Option<SessionEnd>,
    frames: u64,
    wall_secs: u64,
    /// Source memory (`Env::definitions`): for the machine's life.
    defs: Vec<(String, String)>,
    /// The drives' catalog: asked for, then delivered at a frame wrap.
    want_cat: bool,
    catalog: String,
    /// The screen's text picture: asked for, then delivered at a frame wrap.
    want_pic: bool,
    picture: String,
    /// A stop of the agent's code (run): asked for, then whether code ran.
    want_stop: bool,
    stopped: bool,
    /// A driven program held open, the keys it hasn't had, how it is, and
    /// the text screen: docs/design/agent-live-keys.md.
    live: bool,
    keys: VecDeque<u8>,
    status: crate::slot::LiveStatus,
    want_text: bool,
    text: String,
    /// What the user typed into the running session, not yet read (P7).
    said: VecDeque<String>,
    /// The user's take-over (P7 (3)): asked for, and the machine holding.
    take_want: bool,
    held: bool,
    /// A conversation's turns: hand-back, Resume, End.
    talk: Talk,
    // The model.
    call: Option<Call>,
    next_call: u64,
}

/// What the card's backend and the agent share.
#[derive(Clone, Default)]
pub struct Link(Arc<Mutex<Shared>>);

impl Link {
    fn with<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
}

/// The card's side: `Http`'s semantics, with no thread behind it.
pub struct LinkBackend(Link);

impl LinkBackend {
    /// A new job: the one before it is cancelled, and whatever it still
    /// sends is stale (its generation is past).
    fn start(&mut self, agent: bool) {
        self.0.with(|s| {
            s.cancelled_through = s.generation;
            s.generation += 1;
            // Through the card: the guest's bytes, as every one is (mailbox #32).
            let prompt = guest_lines(&std::mem::take(&mut s.prompt));
            let context = guest_lines(&std::mem::take(&mut s.context));
            s.job = Some(Job { agent, prompt, context, generation: s.generation });
            // A new job is a new session: the last one's turn and End go with it.
            s.talk = Talk::default();
        });
    }
}

impl Backend for LinkBackend {
    fn submit(&mut self, req: Request) {
        match req {
            Request::Prompt(t) => self.0.with(|s| s.prompt.extend(t)),
            Request::Generate => self.start(false),
            Request::Agent => self.start(true),
            Request::Cancel => self.0.with(|s| s.cancelled_through = s.generation),
            Request::Result { verdict, value, data, .. } => self.0.with(|s| s.results.push_back((verdict, value, data))),
            Request::History(c) => self.0.with(|s| s.context = c),
        }
    }

    fn poll(&mut self) -> Option<Event> {
        self.0.with(|s| {
            // An older job's events are stale: drop them.
            while let Some((generation, ev)) = s.out.pop_front() {
                if generation == s.generation { return Some(ev); }
            }
            None
        })
    }

    fn wants_frame(&self) -> bool {
        self.0.with(|s| s.vision && s.want)
    }

    fn frame(&mut self, px: &[u32], w: usize, h: usize) {
        self.0.with(|s| {
            match &mut s.latest {
                Some((buf, fw, fh)) if buf.len() == px.len() => { buf.copy_from_slice(px); (*fw, *fh) = (w, h); }
                f => *f = Some((px.to_vec(), w, h)),
            }
            s.mode = s.next_mode;
            s.want = false;
        });
    }

    fn video_mode(&mut self, mode: u8) {
        self.0.with(|s| s.next_mode = mode);
    }

    fn drive_busy(&mut self, on: bool) {
        self.0.with(|s| s.busy = on);
    }

    fn wants_catalog(&self) -> bool {
        self.0.with(|s| s.want_cat)
    }

    fn disk_catalog(&mut self, text: &str) {
        self.0.with(|s| { s.catalog = text.to_string(); s.want_cat = false; });
    }

    fn wants_picture(&self) -> bool {
        self.0.with(|s| s.want_pic)
    }

    fn screen_picture(&mut self, text: &str) {
        self.0.with(|s| { s.picture = text.to_string(); s.want_pic = false; });
    }

    fn wants_stop(&self) -> bool {
        self.0.with(|s| s.want_stop)
    }

    fn code_stopped(&mut self, running: bool) {
        self.0.with(|s| { s.stopped = running; s.want_stop = false; });
    }

    fn wants_live(&self) -> bool {
        self.0.with(|s| s.live)
    }

    fn next_key(&mut self) -> Option<u8> {
        self.0.with(|s| s.keys.pop_front())
    }

    fn live_status(&mut self, status: &crate::slot::LiveStatus) {
        self.0.with(|s| s.status = *status);
    }

    fn wants_text(&self) -> bool {
        self.0.with(|s| s.want_text)
    }

    fn screen_text(&mut self, text: &str) {
        self.0.with(|s| { s.text = text.to_string(); s.want_text = false; });
    }

    fn pause(&mut self, p: Option<&Pause>) {
        self.0.with(|s| s.pause = p.cloned());
    }

    /// Cancel the job in flight and move to a new generation. The machine
    /// starts over: the agent's definitions went with its globals.
    fn reset(&mut self) {
        self.0.with(|s| {
            s.cancelled_through = s.generation;
            s.generation += 1;
            s.out.clear();
            s.job = None;
            s.defs.clear();
            s.said.clear(); // the user's words were for the session that's gone
            s.take_want = false;
            s.held = false;
            s.talk = Talk::default();
            (s.live, s.status) = (false, Default::default());
            s.keys.clear();
        });
    }
}

/// The agent's side, owned by the host: the one job's future, polled once
/// a frame, and the page's model calls.
pub struct Driver {
    link: Link,
    settings: Settings,
    running: Option<Pin<Box<dyn Future<Output = ()>>>>,
}

/// A card backend and the driver that serves it.
pub fn link(settings: Settings) -> (LinkBackend, Driver) {
    let link = Link::default();
    link.with(|s| s.vision = settings.vision);
    (LinkBackend(link.clone()), Driver { link, settings, running: None })
}

impl Driver {
    /// Settings for the next job (a running one keeps its own).
    pub fn configure(&mut self, settings: Settings) {
        self.link.with(|s| s.vision = settings.vision);
        self.settings = settings;
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// One emulated frame has run: advance the clock and poll.
    pub fn frame(&mut self) {
        self.link.with(|s| s.frames += 1);
        self.poll();
    }

    /// The page's clock, for the training log's times.
    /// The user's words to the running session (design P7): the agent reads
    /// them at its next look, as theirs. Host-only: nothing on the bus
    /// reaches this, so guest code can't speak for the user.
    pub fn say(&mut self, message: &str) {
        let m = message.trim();
        if !m.is_empty() { self.link.with(|s| s.said.push_back(m.to_string())); }
    }

    /// Ask for the keyboard and mouse (true), or hand them back (false).
    pub fn set_take_over(&mut self, on: bool) {
        self.link.with(|s| s.take_want = on);
    }

    /// The machine is holding for a take-over, nothing in flight: the
    /// keyboard and mouse are the user's.
    pub fn held(&self) -> bool {
        self.link.with(|s| s.held)
    }

    /// A conversation: the agent's hand-back message while it's the user's
    /// turn (the machine is theirs; no model is called).
    pub fn yours(&self) -> Option<String> {
        self.link.with(|s| s.talk.yours().map(str::to_string))
    }

    /// Give the machine back to the agent on the user's turn; what they
    /// said goes first, with `say`. The host re-arms the agent's way in
    /// (`pythia_host::resume_turn`).
    pub fn resume(&mut self) {
        self.link.with(|s| s.talk.resume());
    }

    /// End the session: at once on the user's turn, else after the
    /// agent's step in flight.
    pub fn end_session(&mut self) {
        self.link.with(|s| s.talk.end());
    }

    pub fn set_wall_clock(&mut self, unix_secs: u64) {
        self.link.with(|s| s.wall_secs = unix_secs);
    }

    /// Start a waiting job if none runs, then poll the running one once.
    /// A job started while one runs waits: the old one, cancelled by the
    /// start, ends at this poll.
    pub fn poll(&mut self) {
        if self.running.is_none() {
            if let Some(job) = self.link.with(|s| s.job.take()) {
                self.running = Some(if job.agent { Box::pin(agent(self.link.clone(), self.settings.clone(), job)) }
                    else { Box::pin(chat(self.link.clone(), self.settings.clone(), job)) });
            }
        }
        let Some(f) = self.running.as_mut() else { return };
        if f.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())).is_ready() {
            self.running = None;
        }
    }

    /// A job is running (or waiting to).
    pub fn running(&self) -> bool {
        self.running.is_some() || self.link.with(|s| s.job.is_some())
    }

    /// The model call to make, once: (id, request body).
    pub fn request(&mut self) -> Option<(u64, String)> {
        self.link.with(|s| {
            let c = s.call.as_mut().filter(|c| !c.taken && c.done.is_none())?;
            c.taken = true;
            Some((c.id, c.body.clone()))
        })
    }

    /// Whether call `id` still wants its answer (false: abort the fetch).
    pub fn call_live(&self, id: u64) -> bool {
        self.link.with(|s| s.call.as_ref().is_some_and(|c| c.id == id && c.done.is_none()))
    }

    /// Bytes of call `id`'s response, as they arrive; split anywhere.
    pub fn chunk(&mut self, id: u64, bytes: &[u8]) {
        self.link.with(|s| {
            let Some(c) = s.call.as_mut().filter(|c| c.id == id && c.done.is_none()) else { return };
            c.partial.extend_from_slice(bytes);
            while let Some(n) = c.partial.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = c.partial.drain(..=n).collect();
                if !read_bytes(c, line) { break; }
            }
        });
        self.poll();
    }

    /// Call `id` is over: HTTP `status` (0: no response at all), and the
    /// page's words for a failure (already free of the key).
    pub fn end(&mut self, id: u64, status: u16, error: &str) {
        self.link.with(|s| {
            let Some(c) = s.call.as_mut().filter(|c| c.id == id && c.done.is_none()) else { return };
            c.done = Some(match status {
                200 => {
                    let rest = std::mem::take(&mut c.partial);
                    if !rest.trim_ascii().is_empty() { read_bytes(c, rest); }
                    c.done.take().unwrap_or(Ok(()))
                }
                0 => Err(error.to_string()),
                n => Err(format!("HTTP status: {n} {}", error.trim()).trim_end().to_string()),
            });
        });
        self.poll();
    }

    /// Lines for the agent panel, oldest first.
    pub fn take_panel(&mut self) -> Vec<(Kind, String)> {
        self.link.with(|s| s.panel.drain(..).collect())
    }

    /// Training-log lines made since the last take.
    pub fn take_lines(&mut self) -> Vec<String> {
        self.link.with(|s| std::mem::take(&mut s.lines))
    }

    /// How the last agent session ended, once (None while one runs).
    pub fn take_end(&mut self) -> Option<SessionEnd> {
        self.link.with(|s| s.end.take())
    }
}

/// One SSE line into the call; false once the call is done (or broken).
/// A line that isn't UTF-8 breaks the call, as it does the desktop's.
fn read_bytes(c: &mut Call, line: Vec<u8>) -> bool {
    let Ok(line) = String::from_utf8(line) else {
        c.done = Some(Err("the reply was not UTF-8".into()));
        return false;
    };
    match sse_line(line.trim_end_matches(['\r', '\n'])) {
        Ok(SseLine::Delta(t, r)) => { c.content.push_str(&t); c.unread.push_str(&t); c.reasoning.push_str(&r); true }
        Ok(SseLine::Skip) => true,
        Ok(SseLine::Done) => { c.done = Some(Ok(())); false }
        Err(e) => { c.done = Some(Err(e)); false }
    }
}

/// Pending once: the frame loop polls again next frame.
async fn next_poll() {
    let mut yielded = false;
    std::future::poll_fn(|_| if std::mem::replace(&mut yielded, true) { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }).await
}

/// The machine's outside world in the browser.
struct WebEnv {
    link: Link,
    settings: Settings,
    generation: u64,
    log: Recorder,
    /// Verdicts still owed to proposals whose wait gave up: each is dropped
    /// when it comes, so it can't pass for a later proposal's (the
    /// driver answers in order).
    late: usize,
}

impl WebEnv {
    /// Post a model call and wait for its whole answer: (content,
    /// reasoning). `on_text` gets the content as it streams.
    async fn call(&mut self, body: String, mut on_text: impl FnMut(&mut Self, &str)) -> Result<(String, String), String> {
        let id = self.link.with(|s| {
            s.next_call += 1;
            let id = s.next_call;
            s.call = Some(Call { id, body, taken: false, partial: Vec::new(), content: String::new(), reasoning: String::new(), unread: String::new(), done: None });
            id
        });
        loop {
            if self.cancelled() {
                // Dead: the page aborts its fetch, and late bytes are ignored.
                self.link.with(|s| if s.call.as_ref().is_some_and(|c| c.id == id) { s.call = None });
                return Err("cancelled".into());
            }
            let (text, done) = self.link.with(|s| {
                let c = s.call.as_mut().expect("the call is ours until it ends");
                (std::mem::take(&mut c.unread), c.done.is_some())
            });
            if !text.is_empty() { on_text(self, &text); }
            if done {
                let c = self.link.with(|s| s.call.take()).expect("ours");
                return c.done.expect("done").map(|_| (c.content, c.reasoning));
            }
            next_poll().await;
        }
    }

    fn frames(&self) -> u64 {
        self.link.with(|s| s.frames)
    }
}

impl Env for WebEnv {
    fn cancelled(&self) -> bool {
        self.link.with(|s| self.generation <= s.cancelled_through)
    }

    fn panel(&mut self, kind: Kind, text: String) {
        // Through model_text: no escape sequence reaches the page.
        self.link.with(|s| s.panel.push_back((kind, model_text(&text))));
    }

    fn emit(&mut self, ev: Event) {
        let g = self.generation;
        self.link.with(|s| s.out.push_back((g, ev)));
    }

    async fn propose(&mut self, a: super::Action) -> Result<Verdict, String> {
        if self.cancelled() { return Err("cancelled".into()); }
        self.emit(Event::Propose(a));
        self.verdict().await
    }

    async fn propose_until(&mut self, a: super::Action, limit: Duration) -> Result<Option<Verdict>, String> {
        if self.cancelled() { return Err("cancelled".into()); }
        self.emit(Event::Propose(a));
        let until = self.frames() + (limit.as_millis() as u64 * FPS).div_ceil(1000);
        loop {
            if let Some(v) = self.link.with(|s| s.results.pop_front()) {
                if self.late > 0 { self.late -= 1; continue; }
                return Ok(Some(v));
            }
            if self.cancelled() { return Err("cancelled".into()); }
            if self.frames() >= until { return Ok(None); }
            next_poll().await;
        }
    }

    fn hold_open(&mut self, on: bool) {
        self.link.with(|s| { s.live = on; s.status = Default::default(); if !on { s.keys.clear(); } });
    }

    fn push_keys(&mut self, keys: &[u8]) {
        self.link.with(|s| s.keys.extend(keys));
    }

    fn pending_keys(&self) -> usize {
        self.link.with(|s| s.keys.len())
    }

    fn drop_keys(&mut self) {
        self.link.with(|s| s.keys.clear());
    }

    fn live_status(&self) -> crate::slot::LiveStatus {
        self.link.with(|s| s.status)
    }

    fn verdict_now(&mut self) -> Option<Verdict> {
        while let Some(v) = self.link.with(|s| s.results.pop_front()) {
            if self.late > 0 { self.late -= 1; continue; }
            return Some(v);
        }
        None
    }

    async fn screen_text(&mut self) -> String {
        self.link.with(|s| s.want_text = true);
        let until = self.frames() + FRAME_FRAMES;
        while self.link.with(|s| s.want_text) && !self.cancelled() && self.frames() < until {
            next_poll().await;
        }
        self.link.with(|s| if std::mem::take(&mut s.want_text) { String::new() } else { s.text.clone() })
    }

    async fn stop_code(&mut self) -> bool {
        self.link.with(|s| { s.want_stop = true; s.stopped = false; });
        let until = self.frames() + FRAME_FRAMES;
        while self.link.with(|s| s.want_stop) && !self.cancelled() && self.frames() < until {
            next_poll().await;
        }
        self.link.with(|s| { let asked = std::mem::take(&mut s.want_stop); !asked && s.stopped })
    }

    async fn verdict(&mut self) -> Result<Verdict, String> {
        let until = self.frames() + VERDICT_FRAMES;
        loop {
            if let Some(v) = self.link.with(|s| s.results.pop_front()) {
                // A verdict that came after its wait gave up: not this one's.
                if self.late > 0 { self.late -= 1; continue; }
                return Ok(v);
            }
            if self.cancelled() { return Err("cancelled".into()); }
            if self.frames() >= until {
                self.late += 1;
                return Err(NO_VERDICT.into());
            }
            next_poll().await;
        }
    }

    async fn complete(&mut self, system: &str, user: &str, frame: Option<&Frame>, schema: &serde_json::Value) -> Result<(String, String), String> {
        let st = &self.settings;
        let body = add_reasoning(request_body(&st.model, &st.params, Some(system), user, frame, Some(schema)), &st.reasoning);
        self.call(body, |_, _| {}).await
    }

    async fn summarize(&mut self, goal: &str, old: &str, chars: usize) -> Result<String, String> {
        let body = summary_body(&self.settings.model, &self.settings.params, goal, old, chars);
        let (content, _) = self.call(body, |_, _| {}).await?;
        summary_of(&content)
    }

    async fn look(&mut self) -> (Option<Frame>, u8) {
        if !self.link.with(|s| s.vision) { return (None, self.link.with(|s| s.mode)); }
        self.link.with(|s| s.want = true);
        let until = self.frames() + FRAME_FRAMES;
        while self.link.with(|s| s.want) && !self.cancelled() && self.frames() < until {
            next_poll().await;
        }
        self.link.with(|s| (s.latest.clone(), s.mode))
    }

    async fn sleep(&mut self, d: Duration) {
        let until = self.frames() + (d.as_millis() as u64 * FPS).div_ceil(1000);
        while self.frames() < until && !self.cancelled() {
            next_poll().await;
        }
    }

    fn busy(&self) -> bool {
        self.link.with(|s| s.busy)
    }

    async fn disks(&mut self) -> String {
        self.link.with(|s| s.want_cat = true);
        let until = self.frames() + FRAME_FRAMES;
        while self.link.with(|s| s.want_cat) && !self.cancelled() && self.frames() < until {
            next_poll().await;
        }
        self.link.with(|s| if std::mem::take(&mut s.want_cat) { String::new() } else { s.catalog.clone() })
    }

    async fn picture(&mut self) -> String {
        self.link.with(|s| s.want_pic = true);
        let until = self.frames() + FRAME_FRAMES;
        while self.link.with(|s| s.want_pic) && !self.cancelled() && self.frames() < until {
            next_poll().await;
        }
        self.link.with(|s| if std::mem::take(&mut s.want_pic) { String::new() } else { s.picture.clone() })
    }

    fn pause(&self) -> Option<Pause> {
        self.link.with(|s| s.pause.clone())
    }

    fn interjections(&mut self) -> Vec<String> {
        self.link.with(|s| s.said.drain(..).collect())
    }

    fn taken_over(&self) -> bool {
        self.link.with(|s| s.take_want)
    }

    fn holding(&mut self, on: bool) {
        self.link.with(|s| s.held = on);
    }

    fn handed_back(&mut self, message: Option<&str>) {
        self.link.with(|s| s.talk.handed_back(message));
    }

    fn turn(&mut self) -> super::machine::Turn {
        self.link.with(|s| s.talk.turn())
    }

    fn end_wanted(&self) -> bool {
        self.link.with(|s| s.talk.end_wanted())
    }

    fn define(&mut self, name: &str, source: &str) {
        self.link.with(|s| super::machine::define_in(&mut s.defs, name, source));
    }

    fn definitions(&self) -> Vec<(String, String)> {
        self.link.with(|s| s.defs.clone())
    }

    fn trace(&mut self, t: Trace) {
        self.log.record(&t);
        let lines = self.log.take_lines();
        self.link.with(|s| s.lines.extend(lines));
    }
}

fn env_for(link: Link, settings: Settings, generation: u64) -> WebEnv {
    let clock = link.clone();
    let log = Recorder::in_memory(&settings.model, target_name(settings.target), "web", move || clock.with(|s| s.wall_secs));
    WebEnv { link, settings, generation, log, late: 0 }
}

/// AGENT: the machine on the target's profile, as `http::agent` runs it.
async fn agent(link: Link, settings: Settings, job: Job) {
    link.with(|s| { s.results.clear(); s.end = None; });
    let cfg = Config {
        goal: job.prompt, context: job.context, max_steps: settings.max_steps, max_tokens: settings.params.max_tokens,
        line_mode: settings.target != Target::Palimpsest, user: settings.user.clone(), conversation: settings.conversation,
        context_tokens: settings.context_tokens, ..Config::default()
    };
    let (target, vision) = (settings.target, settings.vision);
    let mut env = env_for(link.clone(), settings, job.generation);
    let mut m = Machine::new(cfg);
    let r = run_target(&mut m, &mut env, target, vision).await;
    // However it ended, nothing holds a program open now: its clock runs out.
    link.with(|s| { s.live = false; s.keys.clear(); s.end = Some(session_end(&m)); });
    if let Err(e) = r {
        if !env.cancelled() { env.emit(Event::Error(e.into_bytes())); }
    }
}

/// GENERATE: stream the answer back as TOKENS, as `http::chat` does.
async fn chat(link: Link, settings: Settings, job: Job) {
    let mut env = env_for(link, settings, job.generation);
    let frame = env.look().await.0;
    let user = if job.context.is_empty() { job.prompt } else { format!("{}\n{}", job.context, job.prompt) };
    let body = request_body(&env.settings.model, &env.settings.params, None, &user, frame.as_ref(), None);
    match env.call(body, |env, text| env.emit(Event::Tokens { text: chat_bytes(text), last: false })).await {
        Ok(_) => env.emit(Event::Tokens { text: Vec::new(), last: true }),
        Err(_) if env.cancelled() => {}
        Err(e) => env.emit(Event::Error(e.into_bytes())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine as Iigs;
    use crate::pythia_host::{kill, start_palimpsest, Attach, AttachWatch};
    use crate::slot::pythia::Pythia;
    use serde_json::json;

    /// A streamed reply, as an OpenAI-compatible server sends it: some
    /// reasoning first, then the answer, then [DONE].
    fn sse(reply: &str) -> Vec<u8> {
        let r = json!({ "choices": [{ "delta": { "reasoning_content": "hmm é" } }] });
        let c = json!({ "choices": [{ "delta": { "content": reply } }] });
        format!(": keep-alive\n\ndata: {r}\n\ndata: {c}\r\n\r\ndata: [DONE]\n\n").into_bytes()
    }

    /// The page: answers each call from a script, in odd-sized pieces (one
    /// splits the é), and keeps what it was asked.
    struct Page { replies: VecDeque<String>, asked: Vec<serde_json::Value>, hold: bool }

    impl Page {
        fn new(replies: &[String]) -> Self { Page { replies: replies.iter().cloned().collect(), asked: vec![], hold: false } }
        fn serve(&mut self, d: &mut Driver) {
            if self.hold { return; }
            let Some((id, body)) = d.request() else { return };
            self.asked.push(serde_json::from_str(&body).unwrap());
            let bytes = sse(&self.replies.pop_front().expect("the script ran out"));
            for piece in bytes.chunks(7) { d.chunk(id, piece); }
            d.end(id, 200, "");
        }
    }

    fn reply(d: &str, input: &[&str]) -> String {
        json!({ "thought": "t", "do": d, "input": input }).to_string()
    }

    /// Palimpsest with the card in from power-on (mailbox #6), the page's
    /// settings, and the attach requested.
    fn palimpsest(goal: &str) -> (Iigs, Driver, AttachWatch) {
        let settings = Settings { model: "m".into(), params: Params { temperature: Some(0.3), seed: Some(7), ..Params::default() }, ..Settings::default() };
        let (backend, driver) = link(settings);
        let mut m = Iigs::new(crate::rom::image().unwrap(), 18);
        m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(backend)))).unwrap();
        m.reset();
        let watch = start_palimpsest(&mut m, 4, goal);
        (m, driver, watch)
    }

    /// Frames until the session ends (or `stop` says so): the page's loop.
    fn run(m: &mut Iigs, d: &mut Driver, w: &mut AttachWatch, page: &mut Page, mut stop: impl FnMut(&mut Iigs, &mut Driver) -> bool) -> Option<SessionEnd> {
        for _ in 0..20_000 {
            m.run_frame();
            d.frame();
            assert_ne!(w.tick(m, 4), Attach::Abandoned, "{}", crate::threadsnake::screen(m).join("\n"));
            page.serve(d);
            if let Some(e) = d.take_end() { return Some(e); }
            if stop(m, d) { return None; }
        }
        panic!("no end:\n{}", crate::threadsnake::screen(m).join("\n"));
    }

    #[test]
    fn the_agent_runs_on_palimpsest_with_the_model_called_by_the_page() {
        let (mut m, mut d, mut w) = palimpsest("print 6 times 7");
        let mut page = Page::new(&[reply("look", &[]), reply("exec", &["print(6*7)"]), reply("done", &["It printed 42."])]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It printed 42.".into())));
        assert!(crate::threadsnake::screen(&m).iter().any(|l| l.trim() == "42"), "{}", crate::threadsnake::screen(&m).join("\n"));
        // What the page was asked to send: the shared body, with the screen.
        let b = &page.asked[0];
        assert_eq!((b["model"].as_str(), b["temperature"].as_f64(), b["seed"].as_u64()), (Some("m"), Some(0.3), Some(7)));
        assert!(b.get("top_p").is_none() && b.get("max_tokens").is_none(), "unset: not sent");
        assert!(b["messages"][1]["content"].is_string(), "Palimpsest shows the screen only when asked to look");
        assert_eq!(page.asked[1]["messages"][1]["content"][1]["type"], "image_url", "it looked: the screen goes with the next call");
        assert!(page.asked[2]["messages"][1]["content"].as_str().unwrap().contains(r#"exec "print(6*7)": printed "42\x0A""#), "{}", page.asked[2]);
        // The training log, made as it ran.
        let lines: Vec<serde_json::Value> = d.take_lines().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        let kinds: Vec<&str> = lines.iter().map(|l| l["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["start", "call", "result", "call", "result", "call", "end"]);
        assert_eq!(lines[1]["reasoning"], "hmm é", "the é arrived whole across a split");
        assert_eq!(lines[3]["messages"][1]["content"][1]["type"], "image_url", "the frame is in the log");
        assert_eq!((lines[0]["target"].as_str(), lines[6]["state"].as_str()), (Some("palimpsest"), Some("Done")));
        assert!(d.take_panel().iter().any(|(_, t)| t.starts_with("exec")), "the panel shows the action");
    }

    #[test]
    fn an_uncaught_error_on_the_rom_comes_back_with_its_frames_and_no_pause() {
        // Maddy, 2026-10-18 (errors don't pause), end to end on Palimpsest's
        // own driver: frames read, unwound, and the next exec just runs.
        let (mut m, mut d, mut w) = palimpsest("divide");
        let mut page = Page::new(&[
            reply("exec", &["def f(x):", "    y = 'why'", "    return 1 // x", "print('a')", "f(0)"]),
            reply("exec", &["print(6*7)"]),
            reply("done", &["It divided by zero."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It divided by zero.".into())));
        let p = page.asked[1]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("exec \"def f(x):\" (+4 lines): printed \"a\\x0A\"; raised ZeroDivisionError: \
integer division or modulo by zero\n  traceback, innermost first:\n  in f, line 3: x: int = \"0\", y: str = \"'why'\"\n  \
in <module>, line 5"), "{p}");
        assert!(!p.contains("Paused:"), "{p}");
        // f's def ran before the error (line 5): source memory has it.
        assert!(p.contains("YOUR DEFINITIONS (from your execs, the latest of each; do \"source\" shows them):\n  f(x): 3 lines\n"), "{p}");
        let p = page.asked[2]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains(r#"exec "print(6*7)": printed "42\x0A""#), "{p}");
    }

    #[test]
    fn the_agent_sees_what_each_drive_holds() {
        // Maddy's agent couldn't find the BOIDS.py a previous session saved
        // (there's no way to list a disk from Python). Each observation now
        // says what each drive holds, by the names open() and import take.
        let (mut m, mut d, mut w) = palimpsest("run the program on the disk");
        let f = |n: &str, s: &str| crate::prodos::Node::File(n.into(), s.as_bytes().to_vec());
        let img = crate::prodos::build_at(&[f("BOIDS.py", "print('boids')\n")], "WORK", crate::prodos::BLOCKS_140K, [0; 4]).unwrap();
        m.insert_disk(0, &img, "work.po").unwrap();
        let mut page = Page::new(&[reply("done", &["It is BOIDS.py on /WORK."])]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let p = page.asked[0]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("DISKS"), "{p}");
        assert!(p.contains("5.25\" drive 1: /WORK: BOIDS.py"), "{p}");
        assert!(!p.contains("drive 2"), "only drives with a disk: {p}");
    }

    #[test]
    fn the_agent_reads_a_mounted_librarys_card() {
        // deck (lead #L2): a mounted disk whose package holds CARD.txt puts
        // that card in the prompt, under its own heading; without one,
        // nothing.
        let (mut m, mut d, mut w) = palimpsest("make a window");
        m.insert_disk(1, &crate::deck::image().unwrap(), "deck.po").unwrap();
        let mut page = Page::new(&[reply("done", &["deck is mounted."])]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let p = page.asked[0]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("3.5\" drive 2: /DECK: deck/"), "{p}");
        assert!(p.contains("LIBRARY CARDS"), "{p}");
        assert!(p.contains("/DECK/deck/CARD.txt"), "{p}");
        let first = crate::deck::FILES.iter().find(|f| f.0 == "CARD.txt").unwrap().1.lines().next().unwrap();
        assert!(p.contains(first), "the card's text: {p}");
        let (mut m, mut d, mut w) = palimpsest("make a window");
        let mut page = Page::new(&[reply("done", &["no library."])]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let p = page.asked[0]["messages"][1]["content"].as_str().unwrap();
        assert!(!p.contains("LIBRARY CARDS"), "{p}");
    }

    #[test]
    fn the_page_can_talk_to_a_running_agent() {
        // Design P7 on the web: what the user types reaches the next prompt
        // as their words, once.
        let (mut m, mut d, mut w) = palimpsest("print 6 times 7");
        d.say("print it in hex");
        let mut page = Page::new(&[reply("exec", &["print(hex(42))"]), reply("done", &["It printed 0x2a."])]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It printed 0x2a.".into())));
        let p0 = page.asked[0]["messages"][1]["content"].as_str().unwrap();
        assert!(p0.contains("User says: print it in hex"), "{p0}");
        let p1 = page.asked[1]["messages"][1]["content"].as_str().unwrap();
        assert_eq!(p1.matches("User says: print it in hex").count(), 1, "said once, kept in its history: {p1}");
    }

    #[test]
    fn the_page_can_take_over_and_hand_back() {
        // Design P7 (3) on the web: asked for, the machine holds with
        // nothing in flight and calls no model; handed back, it goes on.
        let (mut m, mut d, mut w) = palimpsest("print 6 times 7");
        let mut page = Page::new(&[reply("exec", &["print(6*7)"]), reply("done", &["It printed 42."])]);
        let mut asked = 0;
        run(&mut m, &mut d, &mut w, &mut page, |_, d| {
            asked += 1;
            if asked == 1 { d.set_take_over(true); }
            d.held()
        });
        assert!(d.held(), "held");
        let calls = page.asked.len();
        for _ in 0..300 { m.run_frame(); d.frame(); w.tick(&mut m, 4); page.serve(&mut d); }
        assert_eq!(page.asked.len(), calls, "no model call while held");
        assert!(d.running(), "still a session");
        d.set_take_over(false);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It printed 42.".into())));
        assert!(!d.held());
    }

    /// `palimpsest`, as a conversation.
    fn talking(goal: &str) -> (Iigs, Driver, AttachWatch) {
        let (m, mut d, w) = palimpsest(goal);
        d.configure(Settings { conversation: true, ..d.settings().clone() });
        (m, d, w)
    }

    /// Type a line at the guest's own prompt, as the user does.
    fn type_line(m: &mut Iigs, line: &str) {
        for c in line.bytes().chain([b'\r']) {
            for _ in 0..600 { if m.sys.adb.kbd & 0x80 == 0 { break; } m.run_frame(); }
            m.sys.adb.key_down(c);
            m.sys.adb.key_up();
            m.run_frame();
        }
    }

    fn screen_has(m: &Iigs, s: &str) -> bool {
        crate::threadsnake::screen(m).iter().any(|l| l.contains(s))
    }

    #[test]
    fn a_conversation_hands_back_at_the_prompt_and_resumes_on_the_users_words() {
        // Maddy, 2026-10-18: the agent makes something, hands back; the
        // user tries it at >>> and replies; the agent goes on with its
        // whole history; End ends it.
        let (mut m, mut d, mut w) = talking("make a greeting");
        let mut page = Page::new(&[
            reply("exec", &["def hi():", "    print('hi there')"]),
            reply("done", &["Try it: type hi()"]),
            reply("exec", &["def hi():", "    print('HI THERE')"]),
            reply("done", &["Now it shouts: type hi()"]),
        ]);
        assert_eq!(run(&mut m, &mut d, &mut w, &mut page, |_, d| d.yours().is_some()), None, "handed back, not ended");
        assert_eq!(d.yours().as_deref(), Some("Try it: type hi()"));
        assert!(d.running(), "still one session");
        // The guest's driver let go: the message on the text screen, and >>>.
        for _ in 0..300 { m.run_frame(); d.frame(); }
        assert!(screen_has(&m, "Try it: type hi()"), "{}", crate::threadsnake::screen(&m).join("\n"));
        // The user tries it at the prompt, and no model is called meanwhile.
        type_line(&mut m, "hi()");
        for _ in 0..300 { m.run_frame(); d.frame(); page.serve(&mut d); }
        assert!(screen_has(&m, "hi there"), "{}", crate::threadsnake::screen(&m).join("\n"));
        assert_eq!(page.asked.len(), 2, "no model call on the user's turn");
        // They reply: the host re-attaches the driver, and the agent goes on.
        d.say("make it shout");
        d.resume();
        w = crate::pythia_host::resume_turn(&mut m, 4, Target::Palimpsest).expect("Palimpsest re-attaches");
        assert_eq!(run(&mut m, &mut d, &mut w, &mut page, |_, d| d.yours().is_some()), None);
        assert_eq!(d.yours().as_deref(), Some("Now it shouts: type hi()"));
        let p = page.asked[2]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("User says: make it shout"), "{p}");
        assert!(p.contains(r#"exec "def hi():" (+1 lines)"#), "the first turn's history is there: {p}");
        assert!(p.contains("you handed the machine to User"), "{p}");
        // End: the session ends with the last hand-back's message.
        d.end_session();
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("Now it shouts: type hi()".into())));
        let kinds: Vec<String> = d.take_lines().iter().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["start", "call", "result", "call", "handback", "resume", "call", "result", "call", "handback", "end"]);
    }

    #[test]
    fn a_kill_during_a_model_call_ends_the_run_at_once_and_the_call_dead() {
        let (mut m, mut d, mut w) = palimpsest("print 6 times 7");
        let mut page = Page::new(&[reply("exec", &["print(6*7)"])]);
        page.hold = true;
        let mut call = None;
        run(&mut m, &mut d, &mut w, &mut page, |_, d| { call = d.request(); call.is_some() });
        let (id, _) = call.unwrap();
        assert!(d.call_live(id));
        // The page's KILL: the card's, then one poll ends the run (review #4.1).
        kill(&mut m, 4);
        d.poll();
        assert!(!d.running(), "ended at that poll");
        assert!(!d.call_live(id), "the page aborts its fetch");
        assert_eq!(d.take_end(), Some(SessionEnd::Interrupted));
        d.chunk(id, &sse(&reply("exec", &["print(1)"])));
        d.end(id, 200, "");
        assert!(d.request().is_none(), "late bytes went nowhere");
        let last: serde_json::Value = serde_json::from_str(d.take_lines().last().unwrap()).unwrap();
        assert_eq!((last["type"].as_str(), last["state"].as_str()), (Some("end"), Some("Interrupted")));
    }

    #[test]
    fn a_failed_call_says_why_without_the_page_s_secrets_and_the_run_fails() {
        let (mut m, mut d, mut w) = palimpsest("print 6 times 7");
        let mut page = Page::new(&[]);
        page.hold = true;
        let mut call = None;
        run(&mut m, &mut d, &mut w, &mut page, |_, d| { call = d.request(); call.is_some() });
        let (id, _) = call.unwrap();
        d.end(id, 401, "Unauthorized: bad key [key]");
        page.hold = false;
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Failed("HTTP status: 401 Unauthorized: bad key [key]".into())));
    }

    #[test]
    fn a_new_job_drops_what_the_old_one_still_sends() {
        let (mut backend, mut d) = link(Settings { vision: false, ..Settings::default() });
        backend.submit(Request::Prompt(b"OLD".to_vec()));
        backend.submit(Request::Agent);
        d.poll(); // the old job looks: its first proposal is out
        backend.submit(Request::Prompt(b"NEW".to_vec()));
        backend.submit(Request::Agent);
        assert_eq!(backend.poll(), None, "the old job's proposal is stale");
        d.poll(); // the old job sees its cancel and ends; the new one starts
        d.poll();
        assert!(matches!(backend.poll(), Some(Event::Propose(_))), "the new job's proposal goes out");
        backend.reset();
        d.poll();
        assert_eq!(backend.poll(), None, "nothing crosses a reset");
        assert!(!d.running());
    }

    #[test]
    fn definitions_outlive_a_run_and_a_reset_forgets_them() {
        let (mut backend, d) = link(Settings::default());
        let mut env = env_for(d.link.clone(), Settings::default(), 1);
        env.define("f", "def f(): pass");
        env.define("g", "def g(): pass");
        env.define("f", "def f(x): pass");
        let next = env_for(d.link.clone(), Settings::default(), 2);
        assert_eq!(next.definitions(), [("g".to_string(), "def g(): pass".to_string()), ("f".to_string(), "def f(x): pass".to_string())]);
        backend.reset();
        assert!(next.definitions().is_empty(), "the machine reset: its globals are gone, and so are these");
    }

    #[test]
    fn a_run_takes_80_steps_unless_told_otherwise() {
        assert_eq!(Settings::default().max_steps, 80);
        assert_eq!(Settings::default().context_tokens, 32_000);
        assert_eq!(super::super::machine::DEFAULT_STEPS, 80, "the desktop's --agent-steps too");
    }

    #[test]
    fn a_verdict_that_comes_late_is_dropped_not_taken_for_the_next() {
        let (_backend, d) = link(Settings::default());
        let mut env = env_for(d.link.clone(), Settings::default(), 1);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        {
            let mut p = std::pin::pin!(env.propose(crate::slot::pythia::Action::State));
            let r = loop {
                if let std::task::Poll::Ready(r) = p.as_mut().poll(&mut cx) { break r; }
                d.link.with(|s| s.frames += 1);
            };
            assert_eq!(r, Err(NO_VERDICT.into()), "60 s of frames and no answer");
        }
        // The late one comes, then the next proposal's own.
        d.link.with(|s| { s.results.push_back((0, 0, b"late".to_vec())); s.results.push_back((0, 0, b"own".to_vec())); });
        let mut p = std::pin::pin!(env.propose(crate::slot::pythia::Action::State));
        assert_eq!(p.as_mut().poll(&mut cx), std::task::Poll::Ready(Ok((0, 0, b"own".to_vec()))));
    }

    #[test]
    fn waits_count_emulated_frames() {
        let (_backend, d) = link(Settings::default());
        let mut env = env_for(d.link.clone(), Settings::default(), 1);
        let mut sleep = std::pin::pin!(env.sleep(Duration::from_millis(500)));
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let mut polls = 0;
        while sleep.as_mut().poll(&mut cx).is_pending() {
            d.link.with(|s| s.frames += 1);
            polls += 1;
            assert!(polls < 100);
        }
        assert_eq!(polls, 30, "half a second is 30 frames");
    }

    /// What call `i`'s turn showed the model (its user message's text).
    fn turn(page: &Page, i: usize) -> String {
        let c = &page.asked[i]["messages"][1]["content"];
        c.as_str().map(str::to_string).unwrap_or_else(|| c[0]["text"].as_str().unwrap().to_string())
    }

    /// A blank 800K disk named W in 3.5" drive 1: '/' is its root.
    fn with_blank_disk(m: &mut Iigs) {
        let img = crate::prodos::build_at(&[], "W", crate::prodos::BLOCKS_800K, [0; 4]).unwrap();
        m.insert_disk(0, &img, "w.po").unwrap();
    }

    /// The same checksum on the host and in Threadsnake (no floats there).
    fn sum(b: &[u8]) -> u64 {
        b.iter().enumerate().map(|(i, &c)| c as u64 * (i as u64 % 251 + 1)).sum::<u64>() % 1_000_003
    }
    const SUM: &str = "sum(ord(c) * (i % 251 + 1) for i, c in enumerate(t)) % 1000003";

    fn act(d: &str, input: &[String]) -> String {
        json!({ "thought": "t", "do": d, "input": input }).to_string()
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_write_reads_back_byte_for_byte_and_an_edit_must_find_its_lines_once() {
        // Maddy's minesweeper run (2026-10-20): ~35 steps kept a program
        // as a list of lines, six lost to quoting. write and edit take the
        // lines verbatim; the guest's own open() reads them back as sent.
        let (mut m, mut d, mut w) = palimpsest("write a file");
        with_blank_disk(&mut m);
        let small = strings(&["s = 'it\\'s'", "print(\"a 'b' \\\\ c\")", "\tx = 1  # tab"]);
        let mut big: Vec<String> = (0..120).map(|i| format!("LINE_{i:03} = 'quote \" and \\' and \\\\ ok'  # {i}")).collect();
        big.insert(50, "def twin():".into());
        big.insert(51, "    return 1".into());
        big.insert(60, "def other():".into());
        big.insert(61, "    return 1".into());
        let text = |l: &[String]| l.iter().flat_map(|x| x.bytes().chain([b'\n'])).collect::<Vec<u8>>();
        let (small_text, big_text) = (text(&small), text(&big));
        assert!(big_text.len() > 4000, "several execs' worth: {}", big_text.len());
        let mut wr = vec!["/W/S.py".to_string()];
        wr.extend(small.iter().cloned());
        let mut wb = vec!["/W/BIG.py".to_string()];
        wb.extend(big.iter().cloned());
        let check = strings(&["t = open('/W/BIG.py').read()", &format!("print(len(t), {SUM})")]);
        let mut page = Page::new(&[
            act("write", &wr),
            reply("eval", &["open('/W/S.py').read()"]),
            act("write", &wb),
            act("exec", &check),
            act("edit", &strings(&["/W/BIG.py", "<<<", "    return 1", "===", "    return 3", ">>>"])),
            act("edit", &strings(&["/W/BIG.py", "<<<", "def twin():", "    return 1", "===", "def twin():", "    return 2", ">>>"])),
            act("edit", &strings(&["/W/BIG.py", "<<<", "def nowhere():", "===", "pass", ">>>"])),
            act("exec", &check),
            act("read", &strings(&["/W/BIG.py", "50-53"])),
            reply("done", &["The files are written."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("The files are written.".into())));
        let t1 = turn(&page, 1);
        assert!(t1.contains(&format!("write /W/S.py: wrote 3 lines ({} bytes)", small_text.len())), "{t1}");
        let t2 = turn(&page, 2);
        let want = super::super::files::literal(&small_text);
        assert!(t2.contains(&format!("eval open('/W/S.py').read(): = {want}")), "the guest reads what was sent: {want}\n{t2}");
        let t4 = turn(&page, 4);
        assert!(t4.contains(&format!("printed \"{} {}\\x0A\"", big_text.len(), sum(&big_text))), "byte for byte: {t4}");
        let t5 = turn(&page, 5);
        assert!(t5.contains("edit /W/BIG.py: not changed: the old lines are in the file 2 times (at lines 52, 62)"), "{t5}");
        let t6 = turn(&page, 6);
        assert!(t6.contains("edit /W/BIG.py: lines 51-52 (2 lines) became 2 lines; it has 124 lines now"), "{t6}");
        let t7 = turn(&page, 7);
        assert!(t7.contains("edit /W/BIG.py: not changed: the old lines are not in the file (no line of the file is its first line)"), "{t7}");
        let mut edited = big.clone();
        edited[51] = "    return 2".into();
        let et = text(&edited);
        let t8 = turn(&page, 8);
        assert!(t8.contains(&format!("printed \"{} {}\\x0A\"", et.len(), sum(&et))), "one edit made, the refused ones none: {t8}");
        let t9 = turn(&page, 9);
        assert!(t9.contains("read /W/BIG.py: lines 50-53 of 124"), "{t9}");
        assert!(t9.contains("51| def twin():\n  52|     return 2\n  53| LINE_050"), "{t9}");
        assert!(!t9.contains("_fr") && !t9.contains("_f:"), "the host's names are gone from the globals: {t9}");
        // Nothing printed on the screen: the reads are EVALs.
        assert!(!crate::threadsnake::screen(&m).iter().any(|l| l.contains("LINE_0")), "{}", crate::threadsnake::screen(&m).join("\n"));
        let img = m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image();
        assert!(crate::prodos::check(&img).ok(), "{:?}", crate::prodos::check(&img));
    }

    #[test]
    fn a_look_shows_the_super_hi_res_screen_as_roles_and_the_model_decides_in_the_same_step() {
        // Maddy's run (2026-10-20): cells drawn black on black, and 16
        // steps of looks whose screenshots came a turn late. On the real
        // ROM and deck: amber's desk, a window body, a DIM cell; the look's
        // re-query carries the picture, and is the same step.
        let (mut m, mut d, mut w) = palimpsest("draw a cell");
        m.insert_disk(1, &crate::deck::image().unwrap(), "deck.po").unwrap();
        let mut page = Page::new(&[
            act("exec", &strings(&["import deck, iigs", "deck.start(320, 'amber')", "iigs.fill(40, 40, 159, 119, deck.screen.BG)",
                "iigs.fill(48, 56, 63, 71, deck.screen.DIM)"])),
            reply("look", &[]),
            reply("done", &["The cell is drawn."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("The cell is drawn.".into())));
        let t = turn(&page, 2);
        assert!(t.contains("palette 0 holds deck's 'amber' theme, so a letter is a role"), "{t}");
        let row = |r: usize| t.lines().filter_map(|l| l.strip_prefix("  |")).nth(r).unwrap().to_string();
        assert_eq!(row(0), format!("{}|", "D".repeat(80)), "{t}");
        assert_eq!(row(7), format!("{}BBdddd{}{}|", "D".repeat(10), "B".repeat(24), "D".repeat(40)), "{t}");
        assert!(t.contains("legend: D DESK $100, B BG $000, d DIM $640"), "{t}");
        assert!(page.asked[2]["messages"][1]["content"][1]["type"] == "image_url", "and the screenshot");
        // The look and the decision after it are one step in the log.
        let calls: Vec<u64> = d.take_lines().iter().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .filter(|l| l["type"] == "call").map(|l| l["step"].as_u64().unwrap()).collect();
        assert_eq!(calls, [1, 2, 2], "{calls:?}");
    }

    #[test]
    fn run_leaves_a_program_running_across_turns_until_stop() {
        // Maddy's run (2026-10-20): MINES.main() (deck.run()) held the machine
        // until the 60 s no-answer. run watches it N seconds and it goes on;
        // while it does, nothing that needs the driver is sent.
        let (mut m, mut d, mut w) = palimpsest("run the game");
        let spin = strings(&["import iigs", "def spin():", "    iigs.shr(320)", "    iigs.fill(0, 0, 159, 199, 15)", "    print('spinning')", "    while True:", "        pass"]);
        let mut page = Page::new(&[
            act("exec", &spin),
            act("run", &strings(&["spin()", "2"])),
            reply("exec", &["x = 1"]),
            reply("edit", &["/W/M.py", "<<<", "a", "===", "b", ">>>"]),
            reply("run", &["print(1)"]),
            reply("look", &[]),
            reply("wait", &["35"]),
            reply("stop", &[]),
            reply("stop", &[]),
            act("run", &strings(&["print(6 * 7)"])),
            reply("eval", &["1 + 1"]),
            reply("done", &["It ran."]),
        ]);
        let mut frames = vec![];
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, d| { frames.push((d.link.with(|s| s.next_call), d.link.with(|s| s.frames))); false });
        assert_eq!(end, Some(SessionEnd::Done("It ran.".into())));
        let at = |k: u64| frames.iter().find(|f| f.0 == k).unwrap().1;
        let spun = at(3) - at(2);
        assert!((120..400).contains(&spun), "run spin() 2 s took {spun} frames, not the exec's 1,800");
        let t = turn(&page, 2);
        assert!(t.contains("run spin(): still running at 2 s"), "{t}");
        assert!(t.contains("RUNNING: spin(); waiting in input(): no"), "{t}");
        assert!(t.contains("| spinning"), "the text screen: {t}");
        assert!(!t.contains("STATE ("), "nothing asks the driver: {t}");
        for k in [3, 4, 5] {
            assert!(turn(&page, k).contains("not sent: spin() is still running"), "{k}: {}", turn(&page, k));
        }
        // A look, as ever: the picture and the screenshot, on the same step.
        assert!(turn(&page, 6).contains("PICTURE (") && page.asked[6]["messages"][1]["content"][1]["type"] == "image_url", "{}", turn(&page, 6));
        // Past the exec's 30 s (35 s, then its turns): it's still there.
        assert!(turn(&page, 7).contains("RUNNING: spin()"), "{}", turn(&page, 7));
        let t = turn(&page, 8);
        assert!(t.contains("stop spin(): stopped") && t.contains("spinning"), "{t}");
        assert!(turn(&page, 9).contains("no program is running"), "{}", turn(&page, 9));
        assert!(turn(&page, 10).contains("run print(6 * 7): it ended within 5 s: printed \"42\\x0A\""), "{}", turn(&page, 10));
        assert!(turn(&page, 11).contains("eval 1 + 1: = 2"), "the session goes on: {}", turn(&page, 11));
    }

    #[test]
    fn the_agent_answers_input_across_turns_past_the_exec_clock() {
        let (mut m, mut d, mut w) = palimpsest("talk to it");
        let ask = strings(&["def ask():", "    a = input('name? ')", "    b = input('age? ')", "    print('hello', a, b)"]);
        let mut page = Page::new(&[
            act("exec", &ask),
            reply("run", &["ask()", "1"]),
            reply("type", &["Ada\n"]),
            reply("wait", &["30"]),
            reply("wait", &["5"]),
            reply("type", &["3"]),
            reply("key", &["6", "RETURN"]),
            reply("eval", &["1 + 1"]),
            reply("done", &["It asked."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It asked.".into())));
        let t = turn(&page, 2);
        assert!(t.contains("waiting in input(): yes") && t.contains("| name? "), "{t}");
        let t = turn(&page, 3);
        assert!(t.contains("typed \"Ada\\n\": all read") && t.contains("| age? "), "{t}");
        assert!(turn(&page, 5).contains("RUNNING: ask()"), "past 30 s, its clock held: {}", turn(&page, 5));
        let t = turn(&page, 7);
        assert!(t.contains("PROGRAM ENDED: run ask():") && t.contains("hello Ada 36"), "{t}");
        assert!(turn(&page, 8).contains("eval 1 + 1: = 2"), "the session goes on: {}", turn(&page, 8));
    }

    /// stop gives up the lease first: held, a program waiting in input() would
    /// have its clock put back and never stop.
    #[test]
    fn stop_ends_a_program_waiting_in_input_and_the_session_goes_on() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["x = input('? ')", "1"]),
            reply("stop", &[]),
            reply("eval", &["1 + 1"]),
            reply("done", &["It stopped."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It stopped.".into())));
        assert!(turn(&page, 2).contains("stop x = input('? '): stopped"), "{}", turn(&page, 2));
        assert!(turn(&page, 3).contains("eval 1 + 1: = 2"), "{}", turn(&page, 3));
    }

    /// The program ends by itself during a wait: the wait ends, and it's said.
    #[test]
    fn a_wait_ends_when_the_program_does() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["import iigs\niigs.wait(300)\nprint('finished')", "1"]),
            reply("wait", &["30"]),
            reply("done", &["It finished."]),
        ]);
        let mut frames = vec![];
        run(&mut m, &mut d, &mut w, &mut page, |_, d| { frames.push((d.link.with(|s| s.next_call), d.link.with(|s| s.frames))); false });
        let at = |k: u64| frames.iter().find(|f| f.0 == k).unwrap().1;
        assert!(at(2) - at(1) < 600, "a 30 s wait ended with the program's 5 s: {} frames", at(2) - at(1));
        let t = turn(&page, 2);
        assert!(t.contains("PROGRAM ENDED: run import iigs (+2 lines):") && t.contains("finished") && t.contains("STATE ("), "{t}");
    }

    /// The last key's the one that ends it: read, not "isn't reading".
    #[test]
    fn a_key_that_ends_the_program_counts_as_read() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["x = input('? ')\nprint('got', x)", "1"]),
            reply("type", &["hi\n"]),
            reply("done", &["It answered."]),
        ]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let t = turn(&page, 2);
        assert!(t.contains("typed \"hi\\n\": all read"), "{t}");
        assert!(t.contains("PROGRAM ENDED: run x = input('? ')") && t.contains("got hi"), "{t}");
    }

    /// A pause and its resume are one driven program: it's still the agent's to
    /// answer, past the exec's clock.
    #[test]
    fn a_program_resumed_from_a_pause_can_still_be_answered() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["breakpoint()\nx = input('? ')\nprint('got', x)", "1"]),
            reply("type", &["early"]),
            reply("continue", &[]),
            reply("wait", &["35"]),
            reply("type", &["ok\n"]),
            reply("eval", &["x"]),
            reply("done", &["It resumed."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It resumed.".into())));
        let t = turn(&page, 1);
        assert!(t.contains("run breakpoint() (+2 lines):") && t.contains("paused there") && !t.contains("ended"), "{t}");
        assert!(turn(&page, 2).contains("the program is paused: continue, or another steer, resumes it"), "{}", turn(&page, 2));
        let t = turn(&page, 3);
        assert!(t.contains("continue: the program goes on") && t.contains("RUNNING: breakpoint() (+2 lines); waiting in input(): yes"), "{t}");
        assert!(turn(&page, 4).contains("RUNNING:"), "past 30 s: {}", turn(&page, 4));
        assert!(turn(&page, 5).contains("got ok"), "{}", turn(&page, 5));
        assert!(turn(&page, 6).contains("eval x: = 'ok'"), "{}", turn(&page, 6));
    }

    /// It paused, in a wait, and in keys: said so, not "ended".
    #[test]
    fn a_pause_in_a_wait_or_in_keys_isnt_called_an_end() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["import iigs\niigs.wait(120)\nbreakpoint()", "1"]),
            reply("wait", &["10"]),
            reply("done", &["It paused."]),
        ]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let t = turn(&page, 2);
        assert!(t.contains("the program paused") && !t.contains("the program ended") && t.contains("PROGRAM PAUSED"), "{t}");
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["input()\nbreakpoint()\ninput()", "1"]),
            reply("type", &["A\nB\n"]),
            reply("done", &["It paused."]),
        ]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let t = turn(&page, 2);
        assert!(t.contains("keys read, then the program stopped") && t.contains("the rest are dropped") && t.contains("PROGRAM PAUSED"), "{t}");
    }

    /// A key queued as the program stops, and never read: it isn't said to be.
    #[test]
    fn a_key_a_program_ended_without_reading_isnt_called_read() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["import iigs\niigs.wait(60)\nprint('fin')", "0"]),
            reply("type", &["x"]),
            reply("done", &["It never read it."]),
        ]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let t = turn(&page, 2);
        assert!(t.contains("may not have read that one") && !t.contains("all read"), "{t}");
    }

    /// A failed model call: the program isn't left holding the driver.
    #[test]
    fn a_failed_model_call_stops_a_program_left_running() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[reply("run", &["while True:\n    pass", "1"])]);
        let mut frames = 0;
        let held = |m: &Iigs| m.sys.mem.fast[crate::rom::PY_INEXEC as usize] == 2;
        run(&mut m, &mut d, &mut w, &mut page, |m, d| { frames += 1; frames > 200 && held(m) && d.link.with(|s| s.call.is_some() || s.next_call >= 1) });
        page.hold = true;
        let (id, _) = d.request().unwrap_or_else(|| { for _ in 0..200 { m.run_frame(); d.frame(); } d.request().expect("a call") });
        d.end(id, 500, "boom");
        for _ in 0..300 { m.run_frame(); d.frame(); }
        assert_eq!(m.sys.mem.fast[crate::rom::PY_INEXEC as usize], 0, "{}", crate::threadsnake::screen(&m).join("\n"));
        assert!(!d.link.with(|s| s.live));
    }

    #[test]
    fn keys_a_program_doesnt_read_are_said_and_dropped() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("run", &["while True:\n    pass", "1"]),
            reply("type", &["hello"]),
            reply("done", &["It doesn't read."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("It doesn't read.".into())));
        let t = turn(&page, 2);
        assert!(t.contains("0 of 5 keys read") && t.contains("isn't reading"), "{t}");
        assert!(crate::threadsnake::screen(&m).iter().all(|l| !l.contains("hello")), "none landed at >>>");
    }

    #[test]
    fn typing_needs_a_running_program_and_ctrl_c_is_not_offered() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[
            reply("type", &["hello"]),
            reply("key", &["CTRL-C"]),
            reply("done", &["It would not type."]),
        ]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert!(turn(&page, 1).contains("no program is running"), "{}", turn(&page, 1));
        assert!(turn(&page, 2).contains("CTRL-C isn't offered"), "{}", turn(&page, 2));
    }

    /// The session's end reaches a guest whose driver is free: a program left
    /// running is stopped first, and the machine is back at >>>.
    #[test]
    fn done_stops_a_program_left_running() {
        let (mut m, mut d, mut w) = palimpsest("try it");
        let mut page = Page::new(&[reply("run", &["while True:\n    pass", "1"]), reply("done", &["Left it."])]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("Left it.".into())));
        for _ in 0..300 { m.run_frame(); d.frame(); }
        assert_eq!(m.sys.mem.fast[crate::rom::PY_INEXEC as usize], 0);
        assert!(crate::threadsnake::screen(&m).iter().any(|l| l.starts_with(">>>")), "{}", crate::threadsnake::screen(&m).join("\n"));
    }

    #[test]
    fn a_big_write_and_its_read_back_fit_the_exec_clock() {
        // One write() of 46 KB ran past the 60 s no-answer (a write()
        // doesn't take the exec's 30 s timeout), though the file landed:
        // so a big file is written a part per exec. Measured 2026-10-20:
        // 46,090 bytes in 5,943 frames (~99 s), read back in 1,237.
        let (mut m, mut d, mut w) = palimpsest("write a big file");
        with_blank_disk(&mut m);
        let mut big = vec!["/W/BIG.py".to_string()];
        big.extend((0..700).map(|i| format!("ROW_{i:04} = 'a line of a fairly long program, as games are'  # {i}")));
        let mut page = Page::new(&[act("write", &big), act("read", &strings(&["/W/BIG.py", "700"])), reply("done", &["It is written."])]);
        let mut frames = vec![];
        run(&mut m, &mut d, &mut w, &mut page, |_, d| { frames.push((d.link.with(|s| s.next_call), d.link.with(|s| s.frames))); false });
        let at = |k: u64| frames.iter().find(|f| f.0 == k).unwrap().1;
        let (wrote, read) = (at(2) - at(1), d.link.with(|s| s.frames) - at(2));
        eprintln!("a {}-byte write: {wrote} frames; its read: {read} frames", big[1..].iter().map(|l| l.len() + 1).sum::<usize>());
        assert!(turn(&page, 1).contains("write /W/BIG.py: wrote 700 lines"), "{}", turn(&page, 1));
        assert!(turn(&page, 2).contains("700| ROW_0699"), "{}", turn(&page, 2));
        assert!(turn(&page, 2).contains("0 of 0"), "no names left: {}", turn(&page, 2));
    }

    /// A web run log's opening steps, replayed on the real ROM against the
    /// replies the model gave (no model is called): what the agent is shown
    /// now, for those same decisions. PYTHIA_REPLAY=the .jsonl (its first
    /// run), PYTHIA_REPLAY_STEPS=how many (6); its disks are DECK in 3.5"
    /// drive 1 and a blank MINESWPR in drive 2, as Maddy's minesweeper run.
    #[test]
    #[ignore = "needs PYTHIA_REPLAY, a run log"]
    fn replay_a_run_logs_opening_steps() {
        let path = std::env::var("PYTHIA_REPLAY").expect("PYTHIA_REPLAY: a run log (.jsonl)");
        let n: usize = std::env::var("PYTHIA_REPLAY_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
        let log: Vec<serde_json::Value> = std::fs::read_to_string(&path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let first = log[0]["run"].clone();
        let goal = log[0]["goal"].as_str().unwrap().to_string();
        let mut replies: Vec<String> = log.iter().filter(|l| l["type"] == "call" && l["run"] == first)
            .map(|l| l["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string()).take(n).collect();
        replies.push(reply("done", &["The replay is over."]));
        let (mut m, mut d, mut w) = palimpsest(&goal);
        m.insert_disk(0, &crate::deck::image().unwrap(), "deck.po").unwrap();
        m.insert_disk(1, &crate::prodos::build_at(&[], "MINESWPR", crate::prodos::BLOCKS_800K, [0; 4]).unwrap(), "m.po").unwrap();
        let mut page = Page::new(&replies);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let system = page.asked[0]["messages"][0]["content"].as_str().unwrap().to_string();
        eprintln!("SYSTEM PROMPT's actions:\n{}", system.lines().filter(|l| l.starts_with("- ")).collect::<Vec<_>>().join("\n"));
        eprintln!("SCHEMA's actions: {}", page.asked[0]["response_format"]["json_schema"]["schema"]["properties"]["do"]["enum"]);
        let last = turn(&page, page.asked.len() - 1);
        eprintln!("THE LAST TURN's HISTORY:\n{}", &last[last.find("HISTORY").unwrap()..]);
        for a in ["do \"look\"", "do \"run\"", "do \"read\"", "do \"write\"", "do \"edit\""] { assert!(system.contains(a), "{a}"); }
        assert!(turn(&page, 0).contains("Own widgets: subclass Widget"), "the card's recipe is in the first turn");
    }

    #[test]
    fn a_write_to_a_full_or_write_protected_disk_is_refused_and_the_disk_kept() {
        let (mut m, mut d, mut w) = palimpsest("write a file");
        // A disk with a few blocks free, and a file already on it.
        let blank = crate::prodos::build_at(&[], "W", crate::prodos::BLOCKS_800K, [0; 4]).unwrap();
        let free = crate::prodos::Volume::new(&blank).free_blocks();
        let f = |n: &str, b: Vec<u8>| crate::prodos::Node::File(n.into(), b);
        let fill = vec![b'x'; (free - 30) * 512];
        let img = crate::prodos::build_at(&[f("FILL.txt", fill), f("OLD.py", b"old = 1\n".to_vec())], "W", crate::prodos::BLOCKS_800K, [0; 4]).unwrap();
        let left = crate::prodos::Volume::new(&img).free_blocks();
        assert!(left < 25, "{left} blocks free");
        m.insert_disk(0, &img, "w.po").unwrap();
        let big: Vec<String> = std::iter::once("/W/OLD.py".to_string()).chain((0..400).map(|i| format!("V{i} = {i}  # {}", "pad".repeat(8)))).collect();
        let mut page = Page::new(&[
            act("write", &big),
            reply("eval", &["open('/W/OLD.py').read()"]),
            reply("done", &["The disk is full."]),
        ]);
        let end = run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        assert_eq!(end, Some(SessionEnd::Done("The disk is full.".into())));
        let t1 = turn(&page, 1);
        assert!(t1.contains("write /W/OLD.py: not written: OSError: [Errno 28] No space left on device"), "{t1}");
        let t2 = turn(&page, 2);
        assert!(t2.contains("= 'old = 1\\n'"), "the old file as it was: {t2}");
        assert!(!t2.contains("_f:"), "{t2}");
        let img = m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image();
        assert!(crate::prodos::check(&img).ok(), "{:?}", crate::prodos::check(&img));

        // Write-protected: refused, and nothing written.
        let (mut m, mut d, mut w) = palimpsest("write a file");
        with_blank_disk(&mut m);
        m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = true;
        let before = m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image();
        let mut page = Page::new(&[act("write", &strings(&["/W/NEW.py", "x = 1"])), reply("done", &["It is write-protected."])]);
        run(&mut m, &mut d, &mut w, &mut page, |_, _| false);
        let t1 = turn(&page, 1);
        assert!(t1.contains("write /W/NEW.py: not written: OSError: [Errno 30] Read-only file system"), "{t1}");
        assert!(m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image() == before, "nothing written");
    }
}

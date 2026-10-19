//! What the agent says to a model and reads back, with no transport: the
//! prompts and schemas, the request body, reply parsing, the text page, the
//! frame as a PNG. Shared by the desktop's `http` and the browser's `link`.

use crate::slot::vmode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A display frame: pixels 0x00RRGGBB, width, height.
pub(super) type Frame = (Vec<u32>, usize, usize);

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
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn hold(&self, on: bool) { self.held.store(on, Ordering::Relaxed); }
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

    /// The machine takes what's queued (and a host's test may look).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn drain(&self) -> Vec<String> {
        self.0.lock().unwrap().drain(..).collect()
    }
}

/// A conversation's turns (Maddy, 2026-10-18): the machine says when it
/// has handed the machine back (`yours`, with its message), and the host
/// says Resume or End. Host-only, as `Interjections`: the user's words to a
/// resume go there first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Talk {
    yours: Option<String>,
    resume: bool,
    end: bool,
}

impl Talk {
    /// The hand-back message while it's the user's turn.
    pub fn yours(&self) -> Option<&str> { self.yours.as_deref() }
    /// Give the machine back to the agent: only on the user's turn, which
    /// is over at once (the machine sees it at its next look).
    pub fn resume(&mut self) { if self.yours.take().is_some() { self.resume = true; } }
    /// End the session: at once on the user's turn, else after the
    /// agent's step in flight.
    pub fn end(&mut self) { self.end = true; }
    /// The machine's side (`Env::handed_back`).
    pub fn handed_back(&mut self, message: Option<&str>) {
        self.yours = message.map(str::to_string);
        self.resume = false;
    }
    /// The machine's side (`Env::turn`): End over Resume.
    pub fn turn(&mut self) -> super::machine::Turn {
        use super::machine::Turn;
        if self.end { Turn::End } else if std::mem::take(&mut self.resume) { Turn::Resume } else { Turn::Wait }
    }
    pub fn end_wanted(&self) -> bool { self.end }
}

/// `Talk` shared with a worker thread (the desktop's).
#[derive(Clone, Default)]
pub struct Conversation(Arc<Mutex<Talk>>);

impl Conversation {
    pub fn yours(&self) -> Option<String> { self.0.lock().unwrap().yours().map(str::to_string) }
    pub fn resume(&self) { self.0.lock().unwrap().resume() }
    pub fn end(&self) { self.0.lock().unwrap().end() }
    /// The machine's side (`Env::handed_back`); a host calls it only to
    /// test its own handling of a hand-back.
    pub fn handed_back(&self, message: Option<&str>) { self.0.lock().unwrap().handed_back(message) }
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Talk) -> R) -> R { f(&mut self.0.lock().unwrap()) }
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

/// The sampling parameters a run asks for. Each is optional: unset means
/// the provider's default, and the key isn't sent (mailbox #1, decision 3).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Params {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<u32>,
    pub seed: Option<u64>,
}

/// The largest seed a browser's number holds exactly (2^53 - 1).
pub const MAX_SEED: u64 = (1 << 53) - 1;

impl Params {
    /// From text, as a form or a flag gives it: blank is unset. Bounds:
    /// temperature 0-2, top_p 0-1, max_tokens at least 1, seed 0-2^53-1.
    pub fn parse(temperature: &str, top_p: &str, max_tokens: &str, seed: &str) -> Result<Params, String> {
        fn real(name: &str, t: &str, hi: f64) -> Result<Option<f64>, String> {
            let t = t.trim();
            if t.is_empty() { return Ok(None); }
            t.parse::<f64>().ok().filter(|v| (0.0..=hi).contains(v))
                .map(Some).ok_or_else(|| format!("{name} must be a number from 0 to {hi}, not {t:?}"))
        }
        fn whole(name: &str, t: &str, lo: u64, hi: u64) -> Result<Option<u64>, String> {
            let t = t.trim();
            if t.is_empty() { return Ok(None); }
            t.parse::<u64>().ok().filter(|v| (lo..=hi).contains(v))
                .map(Some).ok_or_else(|| format!("{name} must be a whole number from {lo} to {hi}, not {t:?}"))
        }
        Ok(Params {
            temperature: real("temperature", temperature, 2.0)?,
            top_p: real("top_p", top_p, 1.0)?,
            max_tokens: whole("max_tokens", max_tokens, 1, u32::MAX as u64)?.map(|n| n as u32),
            seed: whole("seed", seed, 0, MAX_SEED)?,
        })
    }
}

/// A chat request body: optional system text, user text, and the frame
/// as a PNG image_url part when there is one, with the parameters that are
/// set. Built off the emulation's path, since PNG-encoding a frame takes
/// milliseconds.
pub(super) fn request_body(model: &str, params: &Params, system: Option<&str>, user: &str, frame: Option<&Frame>, schema: Option<&serde_json::Value>) -> String {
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
    let mut body = serde_json::json!({ "model": model, "messages": messages });
    if let Some(t) = params.temperature { body["temperature"] = serde_json::json!(t); }
    if let Some(p) = params.top_p { body["top_p"] = serde_json::json!(p); }
    if let Some(n) = params.max_tokens { body["max_tokens"] = serde_json::json!(n); }
    if let Some(s) = params.seed { body["seed"] = serde_json::json!(s); }
    body["stream"] = serde_json::json!(true);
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

/// The system prompt for a run that offers these: `listing` (Applesoft),
/// line mode, DMA, goal revision, the program's notes, and the mouse.
/// The keyboard targets' `done` rule when it ends the session, and when it
/// hands the machine back (a conversation, `conversational`).
const DONE_ENDS: &str = "- do \"done\": input says in a sentence what was achieved. It ends the session for good: \
only when the goal is fully and visibly reached.\n\n";
const DONE_HANDS_BACK: &str = "- do \"done\": hand the machine to the user and wait for their reply. Input \
says in a sentence or two what changed and how to try it. The user tries it, then replies or ends the session. \
Hand back when the goal is fully and visibly reached, or before that to ask a question only the user can answer \
(ask it in input). When you have the machine again, look before you act: the user may have changed anything.\n\n";
const PERSIST_ENDS: &str = "\n\nDo not stop until the goal is reached: done ends the session for good, and nothing \
resumes it. ";
const PERSIST_HANDS_BACK: &str = "\n\nDo not hand back until the goal is reached or you need the user: each \
hand-back waits on them. ";

/// A keyboard target's system prompt for a conversation: `done` hands the
/// machine back rather than ending the session.
pub(super) fn conversational(p: String) -> String {
    debug_assert!(p.contains(DONE_ENDS) && p.contains(PERSIST_ENDS), "the done rules moved");
    p.replacen(DONE_ENDS, DONE_HANDS_BACK, 1).replacen(PERSIST_ENDS, PERSIST_HANDS_BACK, 1)
}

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
    p.push_str(DONE_ENDS);
    p.push_str("Rules: one action per turn. Describe only what is actually on the screen, not what you expect from \
knowing the program. A command typed at a prompt runs only after RETURN. If the screen did not change \
after your action, the machine may still be busy: wait rather than repeat it.");
    // Persistence, with an honest account of what the card can reach.
    p.push_str(PERSIST_ENDS);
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
pub(super) const APPLESOFT_NOTES: &str = "Applesoft BASIC notes: \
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
pub(super) fn picture_span() -> String {
    format!("x {}-{}, y {}-{}", PICTURE_X.0, PICTURE_X.1, PICTURE_Y.0, PICTURE_Y.1)
}

/// "x y" (any separators) → points of the screenshot, `n` numbers.
pub(super) fn points(input: &str, n: &[usize]) -> Result<Vec<u16>, String> {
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
pub(super) fn parse_addr(a: &str) -> Result<u32, String> {
    let h: String = a.trim().trim_start_matches('$').trim_start_matches("0x").chars().filter(|c| !matches!(c, ':' | '/')).collect();
    u32::from_str_radix(&h, 16).ok().filter(|&v| v <= 0xFF_FFFF).ok_or_else(|| format!("bad address {a:?}: use hex like $0400"))
}

/// "FF 7f,00" → bytes.
pub(super) fn parse_bytes(b: &str) -> Result<Vec<u8>, String> {
    let v: Result<Vec<u8>, _> = b.split(|c: char| c == ' ' || c == ',').filter(|t| !t.is_empty())
        .map(|t| u8::from_str_radix(t.trim_start_matches('$'), 16)).collect();
    v.ok().filter(|v| !v.is_empty() && v.len() <= 240).ok_or_else(|| format!("bad bytes {b:?}: use hex like \"A0 C1 FF\" (1-240 bytes)"))
}

/// The first {...} in the model's reply, as an action. Prose around it is
/// tolerated; anything outside the vocabulary is an error.
#[cfg(test)]
pub(super) fn parse_step(content: &str) -> Result<Step, String> {
    parse(content, false)
}

/// `line_mode` (Applesoft): `lines` are each typed with RETURN, a `text`
/// gets a final RETURN if it lacks one, and a key name typed as text is
/// that key. Raw mode types exactly what it is given.
#[cfg(test)]
pub(super) fn parse(content: &str, line_mode: bool) -> Result<Step, String> {
    parse_with(content, line_mode, false)
}

/// Applesoft has no use for "|": outside quotes it separates lines the
/// model ran together ("10 PRINT 1 | 20 GOTO 10").
pub(super) fn split_pipes(line: &str) -> Vec<String> {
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

pub(super) const NOTHING_TO_TYPE: &str = "a type action with nothing to type: put the command in input, \
e.g. \"do\":\"type\",\"input\":\"EXAMINE TREE\", or use do \"key\" with input RETURN";

/// Text as keys: newline (or a literal backslash-n, which models produce
/// by escaping twice) is RETURN.
pub(super) fn typed(t: &str) -> Vec<u8> {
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
pub(super) fn screen_char(b: u8) -> char {
    let c = match b {
        0x00..=0x7F => { let c = b & 0x3F; if c < 0x20 { c + 0x40 } else { c } } // inverse/flash
        0x80..=0x9F => b - 0x40,
        _ => b & 0x7F,
    };
    if (0x20..0x7F).contains(&c) { c as char } else { ' ' }
}

/// Pixels that may differ while the screen counts as unchanged: a flashing
/// cursor (a 7x8 cell, ~56 px) must not read as "changed".
pub(super) const SAME_SCREEN_PX: usize = 400;

pub(super) fn same_screen(a: &Frame, b: &Frame) -> bool {
    a.0.len() == b.0.len() && a.0.iter().zip(&b.0).filter(|(x, y)| x != y).count() <= SAME_SCREEN_PX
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

/// The frame as the display shows it: each scanline twice (4:3 aspect).
pub(super) fn frame_png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let doubled: Vec<u32> = px.chunks(w).flat_map(|row| row.iter().chain(row.iter()).copied().collect::<Vec<_>>()).collect();
    png(&doubled, w, 2 * h)
}

pub(super) fn png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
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
pub(super) fn chat_bytes(s: &str) -> Vec<u8> {
    s.replace("\r\n", "\n").chars()
        .map(|c| if c == '\n' || (' '..='~').contains(&c) { c as u8 } else { b'?' }).collect()
}

pub(super) fn to_ascii(s: &str) -> Vec<u8> {
    s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect()
}

/// OpenRouter's reasoning control ({"reasoning":{"effort":...}}); other
/// servers ignore it. Empty = leave the model's default.
pub(super) fn add_reasoning(body: String, effort: &str) -> String {
    if effort.is_empty() { return body; }
    let mut v: serde_json::Value = serde_json::from_str(&body).expect("own JSON");
    v["reasoning"] = serde_json::json!({ "effort": effort });
    v.to_string()
}


/// One line of a streamed reply (server-sent events), as both transports
/// read it.
#[derive(Debug, PartialEq)]
pub(super) enum SseLine {
    /// A delta: (content, reasoning_content); either may be empty.
    Delta(String, String),
    /// `data: [DONE]`: the stream is over.
    Done,
    /// Anything else (a comment, a blank, an event without text).
    Skip,
}

pub(super) fn sse_line(line: &str) -> Result<SseLine, String> {
    let Some(data) = line.strip_prefix("data:").map(str::trim) else { return Ok(SseLine::Skip) };
    if data == "[DONE]" { return Ok(SseLine::Done); }
    let v: serde_json::Value = serde_json::from_str(data).map_err(|e| format!("bad SSE JSON: {e}"))?;
    let d = &v["choices"][0]["delta"];
    let (c, r) = (d["content"].as_str().unwrap_or(""), d["reasoning_content"].as_str().unwrap_or(""));
    Ok(if c.is_empty() && r.is_empty() { SseLine::Skip } else { SseLine::Delta(c.into(), r.into()) })
}

/// History compaction's request: a plain call to the same model, no image,
/// no schema. The summary is the agent's only memory of the steps it
/// replaces, so it keeps evidence, not conclusions: in Maddy's
/// window-manager run the agent "learned" false rules from its own cut
/// lines ("exec accepts definitions only", "escaped literals truncate"),
/// and the summary froze them. Its length follows its budget (`chars`,
/// about 6 a word).
pub(super) fn summary_body(model: &str, params: &Params, goal: &str, old: &str, chars: usize) -> String {
    let system = format!("You keep the notes of an agent operating an Apple IIgs. \
Rewrite the earlier summary plus the new steps into one summary (at most {} words) that the agent will \
read instead of those steps. Keep evidence, not conclusions:\n\
- Observed facts, each with the exact error text or output it came from, quoted.\n\
- Every file written (its name) and what each holds; definitions made and what they do.\n\
- What worked and what did not, as what was tried and what came of it.\n\
- The current plan and the next step.\n\
Never turn an error into a rule about the language or the machine (\"X is not allowed\", \"Y always \
truncates\") unless a step shows it directly; an error says what happened to that code, once. Where \
you infer something no step shows, mark it as a guess. A result marked as not shown here was cut for \
the prompt, not on the machine. Plain text, no preamble.", chars / 6);
    let user = format!("Goal: {goal}\n\nEarlier summary and new steps:\n{old}");
    request_body(model, params, Some(&system), &user, None, None)
}

/// The summary from compaction's reply (the history cuts it to its budget).
pub(super) fn summary_of(content: &str) -> Result<String, String> {
    if content.trim().is_empty() { return Err("empty summary".into()); }
    Ok(content.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(p: &Params) -> serde_json::Value {
        serde_json::from_str(&request_body("m", p, None, "hi", None, None)).unwrap()
    }

    #[test]
    fn the_summary_keeps_evidence_and_grows_with_its_budget() {
        // Maddy's window-manager run: the agent "learned" false rules from
        // its own cut lines ("exec accepts definitions only", "escaped
        // literals truncate"), and the summary froze them.
        let system = |chars| {
            let b: serde_json::Value = serde_json::from_str(&summary_body("m", &Params::default(), "a window manager", "old", chars)).unwrap();
            b["messages"][0]["content"].as_str().unwrap().to_string()
        };
        let s = system(8_640);
        for rule in ["exact error text", "file written (its name) and what each holds", "current plan and the next step",
            "Never turn an error into a rule about the language or the machine", "mark it as a guess"] {
            assert!(s.contains(rule), "{rule:?} not in: {s}");
        }
        assert!(s.contains("at most 1440 words") && system(960).contains("at most 160 words"), "proportional: {s}");
        assert!(!s.contains("200 words"));
    }

    #[test]
    fn a_summary_is_not_cut_here_its_history_bounds_it() {
        let long = "w ".repeat(10_000);
        assert_eq!(summary_of(&long).unwrap(), long.trim());
    }

    #[test]
    fn an_unset_parameter_is_not_sent() {
        // Decision 3: unset means the provider's default, so the key is absent.
        let b = body(&Params::default());
        for k in ["temperature", "top_p", "max_tokens", "seed"] {
            assert!(b.get(k).is_none(), "{k} sent: {b}");
        }
        assert_eq!(b["stream"], true);
    }

    #[test]
    fn each_set_parameter_is_sent_as_given_and_alone() {
        let p = Params { temperature: Some(0.3), top_p: Some(0.9), max_tokens: Some(4000), seed: Some(7) };
        let b = body(&p);
        assert_eq!((b["temperature"].as_f64(), b["top_p"].as_f64(), b["max_tokens"].as_u64(), b["seed"].as_u64()),
            (Some(0.3), Some(0.9), Some(4000), Some(7)));
        assert!(request_body("m", &p, None, "hi", None, None).contains(r#""temperature":0.3,"#), "a plain decimal, not 0.30000000000000004");
        let seed = body(&Params { seed: Some(0), ..Params::default() });
        assert_eq!(seed["seed"], 0, "0 is a seed, not unset");
        for k in ["temperature", "top_p", "max_tokens"] { assert!(seed.get(k).is_none(), "{k}: {seed}"); }
        let t = body(&Params { temperature: Some(0.0), ..Params::default() });
        assert_eq!(t["temperature"].as_f64(), Some(0.0), "0 is a temperature, not unset");
    }

    #[test]
    fn parameters_parse_from_text_within_their_bounds() {
        assert_eq!(Params::parse("", " ", "", ""), Ok(Params::default()), "blank is unset");
        assert_eq!(Params::parse("0.3", "1", " 4000 ", "7"),
            Ok(Params { temperature: Some(0.3), top_p: Some(1.0), max_tokens: Some(4000), seed: Some(7) }));
        assert_eq!(Params::parse("", "", "", "9007199254740991").unwrap().seed, Some(9_007_199_254_740_991), "2^53-1: exact in JS");
        for (t, p, m, s, which) in [
            ("2.1", "", "", "", "temperature"), ("-0.1", "", "", "", "temperature"), ("NaN", "", "", "", "temperature"), ("hot", "", "", "", "temperature"),
            ("", "1.5", "", "", "top_p"), ("", "-1", "", "", "top_p"),
            ("", "", "0", "", "max_tokens"), ("", "", "1.5", "", "max_tokens"), ("", "", "-3", "", "max_tokens"),
            ("", "", "", "-1", "seed"), ("", "", "", "9007199254740992", "seed"), ("", "", "", "0x10", "seed"),
        ] {
            let e = Params::parse(t, p, m, s).unwrap_err();
            assert!(e.contains(which), "{which}: {e}");
        }
    }
}

//! The keyboard targets: `Keyboard` (any program) and `Applesoft`. Both act
//! through keys, plus peek and poke with DMA; Keyboard also has the mouse,
//! and Applesoft reads its program and run state each step.

use std::time::Duration;

use crate::agent_panel::Kind;
use crate::slot::vmode;

use super::wire::{action_schema_mouse, conversational, display_name, parse_with, same_screen, screen_change, system_prompt_for, text_block, text_rows, Frame, Pointer, Step as Parsed};
use super::machine::{Blocking, Config, Env, Machine, Observation, Outcome, Profile, State, Step};
use super::wire::SessionEnd;
use crate::pythia_host::Target;
use super::Action;

/// What only a keyboard target does: everything else is the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyAct {
    Keys(Vec<u8>),
    /// Read `len` bytes at a 24-bit address (mediated READ_MEM).
    Peek(u32, u16),
    /// Write bytes at an address by DMA (needs the switch and the grant).
    Poke(u32, Vec<u8>),
    /// A mouse action, at points of the screenshot.
    Mouse(Pointer),
}

/// A keyboard prompt as the run has it: in a conversation, done hands back.
fn talk(cfg: &Config, p: String) -> String {
    if cfg.conversation { conversational(p) } else { p }
}

/// Consecutive stuck-key rewinds before the failure is kept in the history.
pub const REWINDS: u32 = 3;

/// The part both keyboard profiles share: parsing into the machine's steps
/// and carrying out keys, peek and poke.
#[derive(Default)]
struct Hands {
    rewinds: u32,
    /// Where the agent last put the pointer (framebuffer pixels), and
    /// whether it holds the button there.
    at: Option<(u16, u16)>,
    held: bool,
}

impl Hands {
    fn parse(reply: &str, cfg: &Config, applesoft: bool) -> Result<Step<KeyAct>, String> {
        Ok(match parse_with(reply, cfg.line_mode, applesoft)? {
            // A model without constrained decoding may send one anyway.
            Parsed::Pointer(_) if applesoft => return Err("the mouse is not offered here: use the keyboard".into()),
            Parsed::Pointer(p) => Step::Act(KeyAct::Mouse(p)),
            Parsed::Keys(k) => Step::Act(KeyAct::Keys(k)),
            Parsed::Peek(a, n) => Step::Act(KeyAct::Peek(a, n)),
            Parsed::Poke(a, d) => Step::Act(KeyAct::Poke(a, d)),
            Parsed::Wait(n) => Step::Wait(n),
            Parsed::Note(n) => Step::Note(n),
            Parsed::Patch(d) => Step::Patch(d),
            Parsed::Revise(g) => Step::Revise(g),
            Parsed::Done(a) => Step::Done(a),
        })
    }

    fn describe(act: &KeyAct) -> String {
        match act {
            KeyAct::Keys(k) => format!("type \"{}\"", typed_text(k)),
            KeyAct::Peek(a, n) => format!("peek ${a:06X} {n}"),
            KeyAct::Poke(a, d) => format!("poke ${a:06X} {}", hex(d)),
            KeyAct::Mouse(p) => match p {
                Pointer::Move(x, y) => format!("move {x} {y}"),
                Pointer::Click(x, y) => format!("click {x} {y}"),
                Pointer::Double(x, y) => format!("double {x} {y}"),
                Pointer::Drag(x1, y1, x2, y2) => format!("drag {x1} {y1} to {x2} {y2}"),
                Pointer::Down(at) => at.map_or("down".into(), |(x, y)| format!("down {x} {y}")),
                Pointer::Up(at) => at.map_or("up".into(), |(x, y)| format!("up {x} {y}")),
            },
        }
    }

    /// A mouse action as MOUSE_TO steps (framebuffer x, y, button): each a
    /// pointer move, then a button edge, which the driver delivers in turn.
    fn mouse_steps(&self, p: &Pointer) -> Result<Vec<(u16, u16, bool)>, String> {
        let fb = |x: u16, y: u16| (x, y / 2); // the screenshot doubles scanlines
        let here = |at: Option<(u16, u16)>, what: &str| at.map(|(x, y)| fb(x, y)).or(self.at)
            .ok_or_else(|| format!("{what}: the pointer hasn't been put anywhere yet: give x y"));
        Ok(match *p {
            Pointer::Move(x, y) => { let (x, y) = fb(x, y); vec![(x, y, self.held)] }
            Pointer::Click(x, y) => { let (x, y) = fb(x, y); vec![(x, y, false), (x, y, true), (x, y, false)] }
            Pointer::Double(x, y) => {
                let (x, y) = fb(x, y);
                vec![(x, y, false), (x, y, true), (x, y, false), (x, y, true), (x, y, false)]
            }
            Pointer::Drag(x1, y1, x2, y2) => {
                let ((x1, y1), (x2, y2)) = (fb(x1, y1), fb(x2, y2));
                vec![(x1, y1, false), (x1, y1, true), (x2, y2, true), (x2, y2, false)]
            }
            Pointer::Down(at) => { let (x, y) = here(at, "down")?; vec![(x, y, true)] }
            Pointer::Up(at) => { let (x, y) = here(at, "up")?; vec![(x, y, false)] }
        })
    }

    async fn execute<E: Env>(&mut self, env: &mut E, act: KeyAct) -> Result<Outcome, String> {
        match act {
            KeyAct::Mouse(p) => {
                let steps = match self.mouse_steps(&p) {
                    Ok(s) => s,
                    Err(e) => return Ok(Outcome::Retry(super::machine::retry_note(&e))),
                };
                let mut outcome = "executed".to_string();
                for (x, y, button) in steps {
                    let (verdict, why, _) = env.propose(Action::MouseTo { x, y, button }).await?;
                    if verdict == 3 && why == crate::pythia_host::DID_NOT_ARRIVE {
                        // The pointer stopped short (an edge, a scaled mouse):
                        // say where, so the model can see it; nothing pressed.
                        outcome = match guest_pointer(env, vmode::SHR).await {
                            Some((px, py)) => format!("stopped at {px} {py}"),
                            None => "stopped short of it".into(),
                        };
                        env.panel(Kind::Problem, format!("the pointer {outcome}, not at the target"));
                        break;
                    }
                    if verdict != 0 {
                        let v = match verdict { 1 => "denied", 2 => "declined by the user", _ => "failed" };
                        env.panel(Kind::Problem, format!("{v}: mouse to {x},{y} (reason {why})"));
                        outcome = format!("{v} (reason {why}){}", if verdict == 3 && why == 4 { ": nothing is reading the mouse" } else { "" });
                        break;
                    }
                    (self.at, self.held) = (Some((x, y)), button);
                }
                Ok(Outcome::Record(format!("{}: {outcome}", Self::describe(&KeyAct::Mouse(p)))))
            }
            KeyAct::Peek(addr, len) => {
                let line = match read_mem(env, addr, len).await {
                    Ok(d) => format!("peek ${addr:06X} {len}: {}", hex(&d)),
                    Err(e) => format!("peek ${addr:06X} {len}: {e}"),
                };
                env.panel(Kind::Info, line.clone());
                Ok(Outcome::Record(line))
            }
            KeyAct::Poke(addr, data) => {
                let line = if addr > 0xFFFF {
                    format!("poke ${addr:06X}: not done: DMA reaches bank 0 only ($0000-$FFFF)")
                } else {
                    env.emit(super::backend::Event::Dma { addr: addr as u16, data: data.clone() });
                    env.sleep(Duration::from_millis(100)).await; // a few frames for the bus
                    let now = read_mem(env, addr, data.len() as u16).await.unwrap_or_default();
                    if now == data {
                        format!("poke ${addr:06X} {}: memory now holds it", hex(&data))
                    } else {
                        format!("poke ${addr:06X} {}: did NOT take; memory holds {} (the card refuses DMA into $C000-$CFFF)", hex(&data), hex(&now))
                    }
                };
                env.panel(Kind::Info, line.clone());
                Ok(Outcome::Record(line))
            }
            KeyAct::Keys(keys) => {
                let mut outcome = "executed".to_string();
                let mut stuck = false;
                for &k in &keys {
                    let (verdict, why, _) = env.propose(Action::KeyInject(k)).await?;
                    if verdict == 0 { continue; }
                    let v = match verdict { 1 => "denied", 2 => "declined by the user", _ => "failed" };
                    env.panel(Kind::Problem, format!("{v}: key {} (reason {why})", key_name(k)));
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
                if stuck && self.rewinds < REWINDS {
                    self.rewinds += 1;
                    env.panel(Kind::Problem, format!("rewind {}/{REWINDS}: a key wasn't read; asking again", self.rewinds));
                    return Ok(Outcome::Rewind(format!("rewind {}/{REWINDS}", self.rewinds)));
                }
                self.rewinds = 0;
                Ok(Outcome::Record(format!("typed \"{}\": {outcome}", typed_text(&keys))))
            }
        }
    }
}

/// The screen as both keyboard profiles see it: a fresh look each step,
/// compared with the last.
#[derive(Default)]
struct Sight {
    last_frame: Option<Frame>,
}

impl Sight {
    /// Settle (the last action plays out), one fresh look: the frame, its
    /// display mode, and the SCREEN section (with where the guest's mouse
    /// pointer is, when `pointer` and the guest keeps one).
    async fn look<E: Env>(&mut self, env: &mut E, settle: bool, pointer: bool) -> (Option<Frame>, u8, String) {
        if settle { env.settle().await; }
        let (frame, mode) = env.look().await;
        let change = frame.as_ref().and_then(|f| screen_change(self.last_frame.as_ref(), f));
        self.last_frame = frame.clone();
        let mut text = String::new();
        if frame.is_some() {
            text.push_str(&format!("SCREEN (the attached image, as it is now):\nDisplay: {}\n", display_name(mode)));
            if let Some((x, y)) = if pointer { guest_pointer(env, mode).await } else { None } {
                text.push_str(&format!("Mouse pointer: x {x}, y {y}\n"));
            }
            if let Some(c) = &change { text.push_str(&format!("{c}\n")); }
            text.push('\n');
        }
        (frame, mode, text)
    }
}

/// Any program, through the keyboard.
#[derive(Default)]
pub struct Keyboard {
    sight: Sight,
    hands: Hands,
    /// During a wait: the last look, and how many looks in a row matched it.
    still: (Option<Frame>, u32),
}

/// Matching looks in a row (one a wait slice) for the screen to count as
/// settled: a second of stillness, as `settle` asks, so a load's pause
/// between screens isn't taken for the end (mailbox #88).
const STILL_LOOKS: u32 = (1000 / super::machine::WAIT_SLICE.as_millis()) as u32;

impl Profile for Keyboard {
    type Act = KeyAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        talk(cfg, system_prompt_for(false, cfg.line_mode, cfg.dma, cfg.revise, &cfg.notes, true)) + super::context::IIGS
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        action_schema_mouse(cfg.dma, cfg.line_mode, cfg.revise, true)
    }

    async fn observe<E: Env>(&mut self, env: &mut E, _cfg: &Config, settle: bool) -> Result<Observation, String> {
        let (frame, mode, mut text) = self.sight.look(env, settle, true).await;
        // Unreadable (a driver that refuses READ_MEM): left out, not fatal.
        let rows = if shown(mode) { read_text_page(env, mode).await.ok() } else { None };
        text.push_str(&rows.map(|r| text_page_section(&r, mode)).unwrap_or_default());
        Ok(Observation { frame, text, blocking: None })
    }

    fn parse(&self, reply: &str, cfg: &Config) -> Result<Step<KeyAct>, String> {
        Hands::parse(reply, cfg, false)
    }

    fn describe(&self, act: &KeyAct) -> String { Hands::describe(act) }

    async fn execute<E: Env>(&mut self, env: &mut E, act: KeyAct) -> Result<Outcome, String> {
        self.hands.execute(env, act).await
    }

    async fn settled<E: Env>(&mut self, env: &mut E, first: bool) -> Option<&'static str> {
        if first { self.still = (None, 0); }
        // Without vision there is no screen to watch: settled at once.
        let Some(frame) = env.look().await.0 else { return Some("nothing to watch (no screen)") };
        let same = self.still.0.as_ref().is_some_and(|p| same_screen(p, &frame));
        self.still = (Some(frame), if same { self.still.1 + 1 } else { 1 });
        (self.still.1 > STILL_LOOKS).then_some("the screen settled")
    }
}

/// Applesoft BASIC: the listing and the run state read each step, and an
/// error on the text page blocks `done`.
#[derive(Default)]
pub struct Applesoft {
    sight: Sight,
    hands: Hands,
    /// During a wait: polls so far (it reads the card every 5th).
    polls: u32,
}

impl Profile for Applesoft {
    type Act = KeyAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        talk(cfg, system_prompt_for(true, cfg.line_mode, cfg.dma, cfg.revise, &cfg.notes, false)) + super::context::APPLESOFT
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        action_schema_mouse(cfg.dma, cfg.line_mode, cfg.revise, false)
    }

    async fn observe<E: Env>(&mut self, env: &mut E, _cfg: &Config, settle: bool) -> Result<Observation, String> {
        let (frame, mode, mut text) = self.sight.look(env, settle, false).await;
        // Messages print to the text page behind graphics, so it is read
        // unless super hi-res has left it stale.
        let rows = if mode & vmode::SHR == 0 { read_text_page(env, mode).await.ok() } else { None };
        text.push_str(&rows.as_ref().map(|r| text_page_section(r, mode)).unwrap_or_default());
        let p = applesoft_program(env).await?;
        // Let what was just typed take effect: a program that stops
        // within ~2 s (an error, say) is reported stopped, not running.
        let mut state = applesoft_state(env, rows.as_deref().unwrap_or(&[])).await?;
        for _ in 0..8 {
            if !state.starts_with("running") { break; }
            env.sleep(Duration::from_millis(250)).await;
            let rows = read_text_page(env, mode).await?;
            state = applesoft_state(env, &rows).await?;
        }
        // An error counts only once the program has stopped: one left on
        // screen under a running program is stale.
        let blocking = if state.starts_with("running") { None } else {
            let rows = read_text_page(env, mode).await?;
            rows.iter().rev().find(|l| l.contains("ERROR")).map(|l| l.trim()).map(|err| Blocking {
                problem: format!("not done: the text screen shows {err}"),
                note: format!("reported done, but not done: the text screen shows \"{err}\". Fix the program, RUN it, and check again."),
            })
        };
        text.push_str(&format!("MACHINE STATE:\nApplesoft: {state}\nProgram in memory (LIST):\n{}\n\n",
            if p.trim().is_empty() { "(none)" } else { p.trim_end() }));
        Ok(Observation { frame, text, blocking })
    }

    fn parse(&self, reply: &str, cfg: &Config) -> Result<Step<KeyAct>, String> {
        Hands::parse(reply, cfg, true)
    }

    fn describe(&self, act: &KeyAct) -> String { Hands::describe(act) }

    async fn execute<E: Env>(&mut self, env: &mut E, act: KeyAct) -> Result<Outcome, String> {
        self.hands.execute(env, act).await
    }

    async fn settled<E: Env>(&mut self, env: &mut E, first: bool) -> Option<&'static str> {
        // The input hook waiting for a key: at the ] prompt, or a program at
        // GET/INPUT, where the agent must act. Every 250 ms, one read: a
        // long wait mustn't bury the audit log (mailbox #88).
        if first { self.polls = 0; }
        self.polls += 1;
        if (self.polls - 1) % 5 != 0 { return None; }
        let waiting = read_mem(env, crate::pythia_host::WAITING as u32, 1).await.ok()?;
        (waiting.first() == Some(&0xFF)).then_some("Applesoft is waiting for a key (KSW: at ], GET/INPUT or the monitor)")
    }
}

/// Where the guest's mouse pointer is, in the screenshot's pixels: GS/OS
/// keeps it in the slot 4 mouse screen holes ($047C/$057C X, $04FC/$05FC Y)
/// in super hi-res pixels, 320-pixel units on a 320-mode line. None outside
/// super hi-res, or when it can't be read.
async fn guest_pointer<E: Env>(env: &mut E, mode: u8) -> Option<(u16, u16)> {
    use crate::video::{BORDER_X, BORDER_Y};
    if mode & vmode::SHR == 0 { return None; }
    let lo = read_mem(env, 0x047C, 0x81).await.ok()?; // $047C X lo .. $04FC Y lo
    let hi = read_mem(env, 0x057C, 0x81).await.ok()?;
    let (x, y) = (u16::from_le_bytes([*lo.first()?, *hi.first()?]), u16::from_le_bytes([*lo.get(0x80)?, *hi.get(0x80)?]));
    let scb = *read_mem(env, 0xE1_9D00 + y.min(199) as u32, 1).await.ok()?.first()?;
    let x = if scb & 0x80 != 0 { x } else { 2 * x };
    Some((BORDER_X as u16 + x, 2 * (BORDER_Y as u16 + y)))
}

/// Whether the display shows the text page (text, or mixed); super hi-res
/// leaves it stale.
fn shown(mode: u8) -> bool {
    mode & vmode::SHR == 0 && mode & (vmode::TEXT | vmode::MIXED) != 0
}

/// The TEXT PAGE section: shown text, or where messages print behind
/// graphics.
fn text_page_section(rows: &[String], mode: u8) -> String {
    let (label, body) = if mode & vmode::TEXT != 0 {
        ("TEXT PAGE (the exact characters on screen, read from memory):", text_block(rows))
    } else if mode & vmode::MIXED != 0 {
        ("TEXT PAGE (the 4 text lines below the graphics, read from memory):", text_block(&rows[20..]))
    } else {
        ("TEXT PAGE (not displayed now: graphics cover it; messages still print here):", text_block(rows))
    };
    format!("{label}\n{}\n\n", if body.is_empty() { "(blank)".into() } else { body })
}

/// READ_MEM through the card and the driver; the bytes it returned.
async fn read_mem<E: Env>(env: &mut E, addr: u32, len: u16) -> Result<Vec<u8>, String> {
    let (verdict, why, data) = env.propose(Action::ReadMem { addr, len }).await?;
    if verdict != 0 { return Err(format!("READ_MEM {addr:06X} refused (verdict {verdict}, reason {why})")); }
    Ok(data)
}

/// The Applesoft program in memory, listed (empty if there is none).
async fn applesoft_program<E: Env>(env: &mut E) -> Result<String, String> {
    use super::applesoft::{list, TXTTAB};
    let p = read_mem(env, TXTTAB, 4).await?;
    if p.len() < 4 { return Ok(String::new()); }
    let (start, end) = (u16::from_le_bytes([p[0], p[1]]), u16::from_le_bytes([p[2], p[3]]));
    if end <= start || end - start > 0x4000 { return Ok(String::new()); }
    let mut mem = Vec::new();
    while mem.len() < (end - start) as usize {
        let at = start as u32 + mem.len() as u32;
        let chunk = read_mem(env, at, ((end - start) as usize - mem.len()).min(200) as u16).await?;
        if chunk.is_empty() { break; }
        mem.extend(chunk);
    }
    Ok(list(&mem, start))
}

/// Applesoft's run state (CURLIN $75/$76: high byte $FF = direct mode) and
/// text page 1 as text: it holds error messages even while HGR hides it.
async fn applesoft_state<E: Env>(env: &mut E, rows: &[String]) -> Result<String, String> {
    let c = read_mem(env, 0x75, 2).await?;
    let waiting = read_mem(env, crate::pythia_host::WAITING as u32, 1).await?.first() == Some(&0xFF);
    let cv = read_mem(env, 0x25, 1).await?.first().copied().unwrap_or(0) as usize; // cursor row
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
async fn read_text_page<E: Env>(env: &mut E, mode: u8) -> Result<Vec<String>, String> {
    let page2 = mode & vmode::PAGE2 != 0 && mode & (vmode::TEXT | vmode::MIXED) != 0;
    let base = if page2 { 0x800 } else { 0x400 };
    async fn read<E: Env>(env: &mut E, bank: u32, base: usize) -> Result<Vec<u8>, String> {
        let mut page = Vec::new();
        while page.len() < 0x400 {
            page.extend(read_mem(env, bank << 16 | (base + page.len()) as u32, (0x400 - page.len()).min(200) as u16).await?);
        }
        Ok(page)
    }
    let main = read(env, 0xE0, base).await?;
    let aux = if mode & vmode::COL80 != 0 { Some(read(env, 0xE1, base).await?) } else { None };
    Ok(text_rows(&main, aux.as_deref(), page2))
}

fn key_name(k: u8) -> String {
    match k { 0x0D => "RETURN".into(), 0x03 => "CTRL-C".into(), 0x1B => "ESC".into(), b' ' => "SPACE".into(), c => (c as char).to_string() }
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


/// Run a session on `target`'s profile, as every backend does.
pub async fn run_target<E: Env>(m: &mut Machine, env: &mut E, target: Target, vision: bool) -> Result<(), String> {
    match target {
        Target::Palimpsest => {
            let mut p = super::palimpsest::Palimpsest::new(vision).with_budget(m.cfg.budget());
            m.run(env, &mut p).await
        }
        Target::Applesoft => m.run(env, &mut Applesoft::default()).await,
        Target::Keyboard => m.run(env, &mut Keyboard::default()).await,
    }
}

/// The training log's name for a target.
pub fn target_name(target: Target) -> &'static str {
    match target { Target::Palimpsest => "palimpsest", Target::Applesoft => "applesoft", Target::Keyboard => "keyboard" }
}

/// How a finished session ended, for the host. Its words go through
/// model_text, as every line the host shows does (mailbox #33).
pub fn session_end(m: &Machine) -> SessionEnd {
    let why = super::machine::model_text(&m.transitions.last().map(|t| t.why.clone()).unwrap_or_default());
    match m.state {
        State::Done => SessionEnd::Done(why),
        State::Interrupted => SessionEnd::Interrupted,
        _ => SessionEnd::Failed(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot::pythia::context;

    #[test]
    fn each_mediated_profile_says_what_machine_it_drives() {
        // Design P7 (2): a short note on the machine, after everything else.
        let cfg = Config { notes: "Infocom parser.".into(), ..Config::default() };
        let k = Keyboard::default().system_prompt(&cfg);
        assert!(k.ends_with(context::IIGS), "{k}");
        let a = Applesoft::default().system_prompt(&cfg);
        assert!(a.ends_with(context::APPLESOFT), "{a}");
    }

    #[test]
    fn in_a_conversation_done_hands_the_machine_back_rather_than_ending_for_good() {
        let talk = Config { conversation: true, ..Config::default() };
        for (with, without) in [
            (Keyboard::default().system_prompt(&talk), Keyboard::default().system_prompt(&Config::default())),
            (Applesoft::default().system_prompt(&talk), Applesoft::default().system_prompt(&Config::default())),
        ] {
            assert!(without.contains("It ends the session for good") && without.contains("nothing resumes it"), "unchanged without: {without}");
            assert!(!with.contains("for good") && !with.contains("nothing resumes it"), "{with}");
            assert!(with.contains("- do \"done\": hand the machine to the user"), "{with}");
            assert!(with.contains("to ask a question"), "it may hand back to ask: {with}");
        }
    }
}

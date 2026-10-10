//! The keyboard targets: `Keyboard` (any program) and `Applesoft`. Both act
//! through keys, plus peek and poke with DMA; Applesoft also reads its
//! program and run state each step.

use std::time::Duration;

use crate::agent_panel::Kind;
use crate::slot::vmode;

use super::http::{action_schema_with, display_name, parse_with, screen_change, system_prompt_for, text_block, text_rows, Frame, Step as Parsed};
use super::machine::{Blocking, Config, Env, Observation, Outcome, Profile, Step};
use super::Action;

/// What only a keyboard target does: everything else is the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyAct {
    Keys(Vec<u8>),
    /// Read `len` bytes at a 24-bit address (mediated READ_MEM).
    Peek(u32, u16),
    /// Write bytes at an address by DMA (needs the switch and the grant).
    Poke(u32, Vec<u8>),
}

/// Consecutive stuck-key rewinds before the failure is kept in the history.
pub const REWINDS: u32 = 3;

/// The part both keyboard profiles share: parsing into the machine's steps
/// and carrying out keys, peek and poke.
#[derive(Default)]
struct Hands {
    rewinds: u32,
}

impl Hands {
    fn parse(reply: &str, cfg: &Config, applesoft: bool) -> Result<Step<KeyAct>, String> {
        Ok(match parse_with(reply, cfg.line_mode, applesoft)? {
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
        }
    }

    fn execute(&mut self, env: &mut dyn Env, act: KeyAct) -> Result<Outcome, String> {
        match act {
            KeyAct::Peek(addr, len) => {
                let line = match read_mem(env, addr, len) {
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
                    env.sleep(Duration::from_millis(100)); // a few frames for the bus
                    let now = read_mem(env, addr, data.len() as u16).unwrap_or_default();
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
                    let (verdict, why, _) = env.propose(Action::KeyInject(k))?;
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
    /// display mode, and the SCREEN section.
    fn look(&mut self, env: &mut dyn Env, settle: bool) -> (Option<Frame>, u8, String) {
        if settle { env.settle(); }
        let (frame, mode) = env.look();
        let change = frame.as_ref().and_then(|f| screen_change(self.last_frame.as_ref(), f));
        self.last_frame = frame.clone();
        let mut text = String::new();
        if frame.is_some() {
            text.push_str(&format!("SCREEN (the attached image, as it is now):\nDisplay: {}\n", display_name(mode)));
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
}

impl Profile for Keyboard {
    type Act = KeyAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        system_prompt_for(false, cfg.line_mode, cfg.dma, cfg.revise, &cfg.notes)
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        action_schema_with(cfg.dma, cfg.line_mode, cfg.revise)
    }

    fn observe(&mut self, env: &mut dyn Env, _cfg: &Config, settle: bool) -> Result<Observation, String> {
        let (frame, mode, mut text) = self.sight.look(env, settle);
        // Unreadable (a driver that refuses READ_MEM): left out, not fatal.
        let rows = if shown(mode) { read_text_page(env, mode).ok() } else { None };
        text.push_str(&rows.map(|r| text_page_section(&r, mode)).unwrap_or_default());
        Ok(Observation { frame, text, blocking: None })
    }

    fn parse(&self, reply: &str, cfg: &Config) -> Result<Step<KeyAct>, String> {
        Hands::parse(reply, cfg, false)
    }

    fn describe(&self, act: &KeyAct) -> String { Hands::describe(act) }

    fn execute(&mut self, env: &mut dyn Env, act: KeyAct) -> Result<Outcome, String> {
        self.hands.execute(env, act)
    }
}

/// Applesoft BASIC: the listing and the run state read each step, and an
/// error on the text page blocks `done`.
#[derive(Default)]
pub struct Applesoft {
    sight: Sight,
    hands: Hands,
}

impl Profile for Applesoft {
    type Act = KeyAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        system_prompt_for(true, cfg.line_mode, cfg.dma, cfg.revise, &cfg.notes)
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        action_schema_with(cfg.dma, cfg.line_mode, cfg.revise)
    }

    fn observe(&mut self, env: &mut dyn Env, _cfg: &Config, settle: bool) -> Result<Observation, String> {
        let (frame, mode, mut text) = self.sight.look(env, settle);
        // Messages print to the text page behind graphics, so it is read
        // unless super hi-res has left it stale.
        let rows = if mode & vmode::SHR == 0 { read_text_page(env, mode).ok() } else { None };
        text.push_str(&rows.as_ref().map(|r| text_page_section(r, mode)).unwrap_or_default());
        let p = applesoft_program(env)?;
        // Let what was just typed take effect: a program that stops
        // within ~2 s (an error, say) is reported stopped, not running.
        let mut state = applesoft_state(env, rows.as_deref().unwrap_or(&[]))?;
        for _ in 0..8 {
            if !state.starts_with("running") { break; }
            env.sleep(Duration::from_millis(250));
            let rows = read_text_page(env, mode)?;
            state = applesoft_state(env, &rows)?;
        }
        // An error counts only once the program has stopped: one left on
        // screen under a running program is stale.
        let blocking = if state.starts_with("running") { None } else {
            let rows = read_text_page(env, mode)?;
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

    fn execute(&mut self, env: &mut dyn Env, act: KeyAct) -> Result<Outcome, String> {
        self.hands.execute(env, act)
    }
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
fn read_mem(env: &mut dyn Env, addr: u32, len: u16) -> Result<Vec<u8>, String> {
    let (verdict, why, data) = env.propose(Action::ReadMem { addr, len })?;
    if verdict != 0 { return Err(format!("READ_MEM {addr:06X} refused (verdict {verdict}, reason {why})")); }
    Ok(data)
}

/// The Applesoft program in memory, listed (empty if there is none).
fn applesoft_program(env: &mut dyn Env) -> Result<String, String> {
    use super::applesoft::{list, TXTTAB};
    let p = read_mem(env, TXTTAB, 4)?;
    if p.len() < 4 { return Ok(String::new()); }
    let (start, end) = (u16::from_le_bytes([p[0], p[1]]), u16::from_le_bytes([p[2], p[3]]));
    if end <= start || end - start > 0x4000 { return Ok(String::new()); }
    let mut mem = Vec::new();
    while mem.len() < (end - start) as usize {
        let at = start as u32 + mem.len() as u32;
        let chunk = read_mem(env, at, ((end - start) as usize - mem.len()).min(200) as u16)?;
        if chunk.is_empty() { break; }
        mem.extend(chunk);
    }
    Ok(list(&mem, start))
}

/// Applesoft's run state (CURLIN $75/$76: high byte $FF = direct mode) and
/// text page 1 as text: it holds error messages even while HGR hides it.
fn applesoft_state(env: &mut dyn Env, rows: &[String]) -> Result<String, String> {
    let c = read_mem(env, 0x75, 2)?;
    let waiting = read_mem(env, crate::pythia_host::WAITING as u32, 1)?.first() == Some(&0xFF);
    let cv = read_mem(env, 0x25, 1)?.first().copied().unwrap_or(0) as usize; // cursor row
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
fn read_text_page(env: &mut dyn Env, mode: u8) -> Result<Vec<String>, String> {
    let page2 = mode & vmode::PAGE2 != 0 && mode & (vmode::TEXT | vmode::MIXED) != 0;
    let base = if page2 { 0x800 } else { 0x400 };
    let mut read = |bank: u32| -> Result<Vec<u8>, String> {
        let mut page = Vec::new();
        while page.len() < 0x400 {
            page.extend(read_mem(env, bank << 16 | (base + page.len()) as u32, (0x400 - page.len()).min(200) as u16)?);
        }
        Ok(page)
    };
    let main = read(0xE0)?;
    let aux = if mode & vmode::COL80 != 0 { Some(read(0xE1)?) } else { None };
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

//! Honeycrisp in the browser: the wasm-bindgen API the page drives.

pub mod keys;
mod parity;

use honeycrisp::agent_panel::Kind;
use honeycrisp::crt::{Age, Crt, Monitor};
use honeycrisp::pythia_host::{Session, Target, Tick};
use honeycrisp::slot::pythia::link::{link, Driver, Settings};
use honeycrisp::slot::pythia::wire::Params;
use honeycrisp::frontend::{to_buffer, Pacer, SelfTest};
use honeycrisp::machine::Machine;
use honeycrisp::video::{FB_H, FB_W};
use wasm_bindgen::prelude::*;

/// `keys::key_event` for JS: the byte, plus $100 if it came from the
/// keypad; -1 for a key the IIgs doesn't have.
#[wasm_bindgen(js_name = keyEvent)]
pub fn key_event(key: &str, code: &str, mods: u8) -> i32 {
    keys::key_event(key, code, mods).map_or(-1, |(c, keypad)| c as i32 | (keypad as i32) << 8)
}

/// The emulator's own 5x7 glyphs (`font.txt`) for $20-$7F, 7 rows each,
/// bit 4 = leftmost column: the page draws its type with them.
#[wasm_bindgen]
pub fn font() -> Vec<u8> {
    let f = honeycrisp::video::Font::load();
    (0x20..0x80u8).flat_map(|c| (0..7).map(move |r| (c, r))).map(|(c, r)| f.row(c, r) >> 1 & 0x1F).collect()
}

/// The parity report (see `parity`): the same text on every target.
#[wasm_bindgen]
pub fn parity_report() -> Result<String, String> {
    parity::report()
}

/// What the page offers, by the core's own names (as the CLI takes them)
/// and labels, as JSON: monitors, ages, crt_faults, audio_faults (each a
/// list of [name, label]), the audio rate and prefill in samples, this version (the disk
/// library checks a disk's `needs` against it), and `accel`, the
/// accelerator catalog (`accel::catalog::json`) the Preferences build from.
#[wasm_bindgen]
pub fn catalog() -> String {
    let list = |items: Vec<(&str, &str)>| {
        let v: Vec<String> = items.iter().map(|(n, l)| format!("[\"{n}\",\"{l}\"]")).collect();
        format!("[{}]", v.join(","))
    };
    format!(
        "{{\"monitors\":{},\"ages\":{},\"crt_faults\":{},\"audio_faults\":{},\"rate\":{},\"prefill\":{},\"version\":\"{}\",\"accel\":{}}}",
        list(Monitor::ALL.iter().map(|m| (m.name(), m.label())).collect()),
        list(Age::ALL.iter().map(|a| (a.name(), a.label())).collect()),
        list(honeycrisp::crt::Fault::ALL.iter().map(|f| (f.name(), f.label())).collect()),
        list(honeycrisp::amp::AudioFault::ALL.iter().map(|f| (f.name(), f.label())).collect()),
        honeycrisp::sound::OUT_RATE,
        honeycrisp::frontend::PREFILL,
        env!("CARGO_PKG_VERSION"),
        honeycrisp::accel::catalog::json(),
    )
}

/// The board editor's parts, fields and contacts (`board::KINDS`).
#[wasm_bindgen]
pub fn board_catalog() -> String {
    honeycrisp::board::catalog_json()
}

/// A broken board rolled from `seed`, as profile JSON: the board the
/// desktop launcher rolls from the same seed.
#[wasm_bindgen]
pub fn board_random(seed: f64) -> String {
    honeycrisp::board::Profile::random(seed as u64).to_json()
}

/// Check a profile and say where each fault is, as a JSON list of strings.
#[wasm_bindgen]
pub fn board_describe(json: &str) -> Result<String, String> {
    let p = honeycrisp::board::Profile::from_json(json)?;
    Ok(serde_json::to_string(&p.faults.iter().map(|f| f.site.describe()).collect::<Vec<_>>()).expect("strings serialize"))
}

/// New Blank Disk: a formatted ProDOS volume named `name`, `kb` 140
/// (5.25") or 800 (3.5"), dated `unix_secs` (the page's clock), as a `.po`
/// image, holding only an empty name map (PYNAMES) so Threadsnake can
/// write any Python name to it. The disk tool's builder (prodos::blank_at),
/// not a copy.
#[wasm_bindgen]
pub fn blank_volume(name: &str, kb: u32, unix_secs: f64) -> Result<Vec<u8>, String> {
    use honeycrisp::prodos::{blank_at, prodos_stamp, BLOCKS_140K, BLOCKS_800K};
    let blocks = match kb {
        140 => BLOCKS_140K,
        800 => BLOCKS_800K,
        _ => return Err(format!("a blank disk is 140K or 800K, not {kb}K")),
    };
    blank_at(name, blocks, prodos_stamp(unix_secs as i64))
}

/// New Blank Hard Disk's sizes, as JSON: [{label, blocks, parts}], the
/// default first-class (`default: true`). The core's presets (scsi::apm).
#[wasm_bindgen]
pub fn hd_presets() -> String {
    use honeycrisp::scsi::apm::{blank_layout, DEFAULT_PRESET, PRESETS};
    let v: Vec<serde_json::Value> = PRESETS.iter().enumerate().map(|(i, (label, blocks))| serde_json::json!({
        "label": label, "blocks": blocks, "parts": blank_layout(*blocks).len(), "default": i == DEFAULT_PRESET,
    })).collect();
    serde_json::Value::Array(v).to_string()
}

/// The activity lights' bits (crate::leds::Leds), as JSON: {disk525,
/// disk35, hd_shift, modem, panel: [[name, bit], ...] left to right}.
#[wasm_bindgen]
pub fn led_layout() -> String {
    use honeycrisp::leds::Leds;
    serde_json::json!({
        "disk525": Leds::DISK525, "disk35": Leds::DISK35, "hd_shift": Leds::HD_SHIFT, "modem": Leds::MODEM,
        "panel": Leds::PANEL.iter().map(|(b, n)| serde_json::json!([n, b])).collect::<Vec<_>>(),
    }).to_string()
}

/// Preferences > Drive Sound's places, as JSON: [{name, label, default}].
#[wasm_bindgen]
pub fn drive_places() -> String {
    use honeycrisp::scsi::room::Place;
    let v: Vec<serde_json::Value> = Place::ALL.iter().map(|p| serde_json::json!({
        "name": p.name(), "label": p.label(), "default": *p == Place::default(),
    })).collect();
    serde_json::Value::Array(v).to_string()
}

/// New Blank Hard Disk: an .hda of `blocks` (Apple Partition Map, ProDOS
/// partitions of at most 65,535 blocks), the partitions named `names`
/// (comma-separated, one per partition), dated `unix_secs`.
#[wasm_bindgen]
pub fn blank_hd(blocks: u32, names: &str, unix_secs: f64) -> Result<Vec<u8>, String> {
    let names: Vec<&str> = names.split(',').map(str::trim).collect();
    honeycrisp::scsi::apm::blank(blocks, &names, honeycrisp::prodos::prodos_stamp(unix_secs as i64))
}

/// What a hard-disk file is: "hda" (partitioned), "raw" (no partition
/// map, no ProDOS volume: attached as it is), "hdv" or "2mg"; or why it
/// can't be one.
#[wasm_bindgen]
pub fn hd_format(bytes: Vec<u8>) -> Result<String, String> {
    honeycrisp::scsi::apm::format_of(&bytes).map(str::to_string)
}

/// One machine and its monitor. Errors reach JS as thrown strings.
#[wasm_bindgen]
pub struct Emulator {
    m: Machine,
    crt: Crt,
    /// The monitor's picture, FB_W x 2*FB_H.
    screen: Vec<u32>,
    /// `screen` as RGBA bytes, for `ImageData` straight from wasm memory.
    rgba: Vec<u8>,
    self_test: SelfTest,
    /// The page's modifier keys ($C025 bits), applied each frame.
    mods: u8,
    /// Each drive's file as loaded, for saving it back in its own format.
    files: [Option<Vec<u8>>; 2],
    /// Relative mouse movement not yet sent (half a line down per point).
    frac: (f64, f64),
    pacer: Pacer,
    /// Button edges not yet sent to the guest (see `mouse_button`).
    buttons: std::collections::VecDeque<bool>,
    /// The built-in ROM is running (Applesoft needs Apple's).
    palimpsest: bool,
    /// The Pythia card's agent, once the card is in (`insert_pythia`).
    pythia: Option<Driver>,
    /// The agent session running, if any.
    session: Option<Session>,
    /// The session's target, for handing the keyboard back after a take-over.
    agent_target: Target,
    /// The user's take-over (design P7 (3)): asked for, and the machine's
    /// keyboard and mouse handed over (once the agent holds).
    take_want: bool,
    taken: bool,
    /// Lines for the page's Pythia window, oldest first.
    panel: Vec<(Kind, String)>,
    /// How the last session ended ("" while none has).
    status: String,
    /// The model call the page took, until it reads the body.
    body: Option<String>,
    /// The modem's page end, while the modem is on (`set_modem`).
    modem: Option<honeycrisp::modem::pipe::PipeHost>,
    /// Certificates pinned this visit (`modem_pin`), kept across the
    /// modem's switching; never saved.
    pins: honeycrisp::modem::tls::Pins,
    /// The body of the fetch the page last took (`modem_fetch_body`).
    fetch_body: Option<(u64, Vec<u8>)>,
    /// The destination policy's deny list for this visit (`modem_deny`),
    /// as the desktop's --modem-deny; empty by default; never saved.
    policy: honeycrisp::modem::policy::Policy,
    /// The SCSI card's ROM, once chosen (`set_scsi_rom`): the card itself
    /// goes in with the first hard disk (mailbox #24.2).
    scsi_rom: Option<Vec<u8>>,
    /// The hard disks' sound, 0-100% (`set_drive_volume`), kept for the
    /// card, which goes in with the first hard disk.
    drive_volume: u8,
    /// Where they're heard from (`set_drive_place`), kept the same way.
    drive_place: honeycrisp::scsi::room::Place,
    /// The activity lights of every frame run since the page last asked
    /// (`leds`), OR'd: crate::leds::Leds bits.
    leds: u32,
}

/// Frames run per tick, beyond the paced ones, while booting to Applesoft.
const BOOT_FRAMES_PER_TICK: u32 = 32;

/// A run's settings from the page's config (`agent_start`).
fn settings_from(target: Target, c: &serde_json::Value) -> Result<Settings, String> {
    let text = |k: &str| c[k].as_str().unwrap_or("").to_string();
    let params = Params::parse(&text("temperature"), &text("top_p"), &text("max_tokens"), &text("seed"))?;
    Ok(Settings {
        model: text("model"), params, reasoning: text("reasoning"), user: text("user"),
        max_steps: c["max_steps"].as_u64().unwrap_or(honeycrisp::slot::pythia::machine::DEFAULT_STEPS as u64).clamp(1, 5000) as usize, target, vision: true,
        // A session is a conversation (Maddy, 2026-10-18): done hands back.
        conversation: c["conversation"].as_bool().unwrap_or(true),
        context_tokens: c["context_tokens"].as_u64().unwrap_or(honeycrisp::slot::pythia::budget::DEFAULT_TOKENS as u64).clamp(1_000, 10_000_000) as usize,
    })
}

/// The slot the Pythia card goes in, as on the desktop.
const PYTHIA_SLOT: u8 = 4;

fn kind_name(k: Kind) -> &'static str {
    match k { Kind::Thought => "thought", Kind::Action => "action", Kind::Problem => "problem", Kind::End => "end", Kind::Info => "info", Kind::State => "state" }
}

#[wasm_bindgen]
impl Emulator {
    /// `rom`: a 128 or 256 KB dump, or None for the built-in Palimpsest.
    /// `unix_secs` sets the battery clock (wasm has no clock of its own).
    #[wasm_bindgen(constructor)]
    pub fn new(rom: Option<Vec<u8>>, ram_kb: u32, unix_secs: f64) -> Result<Emulator, String> {
        let palimpsest = rom.is_none();
        let mut m = Machine::new(honeycrisp::frontend::rom_from_bytes(rom)?, (ram_kb as usize / 64).max(2));
        m.sys.rtc.set_unix_time(unix_secs as i64);
        Ok(Emulator {
            m, crt: Crt::new(Monitor::default()), screen: vec![0; FB_W * FB_H * 2], rgba: vec![255; FB_W * FB_H * 2 * 4],
            self_test: SelfTest::new(false), mods: 0, files: [None, None], frac: (0.0, 0.0), pacer: Pacer::default(), buttons: Default::default(),
            palimpsest, pythia: None, session: None, agent_target: Target::Palimpsest, take_want: false, taken: false, panel: Vec::new(), status: String::new(), body: None, modem: None, pins: Default::default(), fetch_body: None, policy: Default::default(), scsi_rom: None, drive_volume: honeycrisp::slot::scsi::DEFAULT_DRIVE_VOLUME, drive_place: Default::default(), leds: 0,
        })
    }

    /// Drive 0 or 1: an 800 KB 3.5" or 140 KB 5.25" image, bare or 2IMG.
    pub fn insert_disk(&mut self, drive: usize, bytes: Vec<u8>, name: &str) -> Result<(), String> {
        if drive > 1 { return Err(format!("no drive {drive}")); }
        self.m.insert_disk(drive, &bytes, name)?;
        self.files[drive] = Some(bytes);
        Ok(())
    }

    /// The Apple II SCSI Card's ROM (341-0437-A, 16K): kept for the card,
    /// which goes in with the first hard disk.
    pub fn set_scsi_rom(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.len() != honeycrisp::slot::scsi::ROM_SIZE {
            return Err(format!("the SCSI card's ROM is 16K; this is {} bytes", bytes.len()));
        }
        self.scsi_rom = Some(bytes);
        Ok(())
    }

    /// A hard disk at SCSI ID `id` (0-6): the card goes into slot 7 with
    /// the first one. Only before the machine has touched the card (at
    /// power on): a drive changes only with the power off (#54.1), so the
    /// page queues a change and restarts.
    pub fn attach_hd(&mut self, id: u8, bytes: Vec<u8>) -> Result<(), String> {
        if let Some(card) = self.m.scsi_mut() { return card.attach(id, bytes); }
        let rom = self.scsi_rom.clone().ok_or("choose the SCSI card's ROM (341-0437-A) first")?;
        self.m.fit_scsi(honeycrisp::slot::scsi::DEFAULT_SLOT, rom, vec![(id, bytes)])?;
        self.set_drive_volume(self.drive_volume);
        if let Some(c) = self.m.scsi_mut() { c.set_drive_place(self.drive_place); }
        Ok(())
    }

    /// Where the hard disks are heard from, by name (`drive_places`), now
    /// and for a card yet to go in.
    pub fn set_drive_place(&mut self, name: &str) -> Result<(), String> {
        self.drive_place = name.parse()?;
        if let Some(c) = self.m.scsi_mut() { c.set_drive_place(self.drive_place); }
        Ok(())
    }

    pub fn drive_place(&self) -> String {
        self.drive_place.name().into()
    }

    /// The hard disks' sound (seeks, spindle), 0-100% (50 by default: as
    /// tuned; 0: off), now and for a card yet to go in.
    pub fn set_drive_volume(&mut self, pct: u8) {
        self.drive_volume = pct.min(100);
        if let Some(c) = self.m.scsi_mut() { c.set_drive_volume(self.drive_volume); }
    }

    pub fn drive_volume(&self) -> u8 {
        self.drive_volume
    }

    /// The SCSI IDs holding a disk, in order (none: no card).
    pub fn hd_ids(&mut self) -> Vec<u8> {
        self.m.scsi_mut().map_or(Vec::new(), |c| c.ids())
    }

    /// Take the hard disk at `id` off the card: refused once the machine
    /// has touched the card (#54.1).
    pub fn detach_hd(&mut self, id: u8) -> Result<(), String> {
        self.m.scsi_mut().ok_or("no hard disk is attached")?.detach(id)
    }

    /// Whether the guest has changed the hard disk at `id` since it was
    /// attached or last saved.
    pub fn hd_dirty(&mut self, id: u8) -> bool {
        self.m.scsi_mut().is_some_and(|c| c.dirty(id))
    }

    /// The hard disk at `id` as a file to save, in the form it came in (an
    /// .hdv stays an .hdv); it's clean from here.
    pub fn hd_image(&mut self, id: u8) -> Option<Vec<u8>> {
        self.m.scsi_mut()?.save(id)?.ok()
    }

    pub fn eject(&mut self, drive: usize) {
        if drive > 1 { return; }
        self.m.sys.iwm.drives35[drive].disk = None;
        self.m.sys.iwm.disks[drive] = None;
        self.files[drive] = None;
    }

    /// The disk in `drive` as a file to save: its current contents, in the
    /// loaded file's format (a 2IMG keeps its header).
    pub fn disk_image(&mut self, drive: usize) -> Option<Vec<u8>> {
        let img = self.m.disk_image(drive)?;
        match &self.files[drive] {
            Some(old) => honeycrisp::machine::splice_image(old, img).ok(),
            None => Some(img),
        }
    }

    /// Fit an accelerator card by spec (`none`, `MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]`, `accel::from_spec`):
    /// the page calls it right after power on, like the RAM size. The card
    /// and the machine power up together (a reset).
    pub fn set_accel(&mut self, spec: &str) -> Result<(), String> {
        let card = honeycrisp::accel::from_spec(spec)?;
        self.m.set_accel(card);
        Ok(())
    }

    /// The fitted card for the status line ("ZipGSX 8 MHz 8K"), or "".
    pub fn accel_status(&self) -> String {
        self.m.accel_status().unwrap_or_default()
    }

    /// Reset (F12): a running agent is killed first, as on the desktop.
    pub fn reset(&mut self) {
        self.agent_kill();
        self.m.reset();
    }

    // ---- The modem (docs/design/honeycrisp-modem.md, U4) ----------------
    //
    // The page does the I/O: it takes each dial, opens a WebSocket (to the
    // user's relay, with the token added there, or to a wss:// service),
    // and trades bytes by the dial's id. The token never enters here.

    /// Switch the modem on the modem port on or off (host state only: the
    /// guest can't). Off hangs up; the page closes its own sockets.
    pub fn set_modem(&mut self, on: bool) {
        if on == self.modem.is_some() { return; }
        if on {
            // TLS in the core (design Part 2b): the page and the relay only
            // ever carry ciphertext for a tls:// call.
            let (pipe, host) = honeycrisp::modem::pipe::pipe();
            let tls = honeycrisp::modem::tls::Tls::new(pipe, honeycrisp::modem::tls::Trust::new(self.pins.clone()));
            // https:// is fetch mode: the page's fetch makes it (U9); a
            // pinned host refuses it (fetch can't use a pin).
            let https = honeycrisp::modem::https::Https::new(tls, Some(self.pins.clone()));
            let mut modem = honeycrisp::modem::Modem::new(Box::new(https));
            // The policy before anything reaches the page (audit F3).
            modem.set_policy(self.policy.clone());
            self.m.sys.modem = Some(modem);
            self.modem = Some(host);
        } else {
            if let Some(m) = self.m.sys.modem.as_mut() { m.power_cycle("modem off"); }
            self.m.sys.modem = None;
            self.modem = None;
        }
    }

    /// Pin a certificate for `host` (the page's, from the user: host
    /// only, this visit only): a tls:// call to that name then trusts
    /// exactly this certificate (its DER) and nothing else, as the
    /// desktop's --modem-pin. Logged.
    pub fn modem_pin(&mut self, host: &str, pem: &str) -> Result<(), String> {
        let host = host.trim();
        if host.is_empty() || host.contains(['/', ' ', ':']) { return Err(format!("{host:?}: a host name, no port or scheme")); }
        self.pins.add_pem(host, pem.as_bytes())?;
        if let Some(m) = self.m.sys.modem.as_mut() { m.note(&format!("pinned a certificate for {host}")); }
        Ok(())
    }

    /// Addresses the modem never dials, as the desktop's --modem-deny
    /// (`ip[/prefix][:port]`, comma-separated; "" for none, the default:
    /// anything reachable): the page's, host only, this visit only. Logged.
    pub fn modem_deny(&mut self, list: &str) -> Result<(), String> {
        let p = honeycrisp::modem::policy::Policy::parse(list)?;
        self.policy = p.clone();
        if let Some(m) = self.m.sys.modem.as_mut() {
            m.set_policy(p);
            m.note(&format!("refusing: {}", if list.trim().is_empty() { "nothing" } else { list.trim() }));
        }
        Ok(())
    }

    pub fn modem_on(&self) -> bool {
        self.modem.is_some()
    }

    /// A dial for the page, as JSON {id, scheme: "tcp"|"tls"|"ws", host,
    /// port, url}; "" when there's none.
    pub fn modem_dial(&mut self) -> String {
        let Some((id, t)) = self.modem.as_ref().and_then(|h| h.take_dial()) else { return String::new() };
        let scheme = match t.scheme { honeycrisp::modem::Scheme::Tcp => "tcp", honeycrisp::modem::Scheme::Tls => "tls", honeycrisp::modem::Scheme::Ws => "ws", honeycrisp::modem::Scheme::Https => "https" };
        serde_json::json!({"id": id, "scheme": scheme, "host": t.host, "port": t.port, "url": t.url}).to_string()
    }

    /// A fetch for the page (fetch mode, U9), as JSON {id, url, method,
    /// headers: [[name, value]]} (headers already filtered); "" when none.
    /// Its body is `modem_fetch_body(id)`. The page fetches it with
    /// credentials omitted, no referrer, mode cors, redirects followed.
    pub fn modem_fetch(&mut self) -> String {
        let Some((id, url, req)) = self.modem.as_ref().and_then(|h| h.take_fetch()) else { return String::new() };
        let json = serde_json::json!({"id": id, "url": url, "method": req.method, "headers": req.headers});
        self.fetch_body = Some((id, req.body));
        json.to_string()
    }

    /// The body of the fetch `modem_fetch` gave.
    pub fn modem_fetch_body(&mut self, id: f64) -> Vec<u8> {
        match self.fetch_body.take() { Some((i, b)) if i == id as u64 => b, _ => Vec::new() }
    }

    /// The page's fetch answered: the status, the headers it could see
    /// (JSON [[name, value]]), the decoded body, and the final URL ("" if
    /// no redirect).
    pub fn modem_fetched(&mut self, id: f64, status: u16, headers: &str, body: Vec<u8>, final_url: &str) {
        let headers: Vec<(String, String)> = serde_json::from_str(headers).unwrap_or_default();
        let r = honeycrisp::modem::https::Response { status, reason: String::new(), headers, body };
        let final_url = (!final_url.is_empty()).then(|| final_url.to_string());
        if let Some(h) = &self.modem { h.fetched(id as u64, r, final_url); }
    }

    /// A call the page should close, or -1.
    pub fn modem_close(&mut self) -> f64 {
        self.modem.as_ref().and_then(|h| h.take_close()).map_or(-1.0, |id| id as f64)
    }

    /// Bytes to send on call `id`.
    pub fn modem_out(&mut self, id: f64) -> Vec<u8> {
        self.modem.as_ref().map_or(Vec::new(), |h| h.take_out(id as u64))
    }

    /// Call `id` is up; `addr` is where the relay connected ("": unknown).
    pub fn modem_connected(&mut self, id: f64, addr: &str) {
        if let Some(h) = &self.modem { h.connected(id as u64, addr); }
    }

    pub fn modem_data(&mut self, id: f64, bytes: &[u8]) {
        if let Some(h) = &self.modem { h.data(id as u64, bytes); }
    }

    pub fn modem_closed(&mut self, id: f64) {
        if let Some(h) = &self.modem { h.closed(id as u64); }
    }

    /// The call failed: `refused` answers BUSY, else NO CARRIER, with
    /// `detail` the reason ATI shows.
    pub fn modem_failed(&mut self, id: f64, refused: bool, detail: &str) {
        if let Some(h) = &self.modem { h.failed(id as u64, refused, detail); }
    }

    /// Every call this visit, oldest first, as JSON: [{target, addr,
    /// result, sent, received, ended, trust: "roots"|"pin"|"none"|null}]
    /// (mailbox #9 R1, #12: the
    /// page lists them; the log is the record of where calls went).
    pub fn modem_log(&self) -> String {
        let calls: Vec<serde_json::Value> = self.m.sys.modem.as_ref().map_or(Vec::new(), |m| m.log().iter().map(|c| serde_json::json!({
            "target": c.target, "addr": c.addr, "result": c.result, "sent": c.sent, "received": c.received, "ended": c.ended, "trust": c.trust.map(|t| t.name()), "http": c.http,
        })).collect());
        serde_json::Value::Array(calls).to_string()
    }

    /// The modem's log lines since the last call, one a line.
    pub fn modem_notes(&mut self) -> String {
        self.m.sys.modem.as_mut().map_or(String::new(), |m| m.take_notes().join("\n"))
    }

    /// Control-Command-Option-Reset: the ROM's self-test.
    pub fn self_test(&mut self) {
        self.self_test.trigger();
    }

    /// One keystroke, as `keys::key_event` gives it.
    pub fn key(&mut self, ascii: u8) {
        self.m.sys.adb.key_down(ascii);
        self.m.sys.adb.key_up();
    }

    /// The last key is still in the latch, unread by the guest: the next
    /// would replace it (a phone's burst of typing waits on this).
    pub fn key_waiting(&self) -> bool {
        self.m.sys.adb.kbd & 0x80 != 0
    }

    /// `adb::modkey` bits held now (KEYPAD included while a keypad key is).
    pub fn set_modifiers(&mut self, bits: u8) {
        self.mods = bits;
        self.m.sys.adb.modifiers = bits;
    }

    /// Character keys held down (the any-key-down flag and auto-repeat).
    pub fn set_keys_down(&mut self, n: u32) {
        self.m.sys.adb.keys_down = n;
    }

    /// The pointer at (`x`, `y`) on a `w` x `h` canvas showing the picture
    /// letterboxed: steer the guest's pointer there.
    pub fn mouse_to(&mut self, x: f32, y: f32, w: u32, h: u32, button: bool) {
        let (bx, by) = to_buffer(x, y, w as usize, h as usize, FB_W, 2 * FB_H);
        let button = self.button(button);
        self.m.mouse_to(bx as i32, (by / 2) as i32, button);
        self.delivered();
    }

    /// Pointer Lock: raw movement in canvas points, 1 point = 1 pixel
    /// across, half a line down (as the desktop's capture).
    pub fn mouse_move(&mut self, dx: f64, dy: f64, button: bool) {
        let button = self.button(button);
        self.frac = (dx + self.frac.0, dy * 0.5 + self.frac.1);
        let adb = &mut self.m.sys.adb;
        // A new button state waits for the guest to read the last report;
        // the movement waits with it.
        if button != adb.mouse_button() && !adb.mouse_idle() { return; }
        let (ix, iy) = (self.frac.0.trunc(), self.frac.1.trunc());
        self.frac = (self.frac.0 - ix, self.frac.1 - iy);
        if ix != 0.0 || iy != 0.0 || button != adb.mouse_button() {
            adb.mouse_move(ix as i32, iy as i32, button);
        }
        self.delivered();
    }

    /// A button edge, as the page saw it. Edges queue and go out one per
    /// mouse report the guest has read: a press and release inside one
    /// display tick (a trackpad tap, a fast double-click) would otherwise
    /// never be seen, since a report carries the button as it is when read.
    pub fn mouse_button(&mut self, down: bool) {
        self.buttons.push_back(down);
    }

    /// The button to send now: the oldest undelivered edge, else `held`.
    fn button(&self, held: bool) -> bool {
        self.buttons.front().copied().unwrap_or(held)
    }

    /// After a send: drop the edge once the ADB has it.
    fn delivered(&mut self) {
        if self.buttons.front() == Some(&self.m.sys.adb.mouse_button()) { self.buttons.pop_front(); }
    }

    /// Whether the guest draws its own pointer (hide the host's over it).
    pub fn guest_pointer(&self) -> bool {
        self.m.guest_pointer().is_some()
    }

    /// Paddles 0 and 1 (0-255, 128 centred).
    pub fn set_paddles(&mut self, x: u8, y: u8) {
        self.m.sys.paddles[0] = x;
        self.m.sys.paddles[1] = y;
    }

    /// Frames to run this display tick: by the audio queue (`queued`
    /// samples), or by the wall clock when there is no audio (`queued` < 0).
    pub fn pace(&mut self, queued: i32, elapsed_ms: f64) -> u32 {
        if queued >= 0 { Pacer::by_audio(queued as usize) } else { self.pacer.by_clock(elapsed_ms) }
    }

    /// The info bar's lamp row for lights `bits`: what's present on the
    /// machine (crate::leds::Leds::lamps, the desktop's row), as JSON:
    /// [{label, lit, color, dark}], colours as #rrggbb. Nothing present:
    /// [].
    pub fn lamps(&mut self, bits: u32) -> String {
        let present = self.m.present();
        let hex = |c: u32| format!("#{c:06x}");
        let v: Vec<serde_json::Value> = honeycrisp::leds::Leds(bits).lamps(present).into_iter().map(|l| serde_json::json!({
            "label": l.label, "lit": l.lit, "color": hex(l.color), "dark": hex(honeycrisp::leds::dark(l.color)),
        })).collect();
        serde_json::Value::Array(v).to_string()
    }

    /// The activity lights lit in any frame since the last call (the
    /// layout: `led_layout`), then cleared.
    pub fn leds(&mut self) -> u32 {
        std::mem::take(&mut self.leds)
    }

    pub fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.m.sys.adb.modifiers = self.mods;
            self.self_test.tick(&mut self.m);
            if let Some(s) = self.session.as_mut() { s.before_frame(&mut self.m); }
            self.m.run_frame();
            self.leds |= self.m.leds.0;
            // The agent's clock is the machine's: one poll a frame.
            if let Some(d) = self.pythia.as_mut() { d.frame(); }
            self.agent_tick();
        }
        // Booting to Applesoft for the agent (~1930 frames, 32 s of machine
        // time): extra frames each tick, so it's up in about a second with
        // the page never frozen. The boot's sound is dropped, not queued.
        if self.session.as_ref().is_some_and(|s| s.booting()) {
            let heard = self.m.sys.sound.samples.len();
            for _ in 0..BOOT_FRAMES_PER_TICK {
                if !self.session.as_ref().is_some_and(|s| s.booting()) { break; }
                self.m.run_frame();
                self.leds |= self.m.leds.0;
                if let Some(d) = self.pythia.as_mut() { d.frame(); }
                self.agent_tick();
            }
            self.m.sys.sound.samples.truncate(heard);
        }
    }

    // ---- Pythia (docs/design/pythia-web.md) ------------------------------

    /// Plug the Pythia card into slot 4 and reset, as at power on: the
    /// guest finds a card at boot, not later (mailbox #6).
    pub fn insert_pythia(&mut self) {
        let (backend, driver) = link(Settings::default());
        self.m.sys.insert_card(PYTHIA_SLOT as usize, Box::new(honeycrisp::slot::pythia::Pythia::with_backend(PYTHIA_SLOT, Box::new(backend)))).unwrap();
        self.pythia = Some(driver);
        self.m.reset();
    }

    /// Start the agent on `target` ("palimpsest" or "applesoft") toward
    /// `goal`. `config` is JSON: model, reasoning, user (strings),
    /// max_steps and context_tokens (numbers), and temperature, top_p, max_tokens and seed as
    /// text, "" for the provider's default.
    pub fn agent_start(&mut self, target: &str, goal: &str, config: &str) -> Result<(), String> {
        if self.pythia.is_none() { return Err("No Pythia card: it goes in at power on.".into()); }
        if self.agent_running() { return Err("An agent is already running: KILL it first.".into()); }
        let target = match target {
            "palimpsest" => Target::Palimpsest,
            "applesoft" if self.palimpsest => return Err("Applesoft needs Apple's ROM 01: choose it, then power on.".into()),
            "applesoft" => Target::Applesoft,
            t => return Err(format!("no target {t:?}")),
        };
        let c: serde_json::Value = serde_json::from_str(config).map_err(|e| format!("settings: {e}"))?;
        let settings = settings_from(target, &c)?;
        if settings.model.trim().is_empty() { return Err("No model: name one in Pythia Settings.".into()); }
        self.pythia.as_mut().expect("checked").configure(settings);
        // A KILL leaves the card dead until a reset, as F12 on the desktop.
        if honeycrisp::pythia_host::killed(&mut self.m, PYTHIA_SLOT) {
            self.panel.push((Kind::Info, "the card was KILLED: a reset revives it".into()));
            self.m.reset();
        }
        self.panel.push((Kind::Info, format!("goal: {goal}")));
        self.status.clear();
        self.session = Some(Session::start(&mut self.m, PYTHIA_SLOT, target, goal)?);
        self.agent_target = target;
        Ok(())
    }

    /// The user's words to the running agent (design P7): read at its next
    /// look, as theirs. False with no session running.
    /// On the user's turn (a conversation), the words are their reply: the
    /// agent resumes with them.
    pub fn agent_say(&mut self, text: &str) -> bool {
        let (Some(d), Some(s)) = (self.pythia.as_mut(), self.session.as_ref()) else { return false };
        let t = text.trim();
        if t.is_empty() { return false; }
        d.say(t);
        if s.yours() {
            self.panel.push((Kind::Info, format!("you: {t}")));
            return self.agent_resume();
        }
        self.panel.push((Kind::Info, format!("you: {t} (read at the agent's next look)")));
        true
    }

    /// On the user's turn: give the machine back to the agent, which goes
    /// on (with what was said, if anything). False when it isn't their turn.
    pub fn agent_resume(&mut self) -> bool {
        let (Some(d), Some(s)) = (self.pythia.as_mut(), self.session.as_mut()) else { return false };
        if !s.yours() { return false; }
        d.resume();
        s.resume(&mut self.m);
        self.panel.push((Kind::Info, "resumed: the agent has the machine again".into()));
        true
    }

    /// End the session (a conversation's End): at once on the user's
    /// turn, else after the agent's step in flight. Its answer is the last
    /// hand-back's.
    pub fn agent_end_session(&mut self) {
        let (Some(d), Some(_)) = (self.pythia.as_mut(), self.session.as_ref()) else { return };
        d.end_session();
        self.panel.push((Kind::Info, "ending the session".into()));
    }

    /// Take over (true): the agent stops after what it's doing and holds,
    /// and the keyboard and mouse are the user's; or hand back (false): it
    /// looks again and goes on.
    pub fn agent_take_over(&mut self, on: bool) {
        let Some(d) = self.pythia.as_mut() else { return };
        if self.session.as_ref().is_none_or(|s| s.yours()) || on == self.take_want { return; }
        self.take_want = on;
        d.set_take_over(on);
        if on {
            self.panel.push((Kind::Info, "taking over: the agent stops after what it's doing".into()));
        } else {
            if std::mem::take(&mut self.taken) { honeycrisp::pythia_host::hand_back(&mut self.m, self.agent_target); }
            self.panel.push((Kind::Info, "resumed: the agent looks again".into()));
        }
    }

    /// "" (the agent's), "asked" (taking over, the agent finishing its
    /// step), "held" (the keyboard and mouse are the user's), or "yours"
    /// (a conversation handed back: the user's turn, until Say or Resume).
    pub fn agent_control(&self) -> String {
        if self.session.as_ref().is_some_and(|s| s.yours()) { "yours" }
        else if self.taken { "held" } else if self.take_want { "asked" } else { "" }.into()
    }

    /// After a frame: the session's end, once, and the agent's lines.
    fn agent_tick(&mut self) {
        let Some(d) = self.pythia.as_mut() else { return };
        self.panel.extend(d.take_panel());
        let Some(s) = self.session.as_mut() else { d.take_end(); return };
        // Taken over: once the machine holds, nothing in flight, the input
        // is the user's (as the desktop's F4).
        if self.take_want && !self.taken && d.held() {
            honeycrisp::pythia_host::take_over(&mut self.m);
            self.taken = true;
            self.panel.push((Kind::Info, "taken over: the keyboard and mouse are yours; Resume hands them back".into()));
        }
        match s.after_frame(&mut self.m, d.take_end(), d.yours()) {
            Tick::Running => {}
            Tick::Note(k, t) => self.panel.push((k, t)),
            Tick::Yours(t) => {
                self.panel.extend(d.take_panel());
                self.panel.push((Kind::End, format!("your turn: {t}")));
                // A take-over asked for meanwhile is moot: the machine is theirs.
                if std::mem::take(&mut self.take_want) { d.set_take_over(false); }
                self.taken = false;
            }
            Tick::Ended(k, t) => {
                self.panel.extend(d.take_panel());
                self.panel.push((k, t.clone()));
                self.status = t;
                self.session = None;
                if std::mem::take(&mut self.taken) { honeycrisp::pythia_host::hand_back(&mut self.m, self.agent_target); }
                if std::mem::take(&mut self.take_want) { d.set_take_over(false); }
            }
        }
    }

    /// KILL: the card's, then the run ends at once (its log's end record
    /// made), and its model call is dead (review #4.1).
    pub fn agent_kill(&mut self) {
        if self.session.is_none() { return; }
        honeycrisp::pythia_host::kill(&mut self.m, PYTHIA_SLOT);
        if let Some(d) = self.pythia.as_mut() { d.poll(); }
        self.agent_tick();
    }

    pub fn agent_running(&self) -> bool {
        self.session.is_some()
    }

    /// How the last session ended: "done: ...", "failed: ...", "KILLED...",
    /// "cancelled"; "" before any has.
    pub fn agent_status(&self) -> String {
        self.status.clone()
    }

    /// The Pythia window's new lines, as JSON [[kind, text], ...].
    pub fn agent_log(&mut self) -> String {
        let lines: Vec<(&str, String)> = self.panel.drain(..).map(|(k, t)| (kind_name(k), t)).collect();
        serde_json::to_string(&lines).expect("strings serialize")
    }

    /// The model call to make, if one waits: its id (-1: none). Its body
    /// comes from `agent_body`.
    pub fn agent_request(&mut self) -> f64 {
        match self.pythia.as_mut().and_then(|d| d.request()) {
            Some((id, body)) => { self.body = Some(body); id as f64 }
            None => -1.0,
        }
    }

    /// The request body of the call `agent_request` gave, exactly as built.
    pub fn agent_body(&mut self) -> String {
        self.body.take().unwrap_or_default()
    }

    /// Bytes of a call's response, as they arrive.
    pub fn agent_chunk(&mut self, id: f64, bytes: &[u8]) {
        if let Some(d) = self.pythia.as_mut() { d.chunk(id as u64, bytes); }
    }

    /// A call is over: its HTTP status (0: no response) and, for a failure,
    /// the page's words (already free of the key).
    pub fn agent_end(&mut self, id: f64, status: u16, error: &str) {
        if let Some(d) = self.pythia.as_mut() { d.end(id as u64, status, error); }
    }

    /// Whether a call still wants its answer (false: abort the fetch).
    pub fn agent_call_live(&self, id: f64) -> bool {
        self.pythia.as_ref().is_some_and(|d| d.call_live(id as u64))
    }

    /// The training log's lines made since the last call, as JSONL. The
    /// page keeps them (a run outlives Power Off).
    pub fn agent_jsonl(&mut self) -> String {
        let lines = self.pythia.as_mut().map(|d| d.take_lines()).unwrap_or_default();
        lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// The page's clock, for the training log's times.
    pub fn set_wall_clock(&mut self, unix_secs: f64) {
        if let Some(d) = self.pythia.as_mut() { d.set_wall_clock(unix_secs as u64); }
    }

    /// The audio made since the last call, mono f32 at `sound::OUT_RATE`.
    pub fn samples(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.m.sys.sound.samples)
    }

    pub fn sample_rate(&self) -> u32 {
        honeycrisp::sound::OUT_RATE
    }

    /// Draw the frame through the monitor into RGBA bytes; returns where
    /// they are in wasm memory (`width() * height() * 4` of them).
    pub fn render(&mut self) -> *const u8 {
        self.crt.render(&self.m.sys.fb, FB_W, FB_H, &mut self.screen, FB_W);
        for (p, o) in self.screen.iter().zip(self.rgba.chunks_exact_mut(4)) {
            o[..3].copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        self.rgba.as_ptr()
    }

    pub fn width(&self) -> u32 {
        FB_W as u32
    }

    pub fn height(&self) -> u32 {
        2 * FB_H as u32
    }

    /// clean, rgb, trinitron, composite, green, amber, white.
    pub fn set_monitor(&mut self, name: &str) -> Result<(), String> {
        let mon = Monitor::from_name(name).ok_or_else(|| format!("unknown monitor {name}"))?;
        self.crt = Crt::new(mon).with_age(self.crt.age()).with_faults(&self.crt.faults());
        Ok(())
    }

    /// new, used, worn, failing.
    pub fn set_age(&mut self, name: &str) -> Result<(), String> {
        let age = Age::from_name(name).ok_or_else(|| format!("unknown condition {name}"))?;
        self.crt = Crt::new(self.crt.monitor()).with_age(age).with_faults(&self.crt.faults());
        Ok(())
    }

    /// As `--crt-faults`: "psu=0.4,ghost" (empty = none).
    pub fn set_crt_faults(&mut self, list: &str) -> Result<(), String> {
        let f = honeycrisp::crt::parse_faults(list)?;
        self.crt = Crt::new(self.crt.monitor()).with_age(self.crt.age()).with_faults(&f);
        Ok(())
    }

    /// As `--audio-faults`: "hiss,buzz=0.5" (empty = none).
    pub fn set_audio_faults(&mut self, list: &str) -> Result<(), String> {
        self.m.sys.sound.aging = honeycrisp::amp::Amp::new(&honeycrisp::amp::parse_faults(list)?);
        Ok(())
    }

    /// A board profile (a digital twin), as `--board` reads it.
    pub fn set_board(&mut self, json: &str) -> Result<(), String> {
        let p = honeycrisp::board::Profile::from_json(json)?;
        self.m.sys.set_board(&p);
        Ok(())
    }

    /// Super hi-res is on (NEWVIDEO bit 7): the coach's game-started check.
    pub fn shr(&self) -> bool {
        self.m.sys.video.newvideo & 0x80 != 0
    }

    /// FNV-1a over the framebuffer: the parity check against the native core.
    pub fn fb_hash(&self) -> u32 {
        honeycrisp::frontend::fb_hash(&self.m.sys.fb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use honeycrisp::video::{FB_H, FB_W};

    fn palimpsest() -> Emulator {
        Emulator::new(None, 1152, 0.0).unwrap()
    }

    #[test]
    fn hard_disks_need_the_cards_rom_then_keep_their_ids_and_form() {
        let mut e = palimpsest();
        let vol = honeycrisp::prodos::build(&[], "WEB", 280).unwrap();
        assert!(e.attach_hd(0, vol.clone()).unwrap_err().contains("ROM"), "no ROM, no card");
        assert!(e.set_scsi_rom(vec![0; 100]).is_err());
        e.set_scsi_rom(vec![0; honeycrisp::slot::scsi::ROM_SIZE]).unwrap();
        assert!(e.m.scsi_mut().is_none(), "#24.2: a ROM alone fits nothing");
        e.attach_hd(2, vol.clone()).unwrap();
        e.attach_hd(0, vol.clone()).unwrap();
        assert!(e.attach_hd(2, vol.clone()).is_err(), "ID 2 is taken");
        assert_eq!(e.hd_ids(), [0, 2]);
        assert!(!e.hd_dirty(2));
        assert_eq!(e.hd_image(2).unwrap(), vol, "an .hdv comes back an .hdv");
        e.detach_hd(0).unwrap();
        assert!(e.hd_image(0).is_none());
        assert_eq!(hd_format(vol).unwrap(), "hdv");
        assert_eq!(hd_format(vec![0; 2048 * 512]).unwrap(), "raw");
    }

    /// Preferences > Drive Sound: the page sets the volume at power on,
    /// before the card goes in with the first hard disk, and may change it
    /// while running.
    #[test]
    fn the_drive_volume_waits_for_the_card_and_follows_the_slider() {
        let mut e = palimpsest();
        assert_eq!(e.drive_volume(), 50, "default");
        e.set_drive_volume(20);
        e.set_scsi_rom(vec![0; honeycrisp::slot::scsi::ROM_SIZE]).unwrap();
        e.attach_hd(0, honeycrisp::prodos::build(&[], "WEB", 280).unwrap()).unwrap();
        assert_eq!(e.m.scsi_mut().unwrap().drive_volume(), 20, "set before the card: applied when it goes in");
        e.set_drive_volume(80);
        assert_eq!(e.m.scsi_mut().unwrap().drive_volume(), 80, "and live");
        e.set_drive_volume(250);
        assert_eq!(e.drive_volume(), 100, "clamped");
    }

    /// Preferences > Drive Sound's place: set at power on, before the
    /// card goes in with the first hard disk, and live after.
    #[test]
    fn the_drive_place_waits_for_the_card_and_follows_the_popup() {
        use honeycrisp::scsi::room::Place;
        let p: serde_json::Value = serde_json::from_str(&drive_places()).unwrap();
        let names: Vec<&str> = p.as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["bare", "desk", "room", "under-desk"]);
        let def: Vec<&str> = p.as_array().unwrap().iter().filter(|x| x["default"] == true).map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(def, ["under-desk"]);
        let mut e = palimpsest();
        assert_eq!(e.drive_place(), "under-desk", "default: Maddy's pick, 2026-10-25");
        e.set_drive_place("room").unwrap();
        assert!(e.set_drive_place("attic").is_err());
        e.set_scsi_rom(vec![0; honeycrisp::slot::scsi::ROM_SIZE]).unwrap();
        e.attach_hd(0, honeycrisp::prodos::build(&[], "WEB", 280).unwrap()).unwrap();
        assert_eq!(e.m.scsi_mut().unwrap().drive_place(), Place::Room, "set before the card: applied when it goes in");
        e.set_drive_place("bare").unwrap();
        assert_eq!(e.m.scsi_mut().unwrap().drive_place(), Place::Bare, "and live");
        assert_eq!(e.drive_place(), "bare");
    }

    /// The page's lights: every frame's lights since it last asked, OR'd
    /// (it runs several frames a display tick, and a blink in any of them
    /// shows), then cleared; the layout comes from the core.
    #[test]
    fn the_lights_gather_over_the_frames_run_and_clear_when_taken() {
        use honeycrisp::leds::Leds;
        let mut e = palimpsest();
        e.run(2);
        assert_eq!(e.leds() & Leds::MODEM, 0, "no modem, no panel");
        e.set_modem(true);
        e.m.sys.iwm.access(0xC0E9, None, 0);
        e.run(1);
        e.m.sys.iwm.access(0xC0E8, None, 0);
        e.m.sys.iwm.advance(honeycrisp::timing::MOTOR_OFF_TICKS * 2);
        e.run(1);
        let l = e.leds();
        assert!(l & Leds::DISK525[0] != 0, "lit in the first frame: shown {l:#x}");
        assert!(l & (Leds::MODEM | Leds::MR) == Leds::MODEM | Leds::MR, "{l:#x}");
        assert_eq!(e.leds(), 0, "taken");
        let lay: serde_json::Value = serde_json::from_str(&led_layout()).unwrap();
        assert_eq!(lay["hd_shift"], 8);
        assert_eq!(lay["panel"][0], serde_json::json!(["HS", Leds::HS]));
    }

    /// The info bar's lamp row, from the core's (as the desktop's): one a
    /// present drive, the Hayes panel with the modem on; none, nothing.
    #[test]
    fn the_lamp_row_is_what_is_present() {
        use honeycrisp::leds::Leds;
        let mut e = palimpsest();
        assert_eq!(e.lamps(0), "[]", "nothing present: nothing");
        e.set_scsi_rom(vec![0; honeycrisp::slot::scsi::ROM_SIZE]).unwrap();
        e.attach_hd(0, honeycrisp::prodos::build(&[], "WEB", 280).unwrap()).unwrap();
        let row: serde_json::Value = serde_json::from_str(&e.lamps(1 << Leds::HD_SHIFT)).unwrap();
        assert_eq!(row, serde_json::json!([{ "label": "HD0", "lit": true, "color": "#40ff40", "dark": "#0a2a0a" }]));
        e.set_modem(true);
        let row: serde_json::Value = serde_json::from_str(&e.lamps(Leds::MODEM | Leds::MR)).unwrap();
        let labels: Vec<&str> = row.as_array().unwrap().iter().map(|l| l["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["HD0", "HS", "AA", "CD", "OH", "RD", "SD", "TR", "MR"]);
        assert_eq!(row[8]["lit"], true);
        assert_eq!(row[8]["color"], "#ff3020");
    }

    #[test]
    fn new_blank_hard_disk_offers_apples_40sc_first() {
        let p: serde_json::Value = serde_json::from_str(&hd_presets()).unwrap();
        let def: Vec<&serde_json::Value> = p.as_array().unwrap().iter().filter(|x| x["default"] == true).collect();
        assert_eq!(def.len(), 1);
        assert_eq!((def[0]["blocks"].as_u64(), def[0]["parts"].as_u64()), (Some(82_020), Some(2)));
        let img = blank_hd(82_020, "WORK1, WORK2", 0.0).unwrap();
        assert_eq!(hd_format(img.clone()).unwrap(), "hda");
        assert_eq!(honeycrisp::scsi::apm::partitions(&img).len(), 3);
        assert!(blank_hd(82_020, "ONLY", 0.0).is_err(), "one name per partition");
    }

    /// The page's typing: each key once the guest has read the last.
    fn page_types(e: &mut Emulator, s: &str) {
        for &b in s.as_bytes() {
            for _ in 0..60 { if !e.key_waiting() { break; } e.run(1); }
            e.key(b);
        }
    }

    /// The coach's step 5 (docs/design/getting-started.md): off at >>>,
    /// on once Threadsnake turns super hi-res on.
    #[test]
    fn shr_says_when_super_hires_is_on() {
        let mut e = palimpsest();
        e.run(300);
        assert!(!e.shr(), "off at >>>");
        // A key typed while a line runs may be lost: a line at a time.
        page_types(&mut e, "import iigs\r");
        e.run(120);
        page_types(&mut e, "iigs.shr()\r");
        for _ in 0..600 { if e.shr() { break; } e.run(1); }
        assert!(e.shr(), "on after iigs.shr()");
    }

    /// Preferences > Accelerator: the page fits the card right after
    /// power on; the status line reads it back.
    #[test]
    fn an_accelerator_is_fitted_by_spec() {
        let mut e = palimpsest();
        assert_eq!(e.accel_status(), "");
        e.set_accel("zip:12:32").unwrap();
        assert_eq!(e.accel_status(), "ZipGSX 12 MHz 32K");
        assert!(e.set_accel("zip:12:5").is_err());
        assert_eq!(e.accel_status(), "ZipGSX 12 MHz 32K", "a bad spec changes nothing");
        e.run(120);
        e.set_accel("zip:16:64:nocounter").unwrap();
        assert_eq!(e.accel_status(), "ZipGSX 16 MHz 64K nocounter", "U8: switches");
        e.set_accel("none").unwrap();
        assert_eq!(e.accel_status(), "");
    }

    // ---- The modem: the tests play the page and the guest ----------------

    /// The guest's side: a byte to the modem port, then time for it to go.
    fn guest_types(e: &mut Emulator, s: &str) {
        for &b in s.as_bytes() {
            e.m.sys.io_write(0xC03B, b);
            e.run(1);
        }
    }

    fn guest_reads(e: &mut Emulator) -> String {
        // Until the line has been quiet for 10 frames (at most 10 s).
        let (mut got, mut quiet) = (Vec::new(), 0);
        for _ in 0..600 {
            e.run(1);
            let before = got.len();
            while { e.m.sys.io_write(0xC039, 0); e.m.sys.io_read(0xC039) & 1 != 0 } { got.push(e.m.sys.io_read(0xC03B)); }
            quiet = if got.len() == before { quiet + 1 } else { 0 };
            if quiet == 10 { break; }
        }
        String::from_utf8_lossy(&got).into_owned()
    }

    #[test]
    fn the_modem_is_off_until_the_page_turns_it_on() {
        let mut e = palimpsest();
        assert!(!e.modem_on() && e.m.sys.modem.is_none());
        assert_eq!(e.modem_dial(), "");
        e.set_modem(true);
        assert!(e.modem_on() && e.m.sys.modem.is_some());
        e.set_modem(false);
        assert!(e.m.sys.modem.is_none());
    }

    #[test]
    fn a_call_through_the_page() {
        let mut e = palimpsest();
        e.run(60);
        e.set_modem(true);
        guest_types(&mut e, "ATE0\r");
        guest_reads(&mut e);
        guest_types(&mut e, "ATDT example.test:23\r");
        let d: serde_json::Value = serde_json::from_str(&e.modem_dial()).unwrap();
        assert_eq!((d["scheme"].as_str(), d["host"].as_str(), d["port"].as_u64()), (Some("tcp"), Some("example.test"), Some(23)));
        let id = d["id"].as_f64().unwrap();
        e.modem_connected(id, "93.184.215.14:23");
        assert!(guest_reads(&mut e).starts_with("\r\nCONNECT"));
        guest_types(&mut e, "hi");
        assert_eq!(e.modem_out(id), b"hi");
        e.modem_data(id, b"welcome");
        assert_eq!(guest_reads(&mut e), "welcome");
        e.modem_closed(id);
        assert_eq!(guest_reads(&mut e), "\r\nNO CARRIER\r\n");
        let notes = e.modem_notes();
        assert!(notes.contains("modem: dial example.test:23 (93.184.215.14:23): CONNECT") && notes.contains("example.test:23 ended (remote)"), "{notes}");
        let log: serde_json::Value = serde_json::from_str(&e.modem_log()).unwrap();
        assert_eq!(log[0]["addr"], "93.184.215.14:23", "the address the relay reported is in the log");
        assert_eq!((log[0]["result"].as_str(), log[0]["sent"].as_u64(), log[0]["received"].as_u64()), (Some("CONNECT"), Some(2), Some(7)));
    }

    /// A tls:// call reaches the page as a plain TCP dial whose first
    /// bytes are a TLS ClientHello: the TLS is the core's.
    #[test]
    fn a_tls_call_reaches_the_page_as_ciphertext() {
        let mut e = palimpsest();
        e.run(60);
        e.set_modem(true);
        guest_types(&mut e, "ATE0\r");
        guest_types(&mut e, "ATDT tls://example.org\r");
        let d: serde_json::Value = serde_json::from_str(&e.modem_dial()).unwrap();
        assert_eq!((d["scheme"].as_str(), d["host"].as_str(), d["port"].as_u64()), (Some("tcp"), Some("example.org"), Some(443)));
        let id = d["id"].as_f64().unwrap();
        e.modem_connected(id, "93.184.215.14:443");
        e.run(2);
        let out = e.modem_out(id);
        assert!(out.len() > 100 && out[0] == 0x16, "a ClientHello: {:02X?}", &out[..out.len().min(8)]);
        assert!(!String::from_utf8_lossy(&out).contains("GET "), "never plaintext");
    }

    /// Audit F3: the policy is checked in the core before the page is
    /// asked to open anything: a ws:// dial to this computer went straight
    /// from the browser, past the relay's check. Where the browser resolves
    /// a name (ws:// and wss://), the log says so.
    #[test]
    fn the_policy_is_checked_before_the_page_dials() {
        let mut e = palimpsest();
        e.run(60);
        e.set_modem(true);
        guest_types(&mut e, "ATE0\r");
        guest_reads(&mut e);
        // By default (Maddy, #L1/#L2): this computer too, the page asked to dial.
        guest_types(&mut e, "ATDTws://127.0.0.1:6502/\r");
        assert!(e.modem_dial().contains("127.0.0.1"), "allow all by default");
        e.reset();
        guest_types(&mut e, "ATE0\r");
        guest_reads(&mut e);
        // A deny list, checked before the page is asked (audit F3).
        assert!(e.modem_deny("not an address").is_err());
        e.modem_deny("127.0.0.1, ::1, 10.0.0.0/8").unwrap();
        for number in ["ws://127.0.0.1:6502/", "ws://localhost:6502/x", "ws://[::1]:80/", "127.0.0.1:7", "tls://10.0.0.1:443"] {
            guest_types(&mut e, &format!("ATDT{number}\r"));
            assert_eq!(e.modem_dial(), "", "{number}: the page isn't asked to open it");
            assert!(guest_reads(&mut e).contains("NO CARRIER"), "{number}");
            let call = JSON_last(&e.modem_log());
            assert!(call["result"].as_str().unwrap().contains("not allowed"), "{number}: {call}");
        }
        // Off the list: through.
        guest_types(&mut e, "ATDT192.168.1.20:23\r");
        assert!(e.modem_dial().contains("192.168.1.20"), "not denied: the page is asked to dial");
        e.modem_notes();
        e.reset();
        guest_types(&mut e, "ATDTwss://echo.example/ws\r");
        let d = e.modem_dial();
        assert!(d.contains("wss://echo.example/ws"), "a public name goes ahead: {d}");
        assert!(e.modem_notes().contains("modem: wss://echo.example/ws: echo.example is resolved by the browser"));
    }

    #[allow(non_snake_case)]
    fn JSON_last(log: &str) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(log).unwrap().as_array().unwrap().last().unwrap().clone()
    }

    /// Fetch mode on the web (U9): the guest's request becomes the page's
    /// fetch (the forbidden headers out), the page's answer becomes the
    /// guest's HTTP/1.1; a failure is NO CARRIER with the honest reason; a
    /// pinned host is refused.
    #[test]
    fn fetch_mode_through_the_page() {
        let mut e = palimpsest();
        e.run(60);
        e.set_modem(true);
        guest_types(&mut e, "ATE0\r");
        guest_reads(&mut e);
        guest_types(&mut e, "ATDT https://public.api.example\r");
        assert!(guest_reads(&mut e).contains("CONNECT"));
        assert_eq!(e.modem_dial(), "", "no socket: the page's fetch does it");
        guest_types(&mut e, "POST /xrpc/x?y=1 HTTP/1.1\r\nHost: spoof\r\nCookie: s=1\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        let f: serde_json::Value = serde_json::from_str(&e.modem_fetch()).unwrap();
        assert_eq!((f["url"].as_str(), f["method"].as_str()), (Some("https://public.api.example/xrpc/x?y=1"), Some("POST")));
        assert_eq!(f["headers"], serde_json::json!([["Content-Type", "application/json"]]), "Host, Cookie, Content-Length dropped");
        let id = f["id"].as_f64().unwrap();
        assert_eq!(e.modem_fetch_body(id), b"{}");
        e.modem_fetched(id, 200, r#"[["content-type","application/json"],["content-encoding","gzip"]]"#, b"{\"ok\":1}".to_vec(), "");
        let got = guest_reads(&mut e);
        assert!(got.starts_with("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nContent-Length: 8\r\n\r\n{\"ok\":1}"), "{got:?}");
        assert!(got.ends_with("NO CARRIER\r\n"));
        let notes = e.modem_notes();
        assert!(notes.contains("POST /xrpc/x -> 200") && notes.contains("dropped headers a page may not set: Host, Cookie, Content-Length"), "{notes}");
        // A failure: the honest reason, in ATI.
        guest_types(&mut e, "ATDT https://refuses.example\r");
        guest_reads(&mut e);
        guest_types(&mut e, "GET / HTTP/1.1\r\n\r\n");
        let f: serde_json::Value = serde_json::from_str(&e.modem_fetch()).unwrap();
        e.modem_failed(f["id"].as_f64().unwrap(), false, honeycrisp::modem::https::FETCH_REFUSED);
        assert!(guest_reads(&mut e).contains("NO CARRIER"));
        guest_types(&mut e, "ATI\r");
        assert!(guest_reads(&mut e).contains("CORS, network or certificate"));
    }

    #[test]
    fn pins_are_for_a_host_and_logged() {
        let mut e = palimpsest();
        e.set_modem(true);
        assert!(e.modem_pin("bbs.example:443", "x").is_err(), "no port");
        assert!(e.modem_pin("bbs.example", "not a pem").is_err());
        // A throwaway self-signed certificate (no key anywhere): bbs.example.
        let pem = "-----BEGIN CERTIFICATE-----\nMIIBdzCCAR2gAwIBAgITOU8VIMtbizbV1dcmwc+BrxPPNzAKBggqhkjOPQQDAjAW\nMRQwEgYDVQQDDAtiYnMuZXhhbXBsZTAeFw0yNjEwMTkyMjQyMzRaFw0zNjEwMTYy\nMjQyMzRaMBYxFDASBgNVBAMMC2Jicy5leGFtcGxlMFkwEwYHKoZIzj0CAQYIKoZI\nzj0DAQcDQgAEfHwNJhHxgMiXND+7NrQ/ruJNH/zjFCZLQv0WUlMO2Hbt9rD8ln9C\npQWRo2X13576Mc++o7iaspnZfjuzb4U/TqNKMEgwHQYDVR0OBBYEFOILIILWSg5U\ncx+wDHElocyLm7BnMA8GA1UdEwEB/wQFMAMBAf8wFgYDVR0RBA8wDYILYmJzLmV4\nYW1wbGUwCgYIKoZIzj0EAwIDSAAwRQIhAKabFwXWo7IooQvcDKySnRQs32PmXQnj\nMFKUK//9yZDXAiAvxIycus7Q7oMI57QvLXG+8R8BeQWzSpUvkHtR5NGDdA==\n-----END CERTIFICATE-----\n";
        e.modem_pin("bbs.example", pem).unwrap();
        assert!(e.modem_notes().contains("modem: pinned a certificate for bbs.example"));
    }

    #[test]
    fn a_failed_call_shows_its_reason_and_a_reset_closes_the_socket() {
        let mut e = palimpsest();
        e.run(60);
        e.set_modem(true);
        guest_types(&mut e, "ATE0\r");
        guest_types(&mut e, "ATDT example.test:23\r");
        let id = serde_json::from_str::<serde_json::Value>(&e.modem_dial()).unwrap()["id"].as_f64().unwrap();
        e.modem_failed(id, false, "the relay isn't running");
        guest_reads(&mut e);
        guest_types(&mut e, "ATI\r");
        assert!(guest_reads(&mut e).contains("LAST: the relay isn't running"));
        guest_types(&mut e, "ATDT example.test:23\r");
        let id = serde_json::from_str::<serde_json::Value>(&e.modem_dial()).unwrap()["id"].as_f64().unwrap();
        e.modem_connected(id, "");
        e.run(2);
        e.reset();
        assert_eq!(e.modem_close(), id, "the page is told to close the socket");
    }

    // ---- Pythia (design pythia-web U6): the tests play the page ----------

    const CONFIG: &str = r#"{"model":"m","temperature":"0.3","top_p":"","max_tokens":"4000","seed":"","reasoning":"","max_steps":10,"user":""}"#;

    #[test]
    fn the_agents_context_size_comes_from_the_page_32000_by_default() {
        let c = |json: &str| settings_from(Target::Palimpsest, &serde_json::from_str(json).unwrap()).unwrap();
        assert_eq!(c(CONFIG).context_tokens, 32_000, "a page from before the setting");
        assert_eq!(c(&CONFIG.replace(r#""user":"""#, r#""user":"","context_tokens":100000"#)).context_tokens, 100_000);
        assert_eq!(c(CONFIG).max_steps, 10);
    }

    fn reply(d: &str, input: &[&str]) -> String {
        serde_json::json!({ "thought": "t", "do": d, "input": input }).to_string()
    }

    /// A streamed reply, as an OpenAI-compatible server sends it.
    fn sse(reply: &str) -> Vec<u8> {
        format!("data: {}\n\ndata: [DONE]\n\n", serde_json::json!({ "choices": [{ "delta": { "content": reply } }] })).into_bytes()
    }

    /// The page's part each tick: take the model call, if any, and answer
    /// it from the script in pieces; keep what was asked.
    fn serve(e: &mut Emulator, replies: &mut std::collections::VecDeque<String>, asked: &mut Vec<serde_json::Value>) {
        let id = e.agent_request();
        if id < 0.0 { return; }
        asked.push(serde_json::from_str(&e.agent_body()).unwrap());
        for piece in sse(&replies.pop_front().expect("the script ran out")).chunks(5) { e.agent_chunk(id, piece); }
        e.agent_end(id, 200, "");
    }

    fn pythia() -> Emulator {
        let mut e = palimpsest();
        e.insert_pythia();
        e.run(120);
        e
    }

    /// Ticks, serving the model, until `until` holds (at most 6000).
    fn tick_until(e: &mut Emulator, replies: &mut std::collections::VecDeque<String>, asked: &mut Vec<serde_json::Value>, until: impl Fn(&Emulator) -> bool) {
        for _ in 0..6000 {
            e.run(1);
            serve(e, replies, asked);
            if until(e) { return; }
        }
        panic!("never: {}", e.agent_status());
    }

    #[test]
    fn the_catalog_names_this_version_for_the_disk_librarys_needs() {
        let c: serde_json::Value = serde_json::from_str(&catalog()).unwrap();
        assert_eq!(c["version"], env!("CARGO_PKG_VERSION"));
        assert!(c["monitors"].is_array(), "the rest is as it was");
    }

    #[test]
    fn a_session_is_a_conversation_done_hands_back_say_resumes_and_end_ends() {
        // Maddy, 2026-10-18: the Say field and Resume give the machine back;
        // End (a new control) ends the session.
        let mut e = pythia();
        e.agent_start("palimpsest", "set x", CONFIG).unwrap();
        let mut replies = [reply("exec", &["x = 1"]), reply("done", &["x is 1: try print(x)"]),
            reply("exec", &["x = 2"]), reply("done", &["x is 2 now"]), reply("done", &["still 2"])].into_iter().collect();
        let mut asked = vec![];
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        assert!(e.agent_running(), "one session, still");
        let log: Vec<(String, String)> = serde_json::from_str(&e.agent_log()).unwrap();
        assert!(log.iter().any(|(k, t)| k == "end" && t == "your turn: x is 1: try print(x)"), "{log:?}");
        for _ in 0..200 { e.run(1); serve(&mut e, &mut replies, &mut asked); }
        assert_eq!(asked.len(), 2, "no model call on the user's turn");
        assert!(e.agent_say("now make it two"), "Say resumes");
        assert_eq!(e.agent_control(), "", "the agent's again");
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        let p = asked[2]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("User says: now make it two"), "{p}");
        assert!(p.contains(r#"exec "x = 1""#), "the whole history: {p}");
        assert!(e.agent_resume(), "Resume alone goes on");
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        let p = asked[4]["messages"][1]["content"].as_str().unwrap();
        assert!(p.contains("resumed without a word: go on"), "{p}");
        e.agent_end_session();
        tick_until(&mut e, &mut replies, &mut asked, |e| !e.agent_running());
        assert_eq!(e.agent_status(), "done: still 2");
        let kinds: Vec<String> = e.agent_jsonl().lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds.iter().filter(|k| *k == "handback").count(), 3);
        assert_eq!(kinds.iter().filter(|k| *k == "resume").count(), 2);
        assert_eq!(kinds.last().map(String::as_str), Some("end"));
    }

    #[test]
    fn end_while_the_agent_works_ends_after_its_step() {
        let mut e = pythia();
        e.agent_start("palimpsest", "count", CONFIG).unwrap();
        let mut replies = [reply("exec", &["x = 1"]), reply("exec", &["x = 2"])].into_iter().collect();
        let mut asked = vec![];
        while asked.is_empty() { e.run(1); serve(&mut e, &mut replies, &mut asked); }
        e.agent_end_session();
        tick_until(&mut e, &mut replies, &mut asked, |e| !e.agent_running());
        assert_eq!(asked.len(), 1, "no call after End");
        assert_eq!(e.agent_status(), "cancelled", "before any hand-back: Interrupted");
    }

    #[test]
    fn an_agent_run_on_palimpsest_reaches_done_and_its_log_goes_to_the_page() {
        let mut e = pythia();
        e.set_wall_clock(1_791_712_861.0);
        e.agent_start("palimpsest", "print 6 times 7", CONFIG).unwrap();
        assert!(e.agent_running());
        let mut replies = [reply("exec", &["print(6*7)"]), reply("done", &["It printed 42."])].into_iter().collect();
        let mut asked = vec![];
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        e.agent_end_session();
        tick_until(&mut e, &mut replies, &mut asked, |e| !e.agent_running());
        assert_eq!(e.agent_status(), "done: It printed 42.");
        let log: Vec<(String, String)> = serde_json::from_str(&e.agent_log()).unwrap();
        assert!(log.iter().any(|(k, t)| k == "action" && t.starts_with("exec")), "{log:?}");
        assert_eq!(log.last().map(|(k, t)| (k.as_str(), t.as_str())), Some(("end", "done: It printed 42.")));
        assert_eq!(e.agent_log(), "[]", "drained");
        assert_eq!((asked[0]["temperature"].as_f64(), asked[0]["max_tokens"].as_u64()), (Some(0.3), Some(4000)));
        assert!(asked[0].get("top_p").is_none() && asked[0].get("seed").is_none());
        let jsonl = e.agent_jsonl();
        let lines: Vec<serde_json::Value> = jsonl.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.first().unwrap()["type"], "start");
        assert_eq!(lines.first().unwrap()["time"], "2026-10-11T10:01:01Z", "the page's clock");
        assert_eq!((lines.last().unwrap()["type"].as_str(), lines.last().unwrap()["state"].as_str()), (Some("end"), Some("Done")));
        assert!(jsonl.ends_with('\n'));
        assert_eq!(e.agent_jsonl(), "", "each line once: the page keeps them");
    }

    #[test]
    fn kill_ends_the_run_at_once_and_reset_kills_first() {
        let mut e = pythia();
        e.agent_start("palimpsest", "print 6 times 7", CONFIG).unwrap();
        let mut id = -1.0;
        for _ in 0..3000 { e.run(1); id = e.agent_request(); if id >= 0.0 { break; } }
        assert!(id >= 0.0 && e.agent_call_live(id), "a model call is in flight");
        e.agent_kill();
        assert!(!e.agent_running(), "over at once (review #4.1)");
        assert!(!e.agent_call_live(id), "the page aborts its fetch");
        assert!(e.agent_status().starts_with("KILLED"), "{}", e.agent_status());
        let last = e.agent_jsonl().lines().last().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()).unwrap();
        assert_eq!((last["type"].as_str(), last["state"].as_str()), (Some("end"), Some("Interrupted")));
        // Reset revives the card; a reset mid-run kills first.
        e.reset();
        e.run(120);
        e.agent_start("palimpsest", "again", CONFIG).unwrap();
        for _ in 0..3000 { e.run(1); if e.agent_request() >= 0.0 { break; } }
        e.reset();
        assert!(!e.agent_running());
        assert!(e.agent_jsonl().lines().last().unwrap().contains("\"Interrupted\""));
    }

    #[test]
    fn a_run_after_a_kill_revives_the_card_with_a_reset() {
        // A KILL latches the card dead until /RST (the desktop's F12): the
        // next Run resets first, or it would end KILLED at once.
        let mut e = pythia();
        e.agent_start("palimpsest", "print 6 times 7", CONFIG).unwrap();
        for _ in 0..3000 { e.run(1); if e.agent_request() >= 0.0 { break; } }
        e.agent_kill();
        e.agent_start("palimpsest", "again", CONFIG).unwrap();
        let log: Vec<(String, String)> = serde_json::from_str(&e.agent_log()).unwrap();
        assert!(log.iter().any(|(_, t)| t.contains("reset")), "it says so: {log:?}");
        let mut id = -1.0;
        for _ in 0..3000 { e.run(1); id = e.agent_request(); if id >= 0.0 || !e.agent_running() { break; } }
        assert!(id >= 0.0, "the new run asks the model: {}", e.agent_status());
    }

    #[test]
    fn a_start_is_refused_with_a_reason() {
        let mut bare = palimpsest();
        assert!(bare.agent_start("palimpsest", "g", CONFIG).unwrap_err().contains("Pythia"), "no card: power on with it");
        let mut e = pythia();
        assert!(e.agent_start("applesoft", "g", CONFIG).unwrap_err().contains("ROM"), "Applesoft needs Apple's ROM");
        assert!(e.agent_start("palimpsest", "g", &CONFIG.replace(r#""temperature":"0.3""#, r#""temperature":"3""#)).unwrap_err().contains("temperature"));
        assert!(e.agent_start("palimpsest", "g", "{not json").is_err());
        e.agent_start("palimpsest", "g", CONFIG).unwrap();
        assert!(e.agent_start("palimpsest", "g", CONFIG).unwrap_err().contains("running"));
    }

    #[test]
    fn an_agent_run_on_applesoft_types_and_reads_the_answer() {
        let Ok(rom) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../roms/rom01.bin")) else {
            eprintln!("skipped: no roms/rom01.bin");
            return;
        };
        let mut e = Emulator::new(Some(rom), 1152, 0.0).unwrap();
        e.insert_pythia();
        e.agent_start("applesoft", "print 6 times 7", CONFIG).unwrap();
        // The ~1930 frames to Applesoft's prompt aren't run inside the call
        // (a frozen page): they go a few dozen to a tick, sound dropped.
        assert!(e.session.as_ref().unwrap().booting(), "booting, not booted, when agent_start returns");
        e.run(1);
        assert!(e.samples().len() < 3 * 800, "the boot's extra frames make no sound to queue");
        let mut ticks = 1;
        while e.session.as_ref().is_some_and(|s| s.booting()) { e.run(1); ticks += 1; }
        assert!((40..=80).contains(&ticks), "{ticks} ticks to boot: about a second at 60 Hz");
        let mut replies = [reply("type", &["PRINT 6*7"]), reply("done", &["It printed 42."]),
            reply("type", &["PRINT 7*8"]), reply("done", &["It printed 56."])].into_iter().collect();
        let mut asked = vec![];
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        // The user's turn: the keyboard is Applesoft's own again (KSW).
        assert_ne!((e.m.sys.mem.fast[0x38], e.m.sys.mem.fast[0x39]), (honeycrisp::pythia_host::HOOK as u8, (honeycrisp::pythia_host::HOOK >> 8) as u8));
        assert!(e.agent_resume());
        tick_until(&mut e, &mut replies, &mut asked, |e| e.agent_control() == "yours");
        e.agent_end_session();
        tick_until(&mut e, &mut replies, &mut asked, |e| !e.agent_running());
        assert_eq!(e.agent_status(), "done: It printed 56.");
        let text = (0..24).map(|r| (0..40).map(|c| (e.m.sys.mem.fast[honeycrisp::video::text_addr(false, r) as usize + c] & 0x7F) as char).collect::<String>()).collect::<Vec<_>>().join("\n");
        assert!(text.lines().any(|l| l.trim() == "42"), "{text}");
    }

    #[test]
    fn key_event_packs_the_keypad_flag() {
        assert_eq!(key_event("a", "KeyA", 0), 0x61);
        assert_eq!(key_event("8", "Numpad8", 0), 0x138);
        assert_eq!(key_event("Shift", "ShiftLeft", 0), -1);
    }

    #[test]
    fn a_key_waits_until_the_guest_reads_it() {
        // The keyboard is one latch: a second key before the guest reads
        // the first would replace it. The page sends the next only once
        // this says the last was taken.
        let mut e = palimpsest();
        assert!(!e.key_waiting());
        e.key(b'A');
        assert!(e.key_waiting(), "the strobe is up until the guest reads it");
        e.m.sys.adb.read_c010();
        assert!(!e.key_waiting(), "read: the latch is free for the next key");
    }

    #[test]
    fn typed_text_reaches_threadsnake_whole_when_paced() {
        // A burst (paste, autocomplete) fed one key per frame, each sent
        // only once the last was read, arrives whole.
        let mut e = palimpsest();
        e.run(120);
        let mut q: std::collections::VecDeque<u8> = b"print(6*7)\r".iter().copied().collect();
        for _ in 0..600 {
            if !q.is_empty() && !e.key_waiting() { e.key(q.pop_front().unwrap()); }
            e.run(1);
        }
        assert!(q.is_empty(), "all sent");
        let text: String = honeycrisp::threadsnake::screen(&e.m).join("\n");
        assert!(text.contains(">>> print(6*7)") && text.contains("\n42"), "{text}");
    }

    #[test]
    fn pace_uses_the_shared_pacer() {
        use honeycrisp::frontend::{Pacer, PREFILL};
        let mut e = palimpsest();
        assert_eq!(e.pace(0, 16.7), Pacer::by_audio(0), "with audio the queue decides");
        assert_eq!(e.pace(PREFILL as i32, 16.7), 1);
        assert_eq!(e.pace(-1, 10_000.0), honeycrisp::frontend::MAX_FRAMES, "without, the clock (capped)");
        assert_eq!(e.pace(-1, 1000.0 / 120.0) + e.pace(-1, 1000.0 / 120.0), 1);
    }

    #[test]
    fn the_font_is_the_emulators_own() {
        let f = font();
        assert_eq!(f.len(), 96 * 7);
        let a = &f[(b'A' - 0x20) as usize * 7..][..7];
        assert_eq!(a, &[0b00100, 0b01010, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001], "font.txt's A");
        assert!(f[..7].iter().all(|&r| r == 0), "space is blank");
        assert!(f.iter().all(|&r| r < 32), "5 columns");
    }

    #[test]
    fn the_catalog_lists_the_cores_names() {
        let c: serde_json::Value = serde_json::from_str(&catalog()).unwrap();
        assert_eq!(c["monitors"].as_array().unwrap().len(), Monitor::ALL.len());
        assert_eq!(c["monitors"][0][0], "clean");
        assert_eq!(c["ages"][3][0], "failing");
        assert_eq!(c["crt_faults"][3][0], "pin");
        assert_eq!(c["audio_faults"][5][0], "distort");
        assert_eq!(c["prefill"], honeycrisp::frontend::PREFILL);
        assert_eq!(c["rate"], honeycrisp::sound::OUT_RATE);
    }

    /// The Preferences' accelerator controls come from the core's catalog.
    #[test]
    fn the_catalog_carries_the_accelerator_catalog() {
        let c: serde_json::Value = serde_json::from_str(&catalog()).unwrap();
        let core: serde_json::Value = serde_json::from_str(&honeycrisp::accel::catalog::json()).unwrap();
        assert_eq!(c["accel"], core);
    }

    /// The page's ticks, with the guest reading every mouse report between
    /// them as its firmware would: the button states it saw, in order.
    fn clicks_seen(e: &mut Emulator, ticks: usize, mut tick: impl FnMut(&mut Emulator)) -> Vec<bool> {
        let mut seen = Vec::new();
        for _ in 0..ticks {
            tick(e);
            while !e.m.sys.adb.mouse_idle() {
                e.m.sys.adb.read_mouse();
                let y = e.m.sys.adb.read_mouse();
                let down = y & 0x80 == 0; // the button rides with Y
                if seen.last() != Some(&down) { seen.push(down); }
            }
        }
        seen
    }

    #[test]
    fn a_click_inside_one_tick_still_reaches_the_guest() {
        let mut e = palimpsest();
        // Down and up both before the tick: a trackpad tap.
        e.mouse_button(true);
        e.mouse_button(false);
        assert_eq!(clicks_seen(&mut e, 6, |e| e.mouse_to(100.0, 100.0, 704, 464, false)), [true, false]);
    }

    #[test]
    fn a_double_click_inside_one_tick_is_two_clicks() {
        let mut e = palimpsest();
        for down in [true, false, true, false] { e.mouse_button(down); }
        assert_eq!(clicks_seen(&mut e, 10, |e| e.mouse_to(100.0, 100.0, 704, 464, false)), [true, false, true, false]);
    }

    #[test]
    fn a_captured_mouse_keeps_its_clicks_too() {
        let mut e = palimpsest();
        for down in [true, false, true, false] { e.mouse_button(down); }
        assert_eq!(clicks_seen(&mut e, 10, |e| e.mouse_move(3.0, 0.0, false)), [true, false, true, false]);
    }

    #[test]
    fn a_rom_must_be_128_or_256_kb() {
        let Err(e) = Emulator::new(Some(vec![0; 1000]), 1152, 0.0) else { panic!("accepted") };
        assert!(e.contains("128 KB or 256 KB"), "{e}");
    }

    #[test]
    fn the_clock_starts_where_the_page_says() {
        let e = Emulator::new(None, 1152, 1_791_417_600.0).unwrap();
        assert_eq!(e.m.sys.rtc.seconds(), (1_791_417_600i64 + 2_082_844_800) as u32);
    }

    #[test]
    fn the_same_inputs_make_the_same_frame() {
        let (mut a, mut b) = (palimpsest(), palimpsest());
        a.run(120);
        b.run(120);
        assert_eq!(a.fb_hash(), b.fb_hash());
        assert_ne!(a.fb_hash(), honeycrisp::frontend::fb_hash(&vec![0; FB_W * FB_H]), "something is on screen");
    }

    #[test]
    fn run_leaves_audio_to_drain() {
        let mut e = palimpsest();
        e.run(2);
        let s = e.samples();
        assert!(s.len() >= 2 * 700, "{} samples for two frames", s.len());
        assert!(e.samples().is_empty(), "drained");
    }

    #[test]
    fn render_fills_rgba_at_double_height() {
        let mut e = palimpsest();
        e.run(60);
        assert_eq!((e.width(), e.height()), (FB_W as u32, 2 * FB_H as u32));
        let p = e.render();
        assert_eq!(p, e.rgba.as_ptr());
        assert_eq!(e.rgba.len(), FB_W * FB_H * 2 * 4);
        // The clean monitor: row 2y and 2y+1 both carry fb row y, opaque.
        let (x, y) = (FB_W / 2, FB_H / 2);
        let px = e.m.sys.fb[y * FB_W + x];
        for row in [2 * y, 2 * y + 1] {
            let i = (row * FB_W + x) * 4;
            assert_eq!(&e.rgba[i..i + 4], &[(px >> 16) as u8, (px >> 8) as u8, px as u8, 255]);
        }
    }

    #[test]
    fn keys_reach_the_keyboard_latch() {
        let mut e = palimpsest();
        e.key(b'A');
        assert_eq!(e.m.sys.adb.kbd, b'A' | 0x80);
        e.set_modifiers(0x80);
        e.run(1);
        assert_eq!(e.m.sys.adb.modifiers, 0x80, "held modifiers apply each frame");
    }

    #[test]
    fn self_test_holds_the_chord_over_the_page_modifiers() {
        let mut e = palimpsest();
        e.self_test();
        e.run(1);
        assert_eq!(e.m.sys.adb.modifiers, 0xC2, "Control-Command-Option");
        e.run(40);
        assert_eq!(e.m.sys.adb.modifiers, 0, "released: the page's again");
    }

    #[test]
    fn monitor_names_are_checked() {
        let mut e = palimpsest();
        assert!(e.set_monitor("amber").is_ok());
        assert!(e.set_age("failing").is_ok());
        assert!(e.set_monitor("plasma").is_err());
        assert!(e.set_crt_faults("psu=0.4,ghost").is_ok());
        assert!(e.set_crt_faults("degauss").is_err());
        assert!(e.set_audio_faults("hiss").is_ok());
        assert!(e.set_board("{not json").is_err());
    }

    #[test]
    fn the_board_editor_gets_the_catalog_a_rolled_board_and_descriptions() {
        let cat: serde_json::Value = serde_json::from_str(&board_catalog()).unwrap();
        assert_eq!(cat["parts"][0]["part"], "slow_ra");
        let rolled = board_random(7.0);
        assert_eq!(rolled, honeycrisp::board::Profile::random(7).to_json(), "the same board the desktop rolls");
        let d: Vec<String> = serde_json::from_str(&board_describe(&rolled).unwrap()).unwrap();
        assert_eq!(d.len(), honeycrisp::board::Profile::random(7).faults.len());
        let one = r#"{"version":1,"faults":[{"part":"rom_addr","line":16,"strength":1.0}]}"#;
        assert_eq!(board_describe(one).unwrap(), r#"["A16 of the ROM, UI10 (sheet 6)"]"#);
        assert!(board_describe(r#"{"version":1,"faults":[{"part":"rom_addr","line":17,"strength":1.0}]}"#).is_err());
    }

    #[test]
    fn a_saved_disk_keeps_its_2img_header() {
        let mut f = b"2IMGRVLW".to_vec();
        f.resize(64, 0);
        f[0x0C] = 1;
        f[0x18] = 0x40;
        f[0x1C..0x20].copy_from_slice(&819_200u32.to_le_bytes());
        f.resize(64 + 819_200, 0x5A);
        let mut e = palimpsest();
        e.insert_disk(0, f.clone(), "x.2mg").unwrap();
        assert_eq!(e.disk_image(0).unwrap(), f);
        e.eject(0);
        assert!(e.disk_image(0).is_none());
        assert!(e.insert_disk(1, vec![0; 1234], "odd.po").is_err());
    }
    // ---- Blank disks: File, New Blank Disk ---------------------------------

    #[test]
    fn a_blank_volume_of_either_size_passes_the_fsck_and_holds_only_an_empty_name_map() {
        use honeycrisp::prodos::{check, Volume, BLOCKS_140K, BLOCKS_800K};
        for (kb, blocks) in [(140, BLOCKS_140K), (800, BLOCKS_800K)] {
            let img = blank_volume("WORK.DISK", kb, 1_791_712_861.0).unwrap();
            assert_eq!(img.len(), blocks * 512, "{kb}K");
            let r = check(&img);
            assert!(r.ok() && r.leaks.is_empty(), "{kb}K: {r:?}");
            let v = Volume::new(&img);
            assert_eq!(v.name(), "WORK.DISK");
            // Only the name map, empty: Threadsnake can write any Python name.
            let e = v.entries(2);
            assert_eq!(e.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [honeycrisp::prodos::INDEX_NAME], "{kb}K");
            assert_eq!(v.read(&e[0]), format!("{}\r", honeycrisp::prodos::INDEX_HEAD).into_bytes(), "{kb}K");
            // Everything but the boot blocks, the volume directory, the bitmap and the map's one block is free.
            assert_eq!(v.free_blocks(), blocks - 2 - 4 - blocks.div_ceil(4096) - 1, "{kb}K");
            // Dated by the clock it was given: 2026-10-11 is ProDOS (26<<9 | 10<<5 | 11).
            let date = u16::from_le_bytes([img[2 * 512 + 4 + 0x18], img[2 * 512 + 4 + 0x19]]);
            assert_eq!(date, 26 << 9 | 10 << 5 | 11, "{kb}K");
        }
    }

    #[test]
    fn a_blank_volume_goes_into_a_drive_and_saves_back_unchanged() {
        let mut e = palimpsest();
        for (drive, kb) in [(0, 800), (1, 140)] {
            let img = blank_volume("BLANK", kb, 0.0).unwrap();
            e.insert_disk(drive, img.clone(), "BLANK.po").unwrap();
            assert_eq!(e.disk_image(drive).unwrap(), img, "{kb}K");
        }
    }

    #[test]
    fn a_blank_volume_refuses_a_bad_name_or_size() {
        for bad in ["", "lower", "1ST", "A NAME", "SIXTEEN.CHARS.AB", "UNDER_SCORE"] {
            assert!(blank_volume(bad, 140, 0.0).is_err(), "{bad:?}");
        }
        assert!(blank_volume("FIFTEEN.CHARS.A", 800, 0.0).is_ok());
        assert!(blank_volume("GOOD", 400, 0.0).is_err());
    }
}

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use honeycrisp::frontend::{Pacer, SelfTest, PREFILL};
use honeycrisp::machine::Machine;

mod capture;
mod fullscreen;
use honeycrisp::video::{FB_H, FB_W};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Scale, ScaleMode, Window, WindowOptions};

const USAGE: &str = "usage: honeycrisp [--rom FILE] [--disk FILE] [--disk2 FILE] [--ram KB]
            [--frames N] [--type TEXT] [--screenshot OUT.png]

  --rom FILE        128 KB or 256 KB IIgs ROM dump (default: built-in homebrew ROM)
  --adb-rom FILE    a dump of the ADB microcontroller's 3K ROM (the self-test
                    checksums it; without one, self-test 09 fails)
  --disk FILE       800 KB 3.5\" (.po, .2mg) or 140 KB 5.25\" (.dsk/.do, .po) image
  --ram KB          fast RAM incl. the 128 KB on board (default 1152 = 1 MB card)
  --accel SPEC      an accelerator card: MODEL[:MHZ[:CACHE_KB[:SWITCHES]]],
                    MODEL zipgs (ZipChip GS 1500, 8K), zipplus (Plus 1525,
                    16K) or zipgsx (ZipGSX 1600, 8/16/32/64K; zip = zipgsx).
                    Default 8 MHz and the model's smallest cache; MHz 1-20.
                    SWITCHES, comma-separated, change its DIP switches from
                    the manual's: nocounter, nocps, nopaddle, nospeaker,
                    nolc, ext, noslotN / slotN; dma fits the 1500's 1501
                    DMA kit (e.g. zipgsx:16:64:nocounter, zipgs:10:8:dma)
  --frames N        run headless for N frames, then exit
  --type TEXT       keystrokes to inject (headless or windowed); \\n = Return, \\w = wait 10 s, \\xHH = byte
  --type-delay N    frames to wait before typing (default 30)
  --screenshot OUT  write the final frame as PNG (headless)
  --writeback       save disk changes back to the image files on exit
                    (hard disks too, each in the form it came in)
  --writeback-drive N   the same, for drive N (1 or 2) only
                    (default: images are never modified)
  --hd FILE         a hard disk on the Apple II SCSI Card: a partitioned
                    image (.hda), a ProDOS volume (.hdv, .po, .2mg) or a
                    blank one; repeat for more, SCSI IDs 0-6 in order
  --hd-id N FILE    a hard disk at SCSI ID N (0-6); --hd takes the lowest
                    free ID
  --writeback-hd    save hard-disk changes only (not the floppies')
  --writeback-hd-id N   the same, for the hard disk at SCSI ID N only
  --no-drive-sound  keep the hard disks quiet (their seeks and spindle are
                    heard by default, mixed after the IIgs's own audio)
  --drive-volume N  the hard disks' sound, 0-100% (default 50; 0 is
                    --no-drive-sound)
  --drive-place P   where the hard disks are heard from: bare (the drive
                    alone, dry), desk (in the 40SC's case beside you),
                    room (a small live room), under-desk (the default)
  --scsi-slot N     the SCSI card's slot (default 7, the boot scan's first)
  --scsi-rom FILE   the card's ROM, 341-0437-A (default roms/341-0437-A.bin);
                    the card is fitted only when a hard disk is given

  --joystick        start in joystick mode (F11 toggles)
  --crt NAME        monitor look: clean, rgb, trinitron, composite, green,
                    amber, white (F10 cycles; display only, the agent sees
                    clean pixels)
  --crt-age AGE     the tube's condition: new, used, worn, failing (F9 cycles)
  --crt-faults LIST comma-separated: psu, smear, ghost, pin, rf, tracking,
                    each with an optional strength 0-2 (psu=0.4; default 1)
  --fullscreen      start full screen (F8 toggles)
  --self-test       run the ROM's self-test (Control-Command-Option-Reset)
                    once the machine is up (F7 does it any time)
  --board FILE      board faults from a profile (JSON; a digital twin)
  --board-random N  a broken board rolled from seed N (the faults are
                    printed at startup)
  --audio-faults L  a worn audio stage, comma-separated: bass, buzz, muffle,
                    hiss, crackle, distort, each with an optional strength
                    0-2 (buzz=0.5; default 1); and alias, the DOC held a
                    scan line at a time (the old crunch; 0-1)
  --modem           a Hayes modem on the modem port (SCC channel A), dial-out
                    only: ATDT host:port over TCP. Off by default. Once on,
                    programs on the machine (an agent's included) can reach
                    this computer, your LAN and your tailnet, as well as the
                    internet; every call is logged here, with its address
  --modem-deny L    addresses the modem never dials (implies --modem),
                    comma-separated ip[/prefix][:port], e.g. 100.64.0.0/10;
                    this computer takes both 127.0.0.1 and ::1.
                    None by default
  --modem-pin H=PEM for tls:// calls to host H, trust exactly this certificate
                    (a self-signed server); repeatable (implies --modem).
                    ATDT tls://host:port does TLS here, checked against the
                    usual roots; tls://host:port,0 doesn't check (logged)
  --pythia          plug the Pythia AI card into slot 4
  --agent GOAL      boot ROM 01 to Applesoft and let the agent pursue GOAL
                    (implies --pythia; Http backend via PYTHIA_URL/_MODEL/
                    _MAX_TOKENS/_API_KEY/_REASONING; CAP_INPUT granted at start = code-equivalent)
  --agent-steps N   agent step cap (default 80)
  --agent-context N the agent's context size in tokens (default 32000, or
                    PYTHIA_CONTEXT): what it sees each turn, its history,
                    notebook and sources a share each; the model's window
                    less --agent-max-tokens
  --agent-temperature X  sampling temperature, 0-2 (default: the provider's)
  --agent-top-p X   nucleus sampling, 0-1 (default: the provider's)
  --agent-max-tokens N  tokens per model call (default 16000, or
                    PYTHIA_MAX_TOKENS); `default` leaves it to the provider
  --agent-seed N    sampling seed, 0 to 2^53-1 (default: none sent)
  --agent-keyboard  boot the disk as usual; the agent types on the real (ADB)
                    keyboard, so it can answer any prompt (for games and
                    other disk software)
  --agent-palimpsest  the agent drives Threadsnake, the Python on the built-in
                    Palimpsest ROM, by running code (EXEC/EVAL/STATE through
                    Palimpsest's own driver): full control, no per-action
                    policy; KILL (F5) and the audit log stay
  --agent-debug     Palimpsest with Pythia as its debugger (implies
                    --agent-palimpsest; --agent is optional): an error a
                    program at >>> doesn't catch pauses, and F6 brings in
                    the agent to look at it; Ctrl-C lets it go. No model
                    call happens until F6
  --agent-notes F   notes for the program being operated (keys, menus,
                    hints), added to the agent's system prompt; see notes/
  --agent-dma       throw the card's DMA switch and grant DMA: the agent
                    gets peek/poke (memory only; never $C000-$CFFF)
  --agent-user NAME what the agent's history calls you when you type into a
                    session or take over (default User)
  --agent-revise    let the agent revise its own goal (sharpen it, or aim at
                    a nearer target); the original stays in every prompt
  --agent-log DIR   log each agent run for training: one JSONL file per run
                    (every model call as chat messages, the frames shown
                    beside it as PNGs); PYTHIA_LOG_DIR does the same

Keys: F12 = Reset, Cmd = Open-Apple, Option = Option.
F5 = KILL the agent: it stops at once and the keyboard and mouse are yours (the card stays dead until F12).
A session is a conversation: when the agent is done it hands the machine back (your turn); try what it made,
then reply with F6 (or a click in its panel), or F4 to let it go on. F3 (or [ END ]) ends the session.
F4 = take over from the agent after what it's doing (the keyboard and mouse are yours); F4 again resumes it, and it looks again.
F6 = with a session running: type into it (the agent reads it at its next look; on your turn it resumes). With none:
     bring Pythia to an open pause, or send the agent a follow-up.
F7 = ROM self-test, F8 = full screen, F9 = tube condition, F10 = monitor look.
F11 = joystick mode: arrows move the stick, Open-Apple/Option are buttons 0/1.
Control+Command, pressed and released alone = capture/release the mouse (raw relative movement);
     with another key (Control-Command-Escape = desk accessories) it goes to the IIgs instead.";

struct Args {
    rom: Option<String>,
    /// An accelerator card spec (`accel::from_spec`), checked when parsed.
    accel: Option<String>,
    disks: [Option<String>; 2],
    ram_kb: usize,
    frames: Option<u64>,
    typed: String,
    type_delay: u32,
    screenshot: Option<String>,
    writeback: [bool; 2],
    /// Hard disks for the SCSI card: (SCSI ID, file).
    hd: Vec<(u8, String)>,
    hd_writeback: bool,
    /// Save these IDs' hard disks only (the launcher's per-disk choice).
    hd_writeback_ids: Vec<u8>,
    scsi_slot: usize,
    scsi_rom: Option<String>,
    drive_volume: u8,
    drive_place: honeycrisp::scsi::room::Place,
    joystick: bool,
    pythia: bool,
    agent: Option<String>,
    agent_steps: usize,
    /// Throw the DMA switch and grant DMA: the agent may peek and poke.
    agent_dma: bool,
    agent_revise: bool,
    /// Boot the disk normally; the agent types on the ADB keyboard.
    agent_keyboard: bool,
    /// The agent drives Threadsnake on Palimpsest (full control).
    agent_palimpsest: bool,
    /// Pythia is Palimpsest's debugger: an uncaught error pauses, F6
    /// brings in the agent (design P6 (b)).
    agent_debug: bool,
    /// Per-program notes for the agent's system prompt.
    agent_notes: Option<String>,
    /// What the agent's history calls the user (mailbox #22).
    agent_user: Option<String>,
    agent_log: Option<String>,
    /// --agent-temperature, -top-p, -max-tokens, -seed, as given.
    agent_params: [Option<String>; 4],
    /// --agent-context, as given.
    agent_context: Option<String>,
    crt: honeycrisp::crt::Monitor,
    crt_age: honeycrisp::crt::Age,
    crt_faults: Vec<(honeycrisp::crt::Fault, f32)>,
    audio_faults: Vec<(honeycrisp::amp::AudioFault, f32)>,
    board: Option<honeycrisp::board::Profile>,
    fullscreen: bool,
    self_test: bool,
    adb_rom: Option<String>,
    /// A modem on the modem port, and the private places it may dial.
    modem: bool,
    modem_deny: honeycrisp::modem::policy::Policy,
    modem_pins: honeycrisp::modem::tls::Pins,
}

/// The training log's directory: `--agent-log` wins over PYTHIA_LOG_DIR; a
/// leading `~/` is the home directory. None: no log.
fn log_dir(flag: Option<&str>, env: Option<&str>) -> Option<std::path::PathBuf> {
    let d = flag.or(env).map(str::trim).filter(|d| !d.is_empty())?;
    match (d.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Some(std::path::Path::new(&home).join(rest)),
        _ => Some(d.into()),
    }
}

/// The agent's sampling parameters from `--agent-temperature`, `-top-p`,
/// `-max-tokens` and `-seed` (in that order). Unset ones aren't sent, but
/// max_tokens is 16000 unless the flag or PYTHIA_MAX_TOKENS says otherwise;
/// `default` for any of them leaves it to the provider.
fn agent_params(flags: [Option<&str>; 4], env_max: Option<&str>) -> Result<honeycrisp::slot::pythia::http::Params, String> {
    let [t, p, m, s] = flags.map(|f| match f.map(str::trim) { Some("default") => Some(""), f => f });
    let m = match m.or(env_max.map(str::trim)) { None => "16000", Some("default") => "", Some(v) => v };
    honeycrisp::slot::pythia::http::Params::parse(t.unwrap_or(""), p.unwrap_or(""), m, s.unwrap_or(""))
        .map_err(|e| format!("--agent-{}", e.replacen('_', "-", 1)))
}

/// The agent's context size in tokens: `--agent-context`, else
/// PYTHIA_CONTEXT, else 32000.
fn agent_context(flag: Option<&str>, env: Option<&str>) -> Result<usize, String> {
    let (v, name) = match (flag, env) {
        (Some(f), _) => (f, "--agent-context"),
        (None, Some(e)) => (e, "PYTHIA_CONTEXT"),
        (None, None) => return Ok(honeycrisp::slot::pythia::budget::DEFAULT_TOKENS),
    };
    match v.trim().parse::<usize>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("{name}: {v:?} is not a number of tokens")),
    }
}

fn parse_args() -> Result<Args, String> {
    parse_from(std::env::args().skip(1))
}

fn parse_from(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args { rom: None, accel: None, disks: [None, None], ram_kb: 1152, frames: None, typed: String::new(), type_delay: 30, screenshot: None, writeback: [false, false], hd: Vec::new(), hd_writeback: false, hd_writeback_ids: Vec::new(), scsi_slot: 7, scsi_rom: None, drive_volume: honeycrisp::slot::scsi::DEFAULT_DRIVE_VOLUME, drive_place: Default::default(), joystick: false, pythia: false, agent: None, agent_steps: honeycrisp::slot::pythia::machine::DEFAULT_STEPS, agent_dma: false, agent_revise: false, agent_keyboard: false, agent_palimpsest: false, agent_debug: false, agent_notes: None, agent_user: None, agent_log: None, agent_params: Default::default(), agent_context: None, crt: Default::default(), crt_age: Default::default(), crt_faults: Vec::new(), audio_faults: Vec::new(), board: None, fullscreen: false, self_test: false, adb_rom: None, modem: false, modem_deny: Default::default(), modem_pins: Default::default() };
    while let Some(arg) = it.next() {
        let mut val = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--rom" => a.rom = Some(val()?),
            "--disk" => a.disks[0] = Some(val()?),
            "--disk2" => a.disks[1] = Some(val()?),
            "--ram" => a.ram_kb = val()?.parse().map_err(|e| format!("--ram: {e}"))?,
            "--accel" => {
                let v = val()?;
                honeycrisp::accel::from_spec(&v).map_err(|e| format!("--accel: {e}"))?;
                a.accel = Some(v);
            }
            "--frames" => a.frames = Some(val()?.parse().map_err(|e| format!("--frames: {e}"))?),
            "--type" => a.typed = unescape(&val()?),
            "--screenshot" => a.screenshot = Some(val()?),
            "--type-delay" => a.type_delay = val()?.parse().map_err(|e| format!("--type-delay: {e}"))?,
            "--writeback" => { a.writeback = [true, true]; a.hd_writeback = true; }
            "--hd" => {
                let id = (0..7).find(|i| a.hd.iter().all(|(j, _)| j != i)).ok_or("--hd: at most 7 hard disks (SCSI IDs 0-6)")?;
                a.hd.push((id, val()?));
            }
            "--hd-id" => {
                let id = match val()?.parse() { Ok(n @ 0..=6) => n, _ => return Err("--hd-id: a SCSI ID 0-6 (7 is the card's own)".into()) };
                if a.hd.iter().any(|(j, _)| *j == id) { return Err(format!("--hd-id: SCSI ID {id} is taken")); }
                let path = it.next().ok_or("--hd-id needs an ID and a file")?;
                a.hd.push((id, path));
            }
            "--writeback-hd" => a.hd_writeback = true,
            "--writeback-hd-id" => match val()?.parse() {
                Ok(n @ 0..=6) => a.hd_writeback_ids.push(n),
                _ => return Err("--writeback-hd-id: a SCSI ID 0-6".into()),
            },
            "--scsi-slot" => a.scsi_slot = match val()?.parse() {
                Ok(n @ 1..=7) => n,
                _ => return Err("--scsi-slot: a slot 1-7".into()),
            },
            "--scsi-rom" => a.scsi_rom = Some(val()?),
            "--no-drive-sound" => a.drive_volume = 0,
            "--drive-place" => a.drive_place = val()?.parse().map_err(|e| format!("--drive-place: {e}"))?,
            "--drive-volume" => a.drive_volume = match val()?.parse() {
                Ok(n @ 0..=100) => n,
                _ => return Err("--drive-volume: a percentage 0-100".into()),
            },
            "--writeback-drive" => match val()?.as_str() {
                "1" => a.writeback[0] = true,
                "2" => a.writeback[1] = true,
                d => return Err(format!("--writeback-drive: 1 or 2, not {d}")),
            },
            "--joystick" => a.joystick = true,
            "--modem" => a.modem = true,
            "--modem-pin" => {
                a.modem_pins.add_arg(&val()?).map_err(|e| format!("--modem-pin: {e}"))?;
                a.modem = true;
            }
            "--modem-deny" => {
                a.modem_deny = honeycrisp::modem::policy::Policy::parse(&val()?).map_err(|e| format!("--modem-deny: {e}"))?;
                a.modem = true;
            }
            "--pythia" => a.pythia = true,
            "--agent" => { a.agent = Some(val()?); a.pythia = true; }
            "--agent-dma" => a.agent_dma = true,
            "--agent-revise" => a.agent_revise = true,
            "--agent-keyboard" => a.agent_keyboard = true,
            "--agent-palimpsest" => a.agent_palimpsest = true,
            "--agent-debug" => { a.agent_debug = true; a.agent_palimpsest = true; a.pythia = true; }
            "--agent-notes" => a.agent_notes = Some(val()?),
            "--agent-user" => a.agent_user = Some(val()?),
            "--agent-log" => a.agent_log = Some(val()?),
            "--agent-temperature" => a.agent_params[0] = Some(val()?),
            "--agent-top-p" => a.agent_params[1] = Some(val()?),
            "--agent-max-tokens" => a.agent_params[2] = Some(val()?),
            "--agent-seed" => a.agent_params[3] = Some(val()?),
            "--agent-context" => a.agent_context = Some(val()?),
            "--fullscreen" => a.fullscreen = true,
            "--self-test" => a.self_test = true,
            "--adb-rom" => a.adb_rom = Some(val()?),
            "--board" => {
                let path = val()?;
                let text = std::fs::read_to_string(&path).map_err(|e| format!("--board {path}: {e}"))?;
                a.board = Some(honeycrisp::board::Profile::from_json(&text).map_err(|e| format!("--board {path}: {e}"))?);
            }
            "--board-random" => {
                let seed = val()?.parse().map_err(|e| format!("--board-random: {e}"))?;
                a.board = Some(honeycrisp::board::Profile::random(seed));
            }
            "--audio-faults" => {
                a.audio_faults = honeycrisp::amp::parse_faults(&val()?).map_err(|e| format!("--audio-faults: {e}"))?;
            }
            "--crt-faults" => {
                a.crt_faults = honeycrisp::crt::parse_faults(&val()?).map_err(|e| format!("--crt-faults: {e}"))?;
            }
            "--crt-age" => {
                let v = val()?;
                a.crt_age = honeycrisp::crt::Age::from_name(&v).ok_or_else(|| format!("--crt-age: unknown condition {v}"))?;
            }
            "--crt" => {
                let v = val()?;
                a.crt = honeycrisp::crt::Monitor::from_name(&v).ok_or_else(|| format!("--crt: unknown monitor {v}"))?;
            }
            "--agent-steps" => a.agent_steps = val()?.parse().map_err(|e| format!("--agent-steps: {e}"))?,
            "-h" | "--help" => return Err(USAGE.into()),
            _ => return Err(format!("unknown argument {arg}\n{USAGE}")),
        }
    }
    Ok(a)
}

/// `\n` Return, `\w` wait 10 s (sent as NUL), `\xHH` any byte.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' { out.push(c); continue; }
        match it.next() {
            Some('n') => out.push('\r'),
            Some('w') => out.push('\0'),
            Some('x') => {
                let h: String = it.by_ref().take(2).collect();
                out.push(u8::from_str_radix(&h, 16).unwrap_or(b'?') as char);
            }
            Some(o) => { out.push('\\'); out.push(o); }
            None => out.push('\\'),
        }
    }
    out
}

fn build_machine(args: &Args) -> Result<Machine, String> {
    let rom = match &args.rom {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("{p}: {e}"))?),
        None => None,
    };
    let mut m = Machine::new(honeycrisp::frontend::rom_from_bytes(rom)?, (args.ram_kb / 64).max(2));
    m.sys.sound.aging = honeycrisp::amp::Amp::new(&args.audio_faults);
    if let Some(spec) = &args.accel {
        m.set_accel(honeycrisp::accel::from_spec(spec)?);
        if let Some(s) = m.accel_status() { eprintln!("accelerator: {s}"); }
    }
    if let Some(p) = &args.adb_rom {
        let bytes = std::fs::read(p).map_err(|e| format!("--adb-rom {p}: {e}"))?;
        m.sys.adb.load_rom(&bytes).map_err(|e| format!("--adb-rom {p}: {e}"))?;
    }
    if let Some(p) = &args.board {
        if let Some(name) = &p.name { eprintln!("board: {name}{}", p.notes.as_ref().map_or(String::new(), |n| format!(" ({n})"))); }
        if let Some(seed) = p.seed { eprintln!("board: rolled from seed {seed}"); }
        for f in &p.faults {
            eprintln!("board: {}: {:?} contact, strength {:.2}", f.site.describe(), f.contact, f.strength);
        }
        m.sys.set_board(p);
    }
    if args.modem {
        let denied = args.modem_deny.deny.len();
        eprintln!("modem: on the modem port, dial-out only; it can reach this computer, the LAN and the tailnet{}", if denied == 0 { String::new() } else { format!(" (less {denied} deny entries)") });
        let tcp = honeycrisp::modem::tcp::Tcp::new(args.modem_deny.clone());
        let tls = honeycrisp::modem::tls::Tls::new(tcp, honeycrisp::modem::tls::Trust::new(args.modem_pins.clone()));
        // https:// is fetch mode, its client the core's own (U9).
        let https = honeycrisp::modem::https::Https::new(tls, None);
        m.sys.modem = Some(honeycrisp::modem::Modem::new(Box::new(https)));
    }
    if args.pythia && args.agent.is_none() && !args.agent_debug {
        m.sys.insert_card(4, Box::new(honeycrisp::slot::pythia::Pythia::new(4)))?;
    }
    for (i, d) in args.disks.iter().enumerate() {
        if let Some(p) = d {
            let img = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
            m.insert_disk(i, &img, p)?;
        }
    }
    if !args.hd.is_empty() {
        let path = args.scsi_rom.clone().unwrap_or_else(|| "roms/341-0437-A.bin".into());
        let rom = std::fs::read(&path).map_err(|e| format!("the SCSI card's ROM {path}: {e} (--scsi-rom FILE names it)"))?;
        let mut disks = Vec::new();
        let mut said = Vec::new();
        for (id, p) in &args.hd {
            let bytes = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
            let words = honeycrisp::scsi::apm::format_of(&bytes).map(honeycrisp::scsi::apm::format_words).unwrap_or("disk");
            said.push(format!("hard disk {id}: {p} ({words})"));
            disks.push((*id, bytes));
        }
        m.fit_scsi(args.scsi_slot, rom, disks)?;
        if let Some(c) = m.scsi_mut() {
            c.set_drive_volume(args.drive_volume);
            c.set_drive_place(args.drive_place);
        }
        for line in said { eprintln!("{line}"); }
    }
    Ok(m)
}

/// Feeds one injected keystroke every few frames so the guest sees each one.
struct Typist {
    queue: VecDeque<u8>,
    wait: u32,
}

impl Typist {
    fn tick(&mut self, m: &mut Machine) {
        if self.wait == 1 {
            m.sys.adb.modifiers = 0; // release any held Control
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        if m.sys.adb.kbd & 0x80 != 0 { return; }
        if let Some(c) = self.queue.pop_front() {
            if c == 0 {
                self.wait = 600;
                return;
            }
            // Control characters are typed with Control held ($C025 bit 1).
            if (1..0x1B).contains(&c) && c != b'\r' && c != b'\t' && c != 8 {
                m.sys.adb.modifiers |= honeycrisp::adb::modkey::CONTROL;
            }
            m.sys.adb.key_down(c);
            m.sys.adb.key_up();
            self.wait = 2;
        }
    }
}

fn write_png(path: &str, fb: &[u32]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), FB_W as u32, (FB_H * 2) as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    let mut data = Vec::with_capacity(FB_W * FB_H * 6);
    for row in fb.chunks(FB_W) {
        for _ in 0..2 {
            for &p in row {
                data.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
    }
    w.write_image_data(&data).map_err(|e| e.to_string())
}

/// The host's numeric keypad: the IIgs has one too, and flags its keys
/// (KEYPAD in the modifier register) so games can tell them from the top row.
fn keypad_char(key: Key) -> Option<u8> {
    Some(match key {
        Key::NumPad0 => b'0', Key::NumPad1 => b'1', Key::NumPad2 => b'2', Key::NumPad3 => b'3',
        Key::NumPad4 => b'4', Key::NumPad5 => b'5', Key::NumPad6 => b'6', Key::NumPad7 => b'7',
        Key::NumPad8 => b'8', Key::NumPad9 => b'9',
        Key::NumPadDot => b'.', Key::NumPadSlash => b'/', Key::NumPadAsterisk => b'*',
        Key::NumPadMinus => b'-', Key::NumPadPlus => b'+', Key::NumPadEnter => 0x0D,
        _ => return None,
    })
}

/// Control+Command alone toggles mouse capture, on the release: both
/// pressed, no other key while either is held, then both let go (in either
/// order). A chord with them (Control-Command-Escape for the desk
/// accessories, Control-Command-Reset, ...) belongs to the guest and never
/// toggles.
#[derive(Default)]
struct CaptureChord {
    /// Both were down together since the last time neither was.
    armed: bool,
    /// Another key went down while one of the pair was held.
    spoiled: bool,
}

impl CaptureChord {
    /// One frame's look at the keys; true = toggle capture now. `other` is
    /// any key down besides Control and Command (Caps Lock excepted: it
    /// latches).
    fn step(&mut self, focused: bool, ctrl: bool, cmd: bool, other: bool) -> bool {
        if !focused {
            // Key-ups are lost while unfocused: drop the chord.
            *self = CaptureChord::default();
            return false;
        }
        if ctrl || cmd {
            self.armed |= ctrl && cmd;
            self.spoiled |= other;
            return false;
        }
        let toggle = self.armed && !self.spoiled;
        *self = CaptureChord::default();
        toggle
    }
}

/// Whether the window has focus, from minifb's `is_active()`. On macOS,
/// minifb 0.29 inverts it (`mfb_is_active(..) == 0`), so a focused window
/// reads as inactive and every modifier was dropped.
fn focused_from(is_active: bool) -> bool {
    if cfg!(target_os = "macos") { !is_active } else { is_active }
}

fn ascii_for(key: Key, shift: bool, ctrl: bool) -> Option<u8> {
    let letter = |c: u8| Some(if ctrl { c & 0x1F } else if shift { c } else { c.to_ascii_lowercase() });
    Some(match key {
        Key::Enter | Key::NumPadEnter => 0x0D,
        Key::Escape => 0x1B,
        Key::Backspace | Key::Delete => 0x7F,
        Key::Tab => 0x09,
        Key::Left => 0x08,
        Key::Right => 0x15,
        Key::Up => 0x0B,
        Key::Down => 0x0A,
        Key::A => return letter(b'A'), Key::B => return letter(b'B'), Key::C => return letter(b'C'),
        Key::D => return letter(b'D'), Key::E => return letter(b'E'), Key::F => return letter(b'F'),
        Key::G => return letter(b'G'), Key::H => return letter(b'H'), Key::I => return letter(b'I'),
        Key::J => return letter(b'J'), Key::K => return letter(b'K'), Key::L => return letter(b'L'),
        Key::M => return letter(b'M'), Key::N => return letter(b'N'), Key::O => return letter(b'O'),
        Key::P => return letter(b'P'), Key::Q => return letter(b'Q'), Key::R => return letter(b'R'),
        Key::S => return letter(b'S'), Key::T => return letter(b'T'), Key::U => return letter(b'U'),
        Key::V => return letter(b'V'), Key::W => return letter(b'W'), Key::X => return letter(b'X'),
        Key::Y => return letter(b'Y'), Key::Z => return letter(b'Z'),
        _ => return None,
    })
}

fn shifted_symbol(key: Key, shift: bool) -> Option<u8> {
    let (plain, sh) = match key {
        Key::Key0 => (b'0', b')'), Key::Key1 => (b'1', b'!'), Key::Key2 => (b'2', b'@'),
        Key::Key3 => (b'3', b'#'), Key::Key4 => (b'4', b'$'), Key::Key5 => (b'5', b'%'),
        Key::Key6 => (b'6', b'^'), Key::Key7 => (b'7', b'&'), Key::Key8 => (b'8', b'*'),
        Key::Key9 => (b'9', b'('), Key::Space => (b' ', b' '), Key::Minus => (b'-', b'_'),
        Key::Equal => (b'=', b'+'), Key::LeftBracket => (b'[', b'{'), Key::RightBracket => (b']', b'}'),
        Key::Backslash => (b'\\', b'|'), Key::Semicolon => (b';', b':'), Key::Apostrophe => (b'\'', b'"'),
        Key::Comma => (b',', b'<'), Key::Period => (b'.', b'>'), Key::Slash => (b'/', b'?'),
        Key::Backquote => (b'`', b'~'),
        _ => return None,
    };
    Some(if shift { sh } else { plain })
}

/// Host audio: the emulator pushes samples, CoreAudio pulls them.
/// Playback waits for PREFILL samples before starting, and on an underrun
/// holds the last sample (no snap to zero) and re-buffers. The window loop
/// paces emulation off `len()` so the queue neither starves nor overflows.
struct AudioOut {
    q: VecDeque<f32>,
    last: f32,
    primed: bool,
    /// Everything actually played, when HONEYCRISP_AUDIO_DUMP is set.
    dump: Option<Vec<f32>>,
}

fn start_audio(out: Arc<Mutex<AudioOut>>) -> Option<cpal::Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let dev = cpal::default_host().default_output_device()?;
    let cfg = cpal::StreamConfig {
        channels: 2,
        sample_rate: honeycrisp::sound::OUT_RATE,
        buffer_size: cpal::BufferSize::Default,
    };
    let stream = dev
        .build_output_stream(
            cfg,
            move |buf: &mut [f32], _| {
                let mut a = out.lock().unwrap();
                for frame in buf.chunks_mut(2) {
                    if !a.primed && a.q.len() >= PREFILL { a.primed = true; }
                    let s = if a.primed {
                        match a.q.pop_front() {
                            Some(s) => s,
                            None => { a.primed = false; a.last }
                        }
                    } else {
                        a.last
                    };
                    a.last = s;
                    if let Some(d) = a.dump.as_mut() { d.push(s); }
                    frame.fill(s);
                }
            },
            |e| eprintln!("audio: {e}"),
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn write_wav(path: &str, samples: &[f32]) -> Result<(), String> {
    use std::io::Write;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
    let (n, rate) = (samples.len() as u32, honeycrisp::sound::OUT_RATE);
    let mut hdr = Vec::new();
    hdr.extend(b"RIFF"); hdr.extend((36 + n * 2).to_le_bytes()); hdr.extend(b"WAVEfmt ");
    hdr.extend(16u32.to_le_bytes()); hdr.extend(1u16.to_le_bytes()); hdr.extend(1u16.to_le_bytes());
    hdr.extend(rate.to_le_bytes()); hdr.extend((rate * 2).to_le_bytes());
    hdr.extend(2u16.to_le_bytes()); hdr.extend(16u16.to_le_bytes());
    hdr.extend(b"data"); hdr.extend((n * 2).to_le_bytes());
    w.write_all(&hdr).map_err(|e| e.to_string())?;
    for s in samples {
        w.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// What the guest wrote to the serial ports, for stderr: its lines kept,
/// every other control byte escaped, so it can't drive the terminal.
fn serial_line(bytes: &[u8]) -> String {
    format!("serial out: {}", honeycrisp::slot::pythia::guest_lines(bytes))
}

/// The modem's log lines (dials, hang-ups) to stderr: the launcher's log.
fn print_modem_notes(m: &mut Machine) {
    if let Some(md) = m.sys.modem.as_mut() {
        for n in md.take_notes() { eprintln!("{n}"); }
    }
}

fn run_headless(m: &mut Machine, args: &Args, frames: u64) -> Result<(), String> {
    let mut typist = Typist { queue: args.typed.bytes().collect(), wait: args.type_delay };
    let mut self_test = SelfTest::new(args.self_test);
    let t0 = Instant::now();
    for _ in 0..frames {
        self_test.tick(m);
        if self_test.hold == 0 && self_test.wait == 0 && args.self_test { m.sys.adb.modifiers = 0; }
        typist.tick(m);
        m.run_frame();
        print_modem_notes(m);
        m.sys.sound.samples.clear();
    }
    let secs = t0.elapsed().as_secs_f64();
    eprintln!(
        "{frames} frames in {secs:.2}s ({:.0}x real time), PC={:02X}:{:04X}{}",
        frames as f64 / 60.0 / secs,
        m.cpu.pbr,
        m.cpu.pc,
        if m.cpu.stopped { " (STP)" } else { "" }
    );
    let serial: Vec<u8> = m.sys.scc.a.tx.iter().chain(&m.sys.scc.b.tx).copied().collect();
    if !serial.is_empty() {
        eprintln!("{}", serial_line(&serial));
    }
    if let Some(p) = &args.screenshot {
        write_png(p, &m.sys.fb)?;
        eprintln!("wrote {p}");
    }
    Ok(())
}

/// F4 or the panel's button: take over from the agent (it stops after
/// what it's doing; the input becomes the user's once it holds), or resume
/// it (the input goes back first, and the agent looks again).
fn toggle_take_over(m: &mut Machine, switch: &honeycrisp::slot::pythia::http::TakeOver, held: &mut bool,
    target: honeycrisp::pythia_host::Target, panel: &mut honeycrisp::agent_panel::Panel, win_h: usize) {
    use honeycrisp::agent_panel::Kind;
    if !switch.wanted() {
        switch.set(true);
        eprintln!("[pythia] taken over by the user");
        panel.push(Kind::Info, "taking over: the agent stops after what it's doing", win_h);
    } else {
        if std::mem::take(held) { honeycrisp::pythia_host::hand_back(m, target); }
        switch.set(false);
        eprintln!("[pythia] resumed");
        panel.push(Kind::Info, "resumed: the agent looks again", win_h);
    }
}

/// A conversation's user turn (Maddy, 2026-10-18): give the machine back to
/// the agent, with the user's words (F6's reply) or none (F4: go on). Their
/// words are queued first, as theirs; the agent's way in comes back, and a
/// Palimpsest driver's re-attach is watched. False when it isn't their turn.
fn resume_conversation(m: &mut Machine, slot: u8, target: honeycrisp::pythia_host::Target,
    talk: &honeycrisp::slot::pythia::http::Conversation, said: &honeycrisp::slot::pythia::http::Interjections,
    words: Option<&str>, watch: &mut Option<honeycrisp::pythia_host::AttachWatch>) -> bool {
    if talk.yours().is_none() { return false; }
    if let Some(w) = words { said.push(w); }
    talk.resume();
    if let Some(w) = honeycrisp::pythia_host::resume_turn(m, slot, target) { *watch = Some(w); }
    true
}

/// The panel's lines at a hand-back: the agent's message, and what to do.
fn your_turn(panel: &mut honeycrisp::agent_panel::Panel, message: &str, win_h: usize) {
    use honeycrisp::agent_panel::Kind;
    eprintln!("[pythia] your turn: {message}");
    panel.push(Kind::End, &format!("your turn: {message}"), win_h);
    panel.push(Kind::Info, "Try it, then F6 or click here to reply; F4 = go on; F3 = End", win_h);
}

/// The host pointer over the window, top-down in points and clamped to the
/// content, with the content's size and whether the pointer is inside it.
/// On macOS the size comes from AppKit, as minifb's goes stale (see
/// `frontend::pointer_in`); elsewhere minifb's own answer is used.
fn host_pointer(window: &Window) -> Option<(f32, f32, usize, usize, bool)> {
    if let Some((px, py, w, h)) = capture::content_pointer(window.get_window_handle()) {
        if w < 1.0 || h < 1.0 { return None; }
        let (x, y, inside) = match honeycrisp::frontend::pointer_in(px, py, w, h) {
            Some((x, y)) => (x, y, true),
            None => (px.clamp(0.0, w - 1.0), (h - py).clamp(0.0, h - 1.0), false),
        };
        return Some((x as f32, y as f32, w as usize, h as usize, inside));
    }
    let (x, y) = window.get_mouse_pos(MouseMode::Clamp)?;
    let (ww, wh) = window.get_size();
    Some((x, y, ww, wh, window.get_mouse_pos(MouseMode::Discard).is_some()))
}

fn run_window(m: &mut Machine, args: &Args) -> Result<(), String> {
    // Agent mode: the agent's log in a panel to the right of the screen.
    // The debugger has one too, with no session until F6.
    let agent_ui = args.agent.is_some() || args.agent_debug;
    let panel_w = if agent_ui { 460 } else { 0 };
    let win_w = FB_W + panel_w;
    let win_h = FB_H * 2;
    let mut window = Window::new(
        "Honeycrisp",
        win_w,
        win_h,
        WindowOptions { scale: Scale::X1, resize: true, scale_mode: ScaleMode::AspectRatioStretch, ..WindowOptions::default() },
    )
    .map_err(|e| e.to_string())?;
    window.set_target_fps(60);
    let dump_path = std::env::var("HONEYCRISP_AUDIO_DUMP").ok();
    let doc_log = std::env::var("HONEYCRISP_DOC_LOG").ok();
    if doc_log.is_some() { m.sys.sound.log = Some(Vec::new()); }
    let audio = Arc::new(Mutex::new(AudioOut {
        q: VecDeque::new(), last: 0.0, primed: false, dump: dump_path.as_ref().map(|_| Vec::new()),
    }));
    let stream = start_audio(audio.clone());
    let mut typist = Typist { queue: args.typed.bytes().collect(), wait: args.type_delay };
    let mut screen = vec![0u32; win_w * win_h];
    let font = honeycrisp::video::Font::load();
    let mut panel = honeycrisp::agent_panel::Panel::new(panel_w.max(100));
    let mut agent_log: Option<honeycrisp::agent_panel::AgentLog> = None;
    // Where the user's words to a running session go (P7): host-only.
    let mut agent_said: Option<honeycrisp::slot::pythia::http::Interjections> = None;
    // The user's take-over (P7): asked for with F4 or the button; the input
    // is theirs once the machine holds (agent_held), and goes back on resume.
    let mut agent_take: Option<honeycrisp::slot::pythia::http::TakeOver> = None;
    let mut agent_held = false;
    // A session is a conversation (Maddy, 2026-10-18): the agent hands the
    // machine back (agent_yours) until F6's reply or F4; F3 ends it.
    let mut agent_talk: Option<honeycrisp::slot::pythia::http::Conversation> = None;
    let mut agent_yours = false;
    let agent_target = if args.agent_palimpsest { honeycrisp::pythia_host::Target::Palimpsest }
        else if args.agent_keyboard { honeycrisp::pythia_host::Target::Keyboard }
        else { honeycrisp::pythia_host::Target::Applesoft };
    let mut joystick = args.joystick;
    let mut crt = honeycrisp::crt::Crt::new(args.crt).with_age(args.crt_age).with_faults(&args.crt_faults);
    // Full screen is asked for once the window is on screen.
    let mut want_fullscreen = args.fullscreen;
    let mut self_test = SelfTest::new(args.self_test);
    let mut capture = capture::Capture::default();
    let mut capture_chord = CaptureChord::default();
    let mut title = String::new();
    // Agent demo: boot ROM 01 to Applesoft, plug in the Http-backed card,
    // grant input (code-equivalent), and let the agent pursue the goal.
    let mut agent_slot = None;
    // What the agent was last asked, for a follow-up message after it ends.
    let mut last_goal = args.agent.clone().unwrap_or_default();
    let mut panel_click_was = false;
    let mut cursor = honeycrisp::frontend::CursorLatch::default();
    // Palimpsest mode: the guest's driver owns the mailbox. The attach is
    // watched, and the session's end comes from the backend.
    let mut palimpsest_watch: Option<honeycrisp::pythia_host::AttachWatch> = None;
    let mut session_end = None;
    // The guest's pause (P6), for the panel and F6, and whether F6 has
    // explained it yet (after that, F6 takes the user's message: mailbox #16).
    let mut pause_watch = honeycrisp::pythia_host::PauseWatch::default();
    let mut pause_explained = false;
    if agent_ui {
        use honeycrisp::pythia_host as host;
        if args.agent_palimpsest && args.rom.is_some() {
            return Err("--agent-palimpsest runs on the built-in Palimpsest ROM: leave out --rom".into());
        }
        if !args.agent_keyboard && !args.agent_palimpsest {
            eprintln!("[pythia] booting ROM 01 to Applesoft...");
            host::boot_rom01_to_applesoft(m);
        }
        let url = std::env::var("PYTHIA_URL").unwrap_or_else(|_| "http://localhost:1234/v1".into());
        let url = url.trim_end_matches("/chat/completions").to_string();
        let model = std::env::var("PYTHIA_MODEL").unwrap_or_else(|_| "qwen3.6-35b-a3b-ud-mlx".into());
        let flags = [0, 1, 2, 3].map(|i| args.agent_params[i].as_deref());
        let params = agent_params(flags, std::env::var("PYTHIA_MAX_TOKENS").ok().as_deref())?;
        let context = agent_context(args.agent_context.as_deref(), std::env::var("PYTHIA_CONTEXT").ok().as_deref())?;
        let mut backend = honeycrisp::slot::pythia::http::Http::new(&url, &model).with_vision().with_params(params).with_max_steps(args.agent_steps)
            .with_context_tokens(context)
            .with_conversation();
        backend = if args.agent_palimpsest { backend.with_palimpsest() }
            else if args.agent_keyboard { backend.with_line_mode() } else { backend.with_applesoft_listing() };
        if let Ok(key) = std::env::var("PYTHIA_API_KEY") { backend = backend.with_api_key(key); }
        if let Ok(effort) = std::env::var("PYTHIA_REASONING") { backend = backend.with_reasoning(effort); }
        if args.agent_dma { backend = backend.with_dma(); }
        if args.agent_revise { backend = backend.with_goal_revision(); }
        if let Some(name) = &args.agent_user { backend = backend.with_user_name(name.clone()); }
        if let Some(dir) = log_dir(args.agent_log.as_deref(), std::env::var("PYTHIA_LOG_DIR").ok().as_deref()) {
            eprintln!("[pythia] logging agent runs for training to {}", dir.display());
            backend = backend.with_log_dir(dir);
        }
        if let Some(path) = &args.agent_notes {
            let notes = std::fs::read_to_string(path).map_err(|e| format!("--agent-notes {path}: {e}"))?;
            backend = backend.with_notes(notes);
        }
        agent_log = Some(backend.log());
        agent_said = Some(backend.interjections());
        agent_take = Some(backend.take_over());
        agent_talk = Some(backend.conversation());
        session_end = Some(backend.session_end());
        let card = honeycrisp::slot::pythia::Pythia::with_backend(4, Box::new(backend)).with_debugger(args.agent_debug);
        m.sys.insert_card(4, Box::new(card))?;
        if args.agent_debug {
            eprintln!("[pythia] debugger on: an uncaught error at >>> pauses; F6 brings in the agent (model {model} at {url})");
            panel.push(honeycrisp::agent_panel::Kind::Info, "debugger on: an error a program doesn't catch pauses; F6 then brings in Pythia", win_h);
        }
        // The debugger alone: no session, and no model call, until F6.
        if let Some(goal) = &args.agent {
            panel.push(honeycrisp::agent_panel::Kind::Info, &format!("goal: {goal}"), win_h);
            if args.agent_palimpsest {
                // Full control needs no grant; nothing is typed (mailbox #54).
                eprintln!("[pythia] full control: the agent runs code on Palimpsest; model {model} at {url}");
                panel.push(honeycrisp::agent_panel::Kind::Info, "full control: the agent runs code on this machine", win_h);
                palimpsest_watch = Some(host::start_palimpsest(m, 4, goal));
            } else {
                eprintln!("[pythia] CAP_INPUT granted (code-equivalent: the agent can type anything); model {model} at {url}");
                if args.agent_dma {
                    // The physical arm edge and the grant, both inside the trust window.
                    host::arm_dma(m, 4);
                    let caps = host::grant(m, 4, honeycrisp::slot::pythia::CAP_INPUT | honeycrisp::slot::pythia::CAP_DMA)
                        .unwrap_or_else(|e| { eprintln!("[pythia] grant refused: {e}"); 0 });
                    eprintln!("[pythia] DMA switch on, CAP_DMA granted (caps {caps:02X}): the agent may poke any bank-0 memory outside $C000-$CFFF");
                    panel.push(honeycrisp::agent_panel::Kind::Info, "DMA on: the agent can peek and poke memory", win_h);
                } else {
                    if let Err(e) = host::grant_input(m, 4) { eprintln!("[pythia] grant refused: {e}"); }
                }
                if args.agent_keyboard {
                    host::use_hardware_keyboard(m);
                    eprintln!("[pythia] agent keys go to the ADB keyboard: it can answer any prompt");
                } else {
                    host::declare_driver_memory(m, 4);
                }
                host::request(m, 4, honeycrisp::slot::pythia::op::PROMPT, goal.as_bytes());
                host::request(m, 4, honeycrisp::slot::pythia::op::AGENT, b"");
                panel.push(honeycrisp::agent_panel::Kind::Info, "the agent has the mouse; KILL or end the session to take it back", win_h);
            }
            agent_slot = Some(4u8);
            panel.push(honeycrisp::agent_panel::Kind::Info, "F5 = KILL: stops the agent at once", win_h);
        }
    }
    // What the agent is doing, for the window title: keys typed so far, the
    // last one, and how long since the model last acted (it thinks between).
    let mut agent_keys = 0u32;
    let mut agent_last: Option<u8> = None;
    let mut agent_since = Instant::now();
    // How the agent ended, for the title: "done: <answer>" or "failed: <why>".
    let mut agent_end: Option<String> = None;
    while window.is_open() {
        // An unfocused window gets no key-up events (Cmd-Tab away leaves
        // Command "held"), so it passes no modifiers to the guest.
        let focused = focused_from(window.is_active());
        let shift = focused && (window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift));
        let ctrl = focused && (window.is_key_down(Key::LeftCtrl) || window.is_key_down(Key::RightCtrl));
        let cmd = focused && (window.is_key_down(Key::LeftSuper) || window.is_key_down(Key::RightSuper));
        let opt = focused && (window.is_key_down(Key::LeftAlt) || window.is_key_down(Key::RightAlt));
        let caps = focused && (window.is_key_down(Key::CapsLock));
        let keypad = focused && window.get_keys().iter().any(|k| keypad_char(*k).is_some());
        use honeycrisp::adb::modkey::*;
        m.sys.adb.modifiers = (shift as u8) * SHIFT | (ctrl as u8) * CONTROL | (caps as u8) * CAPS
            | (cmd as u8) * COMMAND | (opt as u8) * OPTION | (keypad as u8) * KEYPAD;
        // Control+Command pressed and released alone toggles mouse capture.
        let other = window.get_keys().iter().any(|k| !matches!(k,
            Key::LeftCtrl | Key::RightCtrl | Key::LeftSuper | Key::RightSuper | Key::CapsLock));
        if capture_chord.step(focused, ctrl, cmd, other) && !capture.toggle() {
            eprintln!("mouse capture is only available on macOS");
        }
        self_test.tick(m);
        let arrows = [Key::Left, Key::Right, Key::Up, Key::Down];
        // Emulator keys act once per press, never on key repeat: a lost
        // key-up would otherwise repeat them forever.
        for k in window.get_keys_pressed(KeyRepeat::No) {
            match k {
                // KILL: the pump reports the end on its next look. It beats
                // a pause too, session or not (the card resets the machine).
                Key::F5 if agent_slot.is_some() => honeycrisp::pythia_host::kill(m, agent_slot.unwrap()),
                Key::F5 if pause_watch.open().is_some() => honeycrisp::pythia_host::kill(m, 4),
                // A reset never leaves a live worker: kill first.
                Key::F12 if agent_slot.is_some() => {
                    honeycrisp::pythia_host::reset(m, agent_slot.take());
                    eprintln!("[pythia] KILLED, then reset");
                    panel.push(honeycrisp::agent_panel::Kind::End, "KILLED by Reset: keyboard and mouse are yours", win_h);
                    agent_end = Some("KILLED".into());
                }
                Key::F12 => m.reset(),
                Key::F7 => self_test.trigger(),
                // A KILLED card refuses work until /RST. At a pause, F6
                // first brings in the agent to explain it (P6 (b)); after
                // that, and otherwise, it writes the agent a message.
                // End the session (a conversation's End): at once on the
                // user's turn, else after the agent's step in flight.
                Key::F3 if agent_slot.is_some() && agent_talk.is_some() => {
                    agent_talk.as_ref().unwrap().end();
                    eprintln!("[pythia] End");
                    panel.push(honeycrisp::agent_panel::Kind::Info, "ending the session", win_h);
                }
                // On the user's turn F4 gives the machine back: go on.
                Key::F4 if agent_slot.is_some() && agent_yours => {
                    if resume_conversation(m, agent_slot.unwrap(), agent_target, agent_talk.as_ref().unwrap(), agent_said.as_ref().unwrap(), None, &mut palimpsest_watch) {
                        agent_yours = false;
                        eprintln!("[pythia] resumed: go on");
                        panel.push(honeycrisp::agent_panel::Kind::Info, "you: go on (the agent has the machine again)", win_h);
                    }
                }
                // Take over from the agent and resume it (P7); KILL still works meanwhile.
                Key::F4 if agent_slot.is_some() && agent_take.is_some() => {
                    toggle_take_over(m, agent_take.as_ref().unwrap(), &mut agent_held, agent_target, &mut panel, win_h);
                }
                // During a session F6 writes into it; nothing is cancelled (P7).
                Key::F6 if agent_slot.is_some() && agent_said.is_some() => panel.start_input(),
                Key::F6 if agent_ui && agent_slot.is_none() && !honeycrisp::pythia_host::killed(m, 4) => {
                    if let Some(p) = pause_watch.open().cloned().filter(|_| !pause_explained) {
                        use honeycrisp::pythia_host as host;
                        eprintln!("[pythia] F6 at the pause: {}", p.summary());
                        panel.push(honeycrisp::agent_panel::Kind::Info, &format!("you: F6 at the pause ({})", p.at()), win_h);
                        if let Some(n) = host::carried_notice(m, 4) {
                            panel.push(honeycrisp::agent_panel::Kind::Problem, n, win_h);
                        }
                        palimpsest_watch = Some(host::start_pause_session(m, 4, &p, None));
                        last_goal = host::pause_goal(&p, None);
                        pause_explained = true;
                        agent_slot = Some(4u8);
                        agent_end = None;
                        agent_since = Instant::now();
                    } else if args.agent.is_some() || pause_watch.open().is_some() {
                        panel.start_input();
                    }
                }
                Key::F11 => joystick = !joystick,
                Key::F10 => {
                    let all = honeycrisp::crt::Monitor::ALL;
                    let i = all.iter().position(|&m| m == crt.monitor()).unwrap_or(0);
                    crt = honeycrisp::crt::Crt::new(all[(i + 1) % all.len()]).with_age(crt.age()).with_faults(&crt.faults());
                    eprintln!("monitor: {}", crt.monitor().label());
                }
                Key::F9 => {
                    let all = honeycrisp::crt::Age::ALL;
                    let i = all.iter().position(|&a| a == crt.age()).unwrap_or(0);
                    crt = honeycrisp::crt::Crt::new(crt.monitor()).with_age(all[(i + 1) % all.len()]).with_faults(&crt.faults());
                    eprintln!("tube: {}", crt.age().label());
                }
                _ => {}
            }
        }
        // Full screen on release: the transition swallows the key-up of a
        // key still held when it starts.
        if window.get_keys_released().contains(&Key::F8) {
            fullscreen::toggle(&window);
        }
        for k in window.get_keys_pressed(KeyRepeat::Yes) {
            if matches!(k, Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12) {
                continue;
            }
            // Typing a message to the agent: the keys are the panel's.
            if panel.composing() {
                match k {
                    Key::Enter | Key::NumPadEnter => {
                        if let Some(msg) = panel.take_input() {
                            use honeycrisp::pythia_host as host;
                            if let (Some(slot), Some(said), Some(talk), true) = (agent_slot, &agent_said, &agent_talk, agent_yours) {
                                // The user's turn: their reply resumes the agent.
                                if resume_conversation(m, slot, agent_target, talk, said, Some(&msg), &mut palimpsest_watch) {
                                    agent_yours = false;
                                    panel.push(honeycrisp::agent_panel::Kind::Info, &format!("you: {msg}"), win_h);
                                    eprintln!("[pythia] reply: {msg}");
                                }
                                continue;
                            }
                            if let (Some(_), Some(said)) = (agent_slot, &agent_said) {
                                // Queued for the agent's next look (P7).
                                said.push(msg.clone());
                                panel.push(honeycrisp::agent_panel::Kind::Info, &format!("you: {msg} (read at the agent's next look)"), win_h);
                                eprintln!("[pythia] interjection: {msg}");
                                continue;
                            }
                            if let Some(p) = pause_watch.open().cloned() {
                                // The user's words about the pause: the only way a
                                // steer is asked for (mailbox #16).
                                palimpsest_watch = Some(host::start_pause_session(m, 4, &p, Some(&msg)));
                                panel.push(honeycrisp::agent_panel::Kind::Info, &format!("you: {msg}"), win_h);
                                eprintln!("[pythia] at the pause: {msg}");
                                last_goal = host::pause_goal(&p, Some(&msg));
                                agent_slot = Some(4u8);
                                agent_end = None;
                                agent_since = Instant::now();
                                continue;
                            }
                            use honeycrisp::slot::pythia::{CAP_DMA, CAP_INPUT};
                            let outcome = agent_end.clone().unwrap_or_default();
                            let prompt = host::follow_up_prompt(&msg, &last_goal, &outcome);
                            let caps = if args.agent_dma { host::arm_dma(m, 4); CAP_INPUT | CAP_DMA } else { CAP_INPUT };
                            if args.agent_palimpsest {
                                palimpsest_watch = Some(host::start_palimpsest(m, 4, &prompt));
                            } else if let Err(e) = host::follow_up(m, 4, caps, args.agent_keyboard, &prompt) {
                                // A closed trust window can't widen the caps.
                                eprintln!("[pythia] follow-up refused: {e}");
                                panel.push(honeycrisp::agent_panel::Kind::Problem, "this needs F12 (reset): the agent can't be given more than it had", win_h);
                                continue;
                            }
                            panel.push(honeycrisp::agent_panel::Kind::Info, &format!("you: {msg}"), win_h);
                            if let Some(n) = host::carried_notice(m, 4) {
                                panel.push(honeycrisp::agent_panel::Kind::Problem, n, win_h);
                            }
                            eprintln!("[pythia] follow-up: {msg}");
                            last_goal = msg;
                            agent_slot = Some(4u8);
                            agent_end = None;
                            agent_since = Instant::now();
                        }
                    }
                    Key::Escape => panel.cancel_input(),
                    Key::Backspace | Key::Delete => panel.backspace(),
                    _ => {
                        if let Some(c) = ascii_for(k, shift || caps, false).or_else(|| shifted_symbol(k, shift)).or_else(|| keypad_char(k)) {
                            panel.type_char(c as char);
                        }
                    }
                }
                continue;
            }
            if joystick && arrows.contains(&k) {
                continue;
            }
            let c = keypad_char(k).or_else(|| ascii_for(k, shift || caps, ctrl)).or_else(|| shifted_symbol(k, shift));
            if let Some(c) = c {
                m.sys.adb.key_down(c);
                m.sys.adb.key_up();
            }
        }
        m.sys.adb.keys_down = if panel.composing() { 0 } else {
            window.get_keys().iter().filter(|k| keypad_char(**k).is_some() || ascii_for(**k, false, false).is_some()
                || shifted_symbol(**k, false).is_some()).count() as u32
        };
        // Joystick mode: arrows deflect paddles 0/1 fully; centred at rest.
        // The fire buttons are Open-Apple/Option, wired to $C061/$C062.
        if joystick {
            let axis = |neg: Key, pos: Key| match (window.is_key_down(neg), window.is_key_down(pos)) {
                (true, false) => 0u8,
                (false, true) => 255,
                _ => 128,
            };
            m.sys.paddles[0] = axis(Key::Left, Key::Right);
            m.sys.paddles[1] = axis(Key::Up, Key::Down);
        } else {
            m.sys.paddles[0] = 128;
            m.sys.paddles[1] = 128;
        }
        let agent = if !agent_ui {
            String::new()
        } else if let Some(end) = &agent_end {
            let end: String = end.chars().take(80).collect();
            format!("  [agent {end}  ·  {agent_keys} keys typed]")
        } else if agent_yours {
            "  [your turn: F6 reply  ·  F4 go on  ·  F3 end]".to_string()
        } else {
            let last = match agent_last {
                Some(13) => "  last: Return".to_string(),
                Some(k) => format!("  last: '{}'", (k & 0x7F) as char),
                None => String::new(),
            };
            format!("  [agent: thinking {}s  ·  {agent_keys} keys typed{last}  ·  F5 = KILL]", agent_since.elapsed().as_secs())
        };
        let new_title = format!("Honeycrisp{}{agent}{}{}",
            m.accel_status().map_or(String::new(), |s| format!("  [{s}]")),
            if joystick { "  [joystick: arrows, F11 off]" } else { "" },
            if capture.active() { "  [mouse captured: Ctrl+Cmd alone releases]" } else { "" });
        if new_title != title {
            window.set_title(&new_title);
            title = new_title;
        }
        let button = window.get_mouse_down(MouseButton::Left);
        if capture.active() {
            // Raw relative movement: 1 point = 1 pixel across, half a line down.
            capture.frame(1.0, 0.5, &mut m.sys.adb, button);
            if let Some(v) = cursor.want(false) { window.set_cursor_visibility(v); }
        } else if let Some((x, y, ww, wh, inside)) = host_pointer(&window) {
            // Absolute pointer: map the host pointer to a buffer pixel (the
            // buffer is scaled to fit the window, letterboxed) and steer the
            // guest there while it is over the window, unless it is over the
            // agent panel: wheel and scrollbar there.
            let (bx, by) = honeycrisp::frontend::to_buffer(x, y, ww, wh, win_w, win_h);
            if bx >= FB_W && panel_w > 0 {
                if let Some((_, dy)) = window.get_scroll_wheel() {
                    panel.scroll(-(dy / 6.0).round() as isize, win_h);
                }
                if button && !panel_click_was && panel.on_end(bx - FB_W, by) {
                    if let Some(talk) = &agent_talk {
                        talk.end();
                        panel.push(honeycrisp::agent_panel::Kind::Info, "ending the session", win_h);
                    }
                } else if button && !panel_click_was && agent_yours && panel.on_take_over(bx - FB_W, by) {
                    // [ RESUME AGENT ] on the user's turn: go on.
                    if let (Some(slot), Some(talk), Some(said)) = (agent_slot, &agent_talk, &agent_said) {
                        if resume_conversation(m, slot, agent_target, talk, said, None, &mut palimpsest_watch) {
                            agent_yours = false;
                            panel.push(honeycrisp::agent_panel::Kind::Info, "you: go on (the agent has the machine again)", win_h);
                        }
                    }
                } else if button && !panel_click_was && panel.on_take_over(bx - FB_W, by) {
                    if let Some(switch) = &agent_take {
                        toggle_take_over(m, switch, &mut agent_held, agent_target, &mut panel, win_h);
                    }
                } else if button && !panel_click_was && panel.on_kill(bx - FB_W, by) {
                    // The panel's KILL button (F5 needs fn on a Mac laptop);
                    // the pump reports the end on its next look.
                    if let Some(slot) = agent_slot { honeycrisp::pythia_host::kill(m, slot); }
                } else if button && panel.on_bar(bx - FB_W, panel_w) {
                    panel.drag_to(by.min(win_h - 1), win_h);
                } else if button && !panel_click_was && agent_slot.is_some() && agent_said.is_some() {
                    // A click in the log during a session: write into it (P7).
                    panel.start_input();
                } else if button && !panel_click_was && (args.agent.is_some() || pause_watch.open().is_some())
                    && agent_slot.is_none() && !honeycrisp::pythia_host::killed(m, 4) {
                    // A click in the log after the agent has ended, or at a
                    // pause: write to it.
                    panel.start_input();
                }
            } else if inside && (agent_slot.is_none() || agent_held || agent_yours) {
                // While the agent runs, the pointer is its: a resting host
                // pointer would pull the guest's back every frame. Taken
                // over, it's the user's.
                m.mouse_to(bx as i32, (by / 2) as i32, button);
            }
            panel_click_was = button;
            if let Some(v) = cursor.want(!(inside && m.guest_pointer().is_some())) {
                window.set_cursor_visibility(v);
            }
        }
        typist.tick(m);
        if let (Some(_), Some(switch)) = (agent_slot, &agent_take) {
            // Taken over: once the machine holds, nothing is in flight and
            // the keyboard and mouse are the user's.
            if switch.wanted() && switch.held() && !agent_held {
                honeycrisp::pythia_host::take_over(m);
                agent_held = true;
                panel.push(honeycrisp::agent_panel::Kind::Info, "You have the keyboard and mouse. [ RESUME AGENT ] (F4) or [ KILL ].", win_h);
            }
        }
        if agent_slot.is_none() && (agent_held || agent_take.as_ref().is_some_and(|s| s.wanted())) {
            // The session ended: a take-over ends with it.
            if let Some(s) = &agent_take { s.set(false); }
            agent_held = false;
        }
        if agent_slot.is_none() { agent_yours = false; }
        if agent_yours {
            // A take-over asked for before the hand-back is moot: the
            // machine is the user's already.
            if let Some(s) = agent_take.as_ref().filter(|s| s.wanted()) { s.set(false); }
            agent_held = false;
        }
        if let (Some(slot), false) = (agent_slot, agent_held || agent_yours) {
            honeycrisp::pythia_host::feed_keyboard(m, slot);
            honeycrisp::pythia_host::feed_mouse(m, slot);
        }
        // Audio is the clock: run 0, 1 or 2 emulated frames this display
        // frame to keep the queue near two frames' worth of samples.
        // (No audio device: minifb holds the window to 60 fps, one frame each.)
        let frames = if stream.is_none() { 1 } else { Pacer::by_audio(audio.lock().unwrap().q.len()) };
        for _ in 0..frames {
            m.run_frame();
            print_modem_notes(m);
            let mut a = audio.lock().unwrap();
            a.q.extend(m.sys.sound.samples.drain(..));
        }
        // The agent's vision tap has already read `fb` inside run_frame;
        // the monitor look is for the window only.
        crt.render(&m.sys.fb, FB_W, FB_H, &mut screen, win_w);
        // The activity lights, in the bottom border's right (window only:
        // the agent's vision tap reads `fb`, not this).
        let lamps = m.leds.lamps(m.present());
        honeycrisp::leds::draw(&mut screen, win_w, FB_W - 10, win_h - 24, &lamps, &font);
        if args.agent_debug || args.agent_palimpsest {
            // The guest's pause (P6): offered with no session running, only
            // noted during one (the agent sees it itself). No model call.
            use honeycrisp::agent_panel::Kind;
            use honeycrisp::pythia_host::{killed, paused_offer, PauseChange, KILLED_AT_PAUSE};
            match pause_watch.tick(m, 4) {
                Some(PauseChange::Opened(p)) => {
                    pause_explained = false;
                    eprintln!("[pythia] paused: {}", p.summary());
                    if agent_slot.is_none() {
                        panel.push(Kind::Problem, &paused_offer(&p), win_h);
                    } else {
                        panel.push(Kind::Info, &format!("paused: {}", p.summary()), win_h);
                    }
                }
                // A KILL at a pause resets the machine; a running session
                // reports its own KILL.
                Some(PauseChange::Closed) if killed(m, 4) => {
                    if agent_slot.is_none() { panel.push(Kind::End, KILLED_AT_PAUSE, win_h); }
                }
                Some(PauseChange::Closed) => panel.push(Kind::Info, "the pause closed", win_h),
                None => {}
            }
        }
        if let (Some(slot), true) = (agent_slot, args.agent_palimpsest) {
            // The guest's driver owns the mailbox (#61 P4-b): a KILL from
            // the card, the end from the backend, and the attach watched.
            use honeycrisp::agent_panel::Kind;
            use honeycrisp::pythia_host as host;
            use honeycrisp::slot::pythia::http::SessionEnd;
            let ended = if host::killed(m, slot) {
                Some((Kind::End, "KILLED: keyboard and mouse are yours (F12 revives the card)".to_string(), "KILLED".to_string()))
            } else if let Some(a @ (host::Attach::Abandoned | host::Attach::Refused(_))) = palimpsest_watch.as_mut().map(|w| w.tick(m, slot)) {
                host::request(m, slot, honeycrisp::slot::pythia::op::CANCEL, b"");
                Some(match a {
                    host::Attach::Refused(c) => (Kind::Problem, host::refused_message(c), format!("card error {c}")),
                    _ => (Kind::Problem, host::ATTACH_ABANDONED.to_string(), "attach abandoned".to_string()),
                })
            } else {
                session_end.as_ref().and_then(|e| e.lock().unwrap().take()).map(|e| match e {
                    SessionEnd::Done(a) => (Kind::End, format!("done: {a}"), format!("done: {a}")),
                    SessionEnd::Failed(e) => (Kind::Problem, format!("failed: {e}"), format!("failed: {e} (see terminal)")),
                    SessionEnd::Interrupted => (Kind::End, "cancelled".to_string(), "cancelled".to_string()),
                })
            };
            // A conversation's hand-back: the guest's driver has shown the
            // message at >>> and let go; the session waits for the user.
            if let Some(msg) = agent_talk.as_ref().and_then(|t| t.yours()).filter(|_| ended.is_none() && !agent_yours) {
                agent_yours = true;
                your_turn(&mut panel, &msg, win_h);
            }
            if let Some((kind, line, end)) = ended {
                eprintln!("[pythia] {line}");
                panel.push(kind, &line, win_h);
                // Offer only what works (mailbox #16): a pause still open
                // takes the user's message; with no --agent there is nothing else.
                match pause_watch.open().filter(|_| !host::killed(m, slot)) {
                    Some(p) => {
                        panel.push(Kind::Problem, &host::paused_offer(p), win_h);
                        panel.push(Kind::Info, host::PAUSE_MESSAGE_HINT, win_h);
                    }
                    None if args.agent.is_some() => panel.push(Kind::Info, "F6 or click here to send the agent a message", win_h),
                    None => {}
                }
                agent_slot = None;
                agent_end = Some(end);
                palimpsest_watch = None;
            }
        } else if let (Some(_), true) = (agent_slot, agent_yours) {
            // The user's turn (keyboard targets): nothing in flight. The
            // session ends on End (the backend's word) or KILL.
            use honeycrisp::slot::pythia::http::SessionEnd;
            let slot = agent_slot.unwrap();
            let end = if honeycrisp::pythia_host::killed(m, slot) { Some("KILLED".to_string()) } else {
                session_end.as_ref().and_then(|e| e.lock().unwrap().take()).map(|e| match e {
                    SessionEnd::Done(a) => format!("done: {a}"),
                    SessionEnd::Failed(e) => format!("failed: {e}"),
                    SessionEnd::Interrupted => "cancelled".to_string(),
                })
            };
            if let Some(end) = end {
                eprintln!("[pythia] {end}");
                panel.push(honeycrisp::agent_panel::Kind::End, &end, win_h);
                panel.push(honeycrisp::agent_panel::Kind::Info, "F6 or click here to send the agent a message", win_h);
                agent_slot = None;
                agent_end = Some(end);
            }
        } else if let Some(slot) = agent_slot {
            match honeycrisp::pythia_host::pump(m, slot) {
                // A conversation's hand-back (the backend said so before the
                // turn's last frame): the keyboard and mouse are the user's.
                honeycrisp::pythia_host::Step::Done(a) if agent_talk.as_ref().is_some_and(|t| t.yours().is_some()) => {
                    honeycrisp::pythia_host::release_input(m);
                    agent_yours = true;
                    your_turn(&mut panel, &a, win_h);
                }
                honeycrisp::pythia_host::Step::Done(a) => {
                    eprintln!("[pythia] done: {a}");
                    panel.push(honeycrisp::agent_panel::Kind::End, &format!("done: {a}  (keyboard is yours)"), win_h);
                    panel.push(honeycrisp::agent_panel::Kind::Info, "F6 or click here to send the agent a message", win_h);
                    agent_slot = None;
                    agent_end = Some(format!("done: {a}"));
                    honeycrisp::pythia_host::release_input(m);
                }
                honeycrisp::pythia_host::Step::Failed(e) => {
                    eprintln!("[pythia] error: {e}");
                    panel.push(honeycrisp::agent_panel::Kind::Problem, &format!("failed: {e}  (keyboard is yours)"), win_h);
                    panel.push(honeycrisp::agent_panel::Kind::Info, "F6 or click here to send the agent a message", win_h);
                    agent_slot = None;
                    agent_end = Some(format!("failed: {e} (see terminal)"));
                    honeycrisp::pythia_host::release_input(m);
                }
                honeycrisp::pythia_host::Step::Killed => {
                    eprintln!("[pythia] KILLED");
                    panel.push(honeycrisp::agent_panel::Kind::End, "KILLED: keyboard and mouse are yours (F12 revives the card)", win_h);
                    agent_slot = None;
                    agent_end = Some("KILLED".into());
                }
                honeycrisp::pythia_host::Step::Cancelled => {
                    eprintln!("[pythia] cancelled");
                    panel.push(honeycrisp::agent_panel::Kind::End, "cancelled: keyboard and mouse are yours", win_h);
                    panel.push(honeycrisp::agent_panel::Kind::Info, "F6 or click here to send the agent a message", win_h);
                    agent_slot = None;
                    agent_end = Some("cancelled".into());
                }
                honeycrisp::pythia_host::Step::Typed(k) => {
                    agent_keys += 1;
                    agent_last = Some(k);
                    agent_since = Instant::now();
                }
                honeycrisp::pythia_host::Step::Refused => {
                    eprintln!("[pythia] a proposal was refused");
                    panel.push(honeycrisp::agent_panel::Kind::Problem, "a proposal was refused", win_h);
                }
                _ => {}
            }
        }
        if panel_w > 0 {
            if let Some(log) = &agent_log {
                for (kind, text) in log.lock().unwrap().drain(..) { panel.push(kind, &text, win_h); }
            }
            panel.set_killable(agent_slot.is_some());
            // On the user's turn the button reads [ RESUME AGENT ]: go on.
            panel.set_take_over(agent_take.as_ref().filter(|_| agent_slot.is_some()).map(|s| s.wanted() || agent_yours));
            panel.set_end(agent_talk.is_some() && agent_slot.is_some());
            panel.draw(&mut screen, win_w, FB_W, panel_w, win_h, &font);
        }
        window.update_with_buffer(&screen, win_w, win_h).map_err(|e| e.to_string())?;
        if want_fullscreen {
            want_fullscreen = false;
            fullscreen::toggle(&window);
        }
    }
    drop(stream);
    if let (Some(path), Some(log)) = (doc_log, m.sys.sound.log.take()) {
        let text: String = log.iter().map(|(t, e)| format!("{:.4} {e}\n", *t as f64 / honeycrisp::timing::TICKS_PER_SECOND as f64)).collect();
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        eprintln!("DOC log: {path} ({} events)", log.len());
    }
    if let (Some(path), Some(d)) = (dump_path, audio.lock().unwrap().dump.take()) {
        write_wav(&path, &d)?;
        eprintln!("audio dump: {path} ({:.1} s)", d.len() as f32 / honeycrisp::sound::OUT_RATE as f32);
    }
    Ok(())
}

/// Write each inserted disk back to its file, if it changed.
fn write_back(m: &mut Machine, args: &Args) -> Result<(), String> {
    if args.hd_writeback || !args.hd_writeback_ids.is_empty() {
        for (id, path) in &args.hd {
            if !args.hd_writeback && !args.hd_writeback_ids.contains(id) { continue; }
            let Some(card) = m.scsi_mut() else { break };
            if !card.dirty(*id) { continue; }
            // In the form it came in: an .hdv stays an .hdv (scsi apm).
            let bytes = card.save(*id).ok_or(format!("{path}: no disk at SCSI ID {id}"))??;
            honeycrisp::frontend::write_atomic(std::path::Path::new(path), &bytes)?;
            eprintln!("saved {path}");
        }
    }
    for (i, path) in args.disks.iter().enumerate() {
        if !args.writeback[i] { continue; }
        let (Some(path), Some(img)) = (path, m.disk_image(i)) else { continue };
        let old = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        // Keep a 2IMG header and trailer: splice the data back in place.
        let new = honeycrisp::machine::splice_image(&old, img)?;
        if old != new {
            honeycrisp::frontend::write_atomic(std::path::Path::new(path), &new)?;
            eprintln!("saved {path}");
        }
    }
    Ok(())
}

fn main() {
    let result = parse_args().and_then(|args| {
        let mut m = build_machine(&args)?;
        match args.frames {
            Some(n) => run_headless(&mut m, &args, n),
            None => run_window(&mut m, &args),
        }?;
        if args.writeback.contains(&true) || args.hd_writeback || !args.hd_writeback_ids.is_empty() { write_back(&mut m, &args)?; }
        Ok(())
    });
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modem_is_off_unless_asked_for() {
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string()));
        let off = p(&[]).unwrap();
        assert!(!off.modem);
        assert!(build_machine(&off).unwrap().sys.modem.is_none());
        let on = p(&["--modem"]).unwrap();
        assert!(on.modem && on.modem_deny.deny.is_empty(), "nothing denied by default");
        assert!(build_machine(&on).unwrap().sys.modem.is_some());
        let deny = p(&["--modem-deny", "127.0.0.1:7,192.168.1.0/24"]).unwrap();
        assert!(deny.modem, "a deny list implies the modem");
        assert_eq!(deny.modem_deny.deny.len(), 2);
        assert!(p(&["--modem-deny", "bbs.local:23"]).is_err(), "names aren't deny entries: addresses are");
        assert!(p(&["--modem-allow", "127.0.0.1"]).is_err(), "the old flag is gone");
        assert!(p(&["--modem-pin", "bbs.example=/nonexistent.pem"]).is_err());
    }

    #[test]
    fn an_accelerator_is_fitted_only_when_asked_for() {
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string()));
        assert_eq!(build_machine(&p(&[]).unwrap()).unwrap().accel_status(), None);
        let m = build_machine(&p(&["--accel", "zip:8:8"]).unwrap()).unwrap();
        assert_eq!(m.accel_status().as_deref(), Some("ZipGSX 8 MHz 8K"));
        assert_eq!(build_machine(&p(&["--accel", "zip"]).unwrap()).unwrap().accel_status().as_deref(), Some("ZipGSX 8 MHz 8K"));
        assert_eq!(build_machine(&p(&["--accel", "zipplus:10"]).unwrap()).unwrap().accel_status().as_deref(), Some("ZipChip GS Plus 10 MHz 16K"));
        assert!(p(&["--accel", "zip:8:12"]).is_err(), "checked when parsed");
        let m = build_machine(&p(&["--accel", "zip:16:64:nocounter,nocps"]).unwrap()).unwrap();
        assert_eq!(m.accel_status().as_deref(), Some("ZipGSX 16 MHz 64K nocounter nocps"), "switches by name");
        assert!(p(&["--accel", "zip:16:64:turbo"]).is_err());
        assert!(p(&["--accel", "transwarp"]).is_err());
    }

    #[test]
    fn hard_disks_take_ids_in_order_and_a_slot() {
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string()));
        let a = p(&["--hd", "a.hdv", "--hd", "b.hda", "--scsi-slot", "5", "--scsi-rom", "r.bin"]).unwrap();
        assert_eq!((a.hd.clone(), a.scsi_slot, a.scsi_rom.clone()), (vec![(0, "a.hdv".to_string()), (1, "b.hda".to_string())], 5, Some("r.bin".to_string())));
        // #4: a launcher's disks keep their IDs, gaps and all; --hd fills the lowest free.
        let a = p(&["--hd-id", "2", "c.hda", "--hd", "a.hdv", "--hd", "b.hdv"]).unwrap();
        assert_eq!(a.hd.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2, 0, 1]);
        assert!(p(&["--hd-id", "7", "x"]).is_err() && p(&["--hd-id", "1", "x", "--hd-id", "1", "y"]).is_err());
        assert!(p(&["--writeback-hd"]).unwrap().hd_writeback && !p(&["--writeback-hd"]).unwrap().writeback.contains(&true));
        assert_eq!(p(&["--writeback-hd-id", "3"]).unwrap().hd_writeback_ids, [3]);
        assert!(p(&["--writeback-hd-id", "7"]).is_err());
        assert_eq!(p(&[]).unwrap().scsi_slot, 7, "slot 7 by default");
        assert!(p(&["--scsi-slot", "0"]).is_err() && p(&["--scsi-slot", "8"]).is_err());
        let eight: Vec<&str> = (0..8).flat_map(|_| ["--hd", "x"]).collect();
        assert!(p(&eight).err().unwrap().contains("at most 7"));
        assert!(p(&["--writeback"]).unwrap().hd_writeback, "--writeback covers hard disks");
        assert!(!p(&["--writeback-drive", "1"]).unwrap().hd_writeback, "a floppy drive's doesn't");
    }

    #[test]
    fn the_drive_volume_is_a_percentage_and_zero_is_no_drive_sound() {
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string()));
        assert_eq!(p(&[]).unwrap().drive_volume, 50);
        assert_eq!(p(&["--drive-volume", "30"]).unwrap().drive_volume, 30);
        assert_eq!(p(&["--drive-volume", "0"]).unwrap().drive_volume, p(&["--no-drive-sound"]).unwrap().drive_volume);
        assert_eq!(p(&["--no-drive-sound"]).unwrap().drive_volume, 0);
        assert!(p(&["--drive-volume", "101"]).is_err() && p(&["--drive-volume", "loud"]).is_err());
        if !std::path::Path::new("roms/341-0437-A.bin").exists() { return; }
        let f = std::env::temp_dir().join(format!("hc-drive-volume-{}.hdv", std::process::id()));
        std::fs::write(&f, honeycrisp::prodos::build(&[], "VOL", 1600).unwrap()).unwrap();
        let mut m = build_machine(&p(&["--hd", f.to_str().unwrap(), "--drive-volume", "30"]).unwrap()).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(m.scsi_mut().unwrap().drive_volume(), 30, "reaches the card");
    }

    #[test]
    fn the_drive_place_is_named_and_reaches_the_card() {
        use honeycrisp::scsi::room::Place;
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string()));
        assert_eq!(p(&[]).unwrap().drive_place, Place::UnderDesk);
        assert_eq!(p(&["--drive-place", "desk"]).unwrap().drive_place, Place::Desk);
        let e = p(&["--drive-place", "attic"]).err().unwrap();
        assert!(e.contains("bare, desk, room, under-desk"), "{e}");
        if !std::path::Path::new("roms/341-0437-A.bin").exists() { return; }
        let f = std::env::temp_dir().join(format!("hc-drive-place-{}.hdv", std::process::id()));
        std::fs::write(&f, honeycrisp::prodos::build(&[], "VOL", 1600).unwrap()).unwrap();
        let mut m = build_machine(&p(&["--hd", f.to_str().unwrap(), "--drive-place", "room"]).unwrap()).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(m.scsi_mut().unwrap().drive_place(), Place::Room, "reaches the card");
    }

    #[test]
    fn writeback_can_be_for_one_drive_or_both() {
        let p = |v: &[&str]| parse_from(v.iter().map(|s| s.to_string())).unwrap().writeback;
        assert_eq!(p(&[]), [false, false]);
        assert_eq!(p(&["--writeback"]), [true, true]);
        assert_eq!(p(&["--writeback-drive", "2"]), [false, true]);
        assert_eq!(p(&["--writeback-drive", "1", "--writeback-drive", "2"]), [true, true]);
        assert!(parse_from(["--writeback-drive", "3"].iter().map(|s| s.to_string())).is_err());
    }

    #[test]
    fn the_agents_parameters_come_from_flags_with_max_tokens_16000_unless_unset() {
        use honeycrisp::slot::pythia::http::Params;
        assert_eq!(agent_params([None; 4], None), Ok(Params { max_tokens: Some(16000), ..Params::default() }), "16000 (4000 cut reasoning models short), nothing else sent");
        assert_eq!(agent_params([None; 4], Some("8000")).unwrap().max_tokens, Some(8000), "PYTHIA_MAX_TOKENS still counts");
        assert_eq!(agent_params([None, None, Some("2000"), None], Some("8000")).unwrap().max_tokens, Some(2000), "the flag wins");
        assert_eq!(agent_params([None, None, Some("default"), None], Some("8000")).unwrap().max_tokens, None, "`default`: the provider's");
        assert_eq!(agent_params([Some("0.3"), Some("0.9"), None, Some("7")], None),
            Ok(Params { temperature: Some(0.3), top_p: Some(0.9), max_tokens: Some(16000), seed: Some(7) }));
        assert_eq!(agent_params([Some("default"), None, None, None], None).unwrap().temperature, None);
        let e = agent_params([Some("3"), None, None, None], None).unwrap_err();
        assert!(e.contains("--agent-temperature"), "names the flag: {e}");
        assert!(agent_params([None, None, None, Some("-1")], None).unwrap_err().contains("--agent-seed"));
    }

    #[test]
    fn the_agents_context_size_comes_from_the_flag_else_pythia_context_else_32000() {
        assert_eq!(agent_context(None, None), Ok(32_000));
        assert_eq!(agent_context(None, Some(" 64000 ")), Ok(64_000), "PYTHIA_CONTEXT");
        assert_eq!(agent_context(Some("16000"), Some("64000")), Ok(16_000), "the flag wins");
        assert!(agent_context(Some("lots"), None).unwrap_err().contains("--agent-context"));
        assert!(agent_context(None, Some("0")).unwrap_err().contains("PYTHIA_CONTEXT"));
        let a = parse_from(["--agent-context", "100000"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!(a.agent_context.as_deref(), Some("100000"));
        assert!(USAGE.contains("--agent-context N"));
    }

    #[test]
    fn the_training_log_dir_comes_from_the_flag_else_the_environment() {
        assert_eq!(log_dir(None, None), None, "off unless asked for");
        assert_eq!(log_dir(Some("/a"), Some("/b")), Some("/a".into()), "the flag wins");
        assert_eq!(log_dir(None, Some("/b")), Some("/b".into()));
        assert_eq!(log_dir(None, Some("  ")), None, "an empty setting is no log");
        let home = std::env::var("HOME").unwrap();
        assert_eq!(log_dir(Some("~/runs"), None), Some(std::path::Path::new(&home).join("runs")));
    }

    #[test]
    fn mouse_capture_toggles_on_a_bare_control_command_release() {
        // (control, command, another key down) per frame; true = toggle.
        let run = |frames: &[(bool, bool, bool)]| {
            let mut c = CaptureChord::default();
            frames.iter().map(|&(ctrl, cmd, other)| c.step(true, ctrl, cmd, other)).collect::<Vec<_>>()
        };
        let toggles = |frames: &[(bool, bool, bool)]| run(frames).iter().filter(|&&t| t).count();
        let (n, b) = (false, true);
        // The bare chord: toggles once, on the release, not the press.
        assert_eq!(run(&[(b, n, n), (b, b, n), (b, b, n), (n, n, n)]), [false, false, false, true]);
        // Either release order.
        assert_eq!(toggles(&[(b, b, n), (n, b, n), (n, n, n)]), 1, "Control first");
        assert_eq!(toggles(&[(b, b, n), (b, n, n), (n, n, n)]), 1, "Command first");
        // Twice is two toggles.
        assert_eq!(toggles(&[(b, b, n), (n, n, n), (b, b, n), (n, n, n)]), 2);
        // Chords never toggle: Escape (the CDA menu), Reset (F12), any key,
        // even one pressed while only one of the pair is still held.
        assert_eq!(toggles(&[(b, b, n), (b, b, b), (b, b, n), (n, n, n)]), 0, "Control-Command-Escape");
        assert_eq!(toggles(&[(b, b, b), (n, n, n)]), 0, "key with the chord from the start");
        assert_eq!(toggles(&[(b, b, n), (b, n, n), (b, n, b), (n, n, n)]), 0, "key during the release");
        // ...and a spoiled chord doesn't leak into the next one.
        assert_eq!(toggles(&[(b, b, b), (n, n, n), (b, b, n), (n, n, n)]), 1);
        // Only one of the pair, with or without keys: never.
        assert_eq!(toggles(&[(b, n, n), (n, n, n), (n, b, n), (n, n, n), (b, n, b), (n, n, n)]), 0);
        // Losing focus while held (Cmd-Tab away) drops the chord: no toggle.
        let mut c = CaptureChord::default();
        assert!(!c.step(true, b, b, n));
        assert!(!c.step(false, n, n, n), "unfocused: modifiers read as up");
        assert!(!c.step(true, n, n, n));
    }

    #[test]
    fn a_focused_window_passes_its_modifiers_on_macos() {
        // minifb 0.29's macOS is_active() is inverted (mfb_is_active(..) == 0
        // while OSXWindow sets is_active = true on becoming key), so a focused
        // window read as unfocused and Shift, Control, Command and Option
        // never reached the guest.
        if cfg!(target_os = "macos") {
            assert!(focused_from(false), "minifb says not active: the window is focused");
            assert!(!focused_from(true));
        } else {
            assert!(focused_from(true));
        }
        // The workaround is tied to that version: recheck it on any upgrade.
        let lock = include_str!("../Cargo.lock");
        assert!(lock.contains("name = \"minifb\"\nversion = \"0.29.0\""),
            "minifb changed: check whether macOS is_active() is still inverted, then update focused_from");
    }

    #[test]
    fn serial_output_reaches_the_terminal_with_no_raw_control_bytes() {
        // A guest writing ESC to the serial port can't drive the terminal.
        let l = serial_line(b"hi\x1b[2J\r\nok\n");
        assert!(!l.contains('\x1b') && !l.contains('\r'), "{l:?}");
        assert_eq!(l, "serial out: hi\\x1B[2J\\x0D\nok\n");
    }

    #[test]
    fn on_the_users_turn_a_reply_or_f4_resumes_the_agent_with_its_way_in() {
        // Maddy, 2026-10-18: F6's reply (words) or F4 (none) gives the
        // machine back; only on the user's turn.
        use honeycrisp::slot::pythia::http::{Conversation, Interjections};
        use honeycrisp::pythia_host::{card_busy, Target};
        let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
        let card = honeycrisp::slot::pythia::Pythia::with_backend(4, Box::new(honeycrisp::slot::pythia::backend::Echo::new()));
        m.sys.insert_card(4, Box::new(card)).unwrap();
        m.reset();
        let (talk, said) = (Conversation::default(), Interjections::default());
        let mut watch = None;
        assert!(!resume_conversation(&mut m, 4, Target::Palimpsest, &talk, &said, Some("x"), &mut watch), "not their turn");
        assert!(said.drain().is_empty() && watch.is_none() && !card_busy(&mut m, 4), "nothing done");
        talk.handed_back(Some("Try it: import HI"));
        assert!(resume_conversation(&mut m, 4, Target::Palimpsest, &talk, &said, Some("make it shout"), &mut watch));
        assert_eq!(talk.yours(), None, "the agent's again");
        assert_eq!(said.drain(), ["make it shout"], "their words, as theirs");
        assert!(watch.is_some() && card_busy(&mut m, 4), "the driver attached again, the card busy with the session");
        talk.handed_back(Some("again"));
        assert!(resume_conversation(&mut m, 4, Target::Palimpsest, &talk, &said, None, &mut watch));
        assert!(said.drain().is_empty(), "F4: no words, go on");
    }

    #[test]
    fn the_numeric_keypad_types_its_characters() {
        assert_eq!(keypad_char(Key::NumPad8), Some(b'8'));
        assert_eq!(keypad_char(Key::NumPad0), Some(b'0'));
        assert_eq!(keypad_char(Key::NumPadDot), Some(b'.'));
        assert_eq!(keypad_char(Key::NumPadPlus), Some(b'+'));
        assert_eq!(keypad_char(Key::NumPadEnter), Some(0x0D));
        assert_eq!(keypad_char(Key::Key8), None, "the top row isn't the keypad");
    }
}

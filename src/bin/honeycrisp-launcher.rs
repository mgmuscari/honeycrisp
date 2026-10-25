//! A launcher for the emulator: saved machine configurations, ROM and disk
//! pickers, and a Launch button that starts `honeycrisp` with the right flags.
//!
//! Configurations live in ~/Library/Application Support/Honeycrisp/launcher.json;
//! private disk copies (for "keep changes in a private copy") live in
//! ~/Library/Application Support/Honeycrisp/copies/<config>/.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use eframe::egui;
use honeycrisp::accel::catalog;
use honeycrisp::amp::AudioFault;
use honeycrisp::board::{Channel, Contact, Fault as BoardFault, Profile, Site};
use honeycrisp::crt::{Age, Fault, Monitor};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Changes {
    /// Run read-only: whatever the guest writes is lost at quit.
    Discard,
    /// Copy the image once into the launcher's own folder and save there.
    PrivateCopy,
    /// Save straight back into the chosen image file.
    Original,
}

/// How the agent's keys reach the machine.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum AgentInput {
    /// Boot ROM 01 to Applesoft; keys go through the driver's input queue,
    /// and the agent sees the BASIC program and run state.
    Applesoft,
    /// Boot as configured; keys go to the ADB keyboard (any program).
    Keyboard,
    /// The built-in Palimpsest; the agent runs Threadsnake code through the
    /// ROM's own driver (full control: KILL and the audit log are the limits).
    Palimpsest,
}

/// The Pythia agent for a machine. The API key itself is never stored:
/// `key_var` names a line in ~/.tokens, read at launch.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct AgentSettings {
    goal: String,
    input: AgentInput,
    dma: bool,
    notes: Option<String>,
    endpoint: String,
    model: String,
    key_var: String,
    reasoning: String,
    /// Tokens per model call; None: the provider's default (not sent).
    max_tokens: Option<u32>,
    steps: usize,
    /// Sampling parameters; None: the provider's default (not sent).
    #[serde(default)]
    temperature: Option<f64>,
    #[serde(default)]
    top_p: Option<f64>,
    #[serde(default)]
    seed: Option<u64>,
    /// The agent may revise its own goal.
    #[serde(default)]
    revise: bool,
    /// Palimpsest only: Pythia is the debugger (an uncaught error pauses,
    /// F6 brings the agent in). With no goal, no session starts.
    #[serde(default)]
    debug: bool,
    /// What the agent's history calls you when you type into a session or
    /// take over ("<name> says: ..."). Never built in (mailbox #22).
    #[serde(default = "default_user_name")]
    user_name: String,
    /// Where each run is logged for training (`--agent-log`); None: not
    /// logged. On by default, saved settings included.
    #[serde(default = "default_log_dir")]
    log_dir: Option<String>,
    /// The agent's context size in tokens (`--agent-context`).
    #[serde(default = "default_context_tokens")]
    context_tokens: usize,
}

fn default_context_tokens() -> usize {
    honeycrisp::slot::pythia::budget::DEFAULT_TOKENS
}

fn default_user_name() -> String {
    "User".into()
}

/// The training log's home: one JSONL file per agent run.
const DEFAULT_LOG_DIR: &str = "~/Honeycrisp/agent-runs";

fn default_log_dir() -> Option<String> {
    Some(DEFAULT_LOG_DIR.into())
}

impl AgentSettings {
    fn new(goal: String) -> Self {
        AgentSettings {
            goal, input: AgentInput::Applesoft, dma: false, notes: None,
            endpoint: LMSTUDIO.0.into(), model: LMSTUDIO.1.into(), key_var: String::new(),
            reasoning: String::new(), max_tokens: Some(4000), steps: 40, revise: false, debug: false, user_name: default_user_name(),
            log_dir: default_log_dir(), temperature: None, top_p: None, seed: None, context_tokens: default_context_tokens(),
        }
    }
}

/// Endpoint presets: (URL, model, key variable in ~/.tokens).
const LMSTUDIO: (&str, &str, &str) = ("http://localhost:1234/v1", "qwen3.6-35b-a3b-ud-mlx", "");
const OPENROUTER: (&str, &str, &str) = ("https://openrouter.ai/api/v1", "deepseek/deepseek-v4.1-flash-1017", "OPENROUTER_TOKEN");

/// `VAR=value` (optionally `export`, optionally quoted) from a tokens file.
fn token_from(file: &str, var: &str) -> Option<String> {
    file.lines().find_map(|l| {
        let l = l.trim().strip_prefix("export ").unwrap_or(l.trim());
        let (k, v) = l.split_once('=')?;
        (k.trim() == var).then(|| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
    })
}

/// The emulator flags and environment for an agent. The key goes only in
/// the environment (never on the command line, which `ps` shows).
fn agent_launch(a: &AgentSettings, tokens: &str) -> Result<(Vec<String>, Vec<(String, String)>), String> {
    let debug = a.debug && a.input == AgentInput::Palimpsest;
    let mut args = vec!["--agent-steps".to_string(), a.steps.to_string()];
    // The debugger alone starts no session: nothing happens until F6.
    if !(debug && a.goal.trim().is_empty()) {
        args.splice(0..0, ["--agent".to_string(), a.goal.clone()]);
    }
    if debug { args.push("--agent-debug".into()); }
    args.extend(["--agent-user".to_string(), a.user_name.clone()]);
    match a.input {
        AgentInput::Keyboard => args.push("--agent-keyboard".into()),
        AgentInput::Palimpsest => args.push("--agent-palimpsest".into()),
        AgentInput::Applesoft => {}
    }
    // Full control has no DMA to grant.
    if a.dma && a.input != AgentInput::Palimpsest { args.push("--agent-dma".into()); }
    if a.revise { args.push("--agent-revise".into()); }
    if let Some(n) = &a.notes { args.push("--agent-notes".into()); args.push(n.clone()); }
    if let Some(d) = a.log_dir.as_deref().filter(|d| !d.trim().is_empty()) { args.extend(["--agent-log".to_string(), d.to_string()]); }
    args.extend(["--agent-context".to_string(), a.context_tokens.to_string()]);
    // Unset parameters aren't sent; max_tokens, which the CLI defaults to
    // 4000, is unset by saying so.
    if let Some(t) = a.temperature { args.extend(["--agent-temperature".to_string(), t.to_string()]); }
    if let Some(p) = a.top_p { args.extend(["--agent-top-p".to_string(), p.to_string()]); }
    args.extend(["--agent-max-tokens".to_string(), a.max_tokens.map_or("default".to_string(), |n| n.to_string())]);
    if let Some(s) = a.seed { args.extend(["--agent-seed".to_string(), s.to_string()]); }
    let mut env = vec![
        ("PYTHIA_URL".to_string(), a.endpoint.clone()),
        ("PYTHIA_MODEL".to_string(), a.model.clone()),
    ];
    if !a.reasoning.is_empty() { env.push(("PYTHIA_REASONING".into(), a.reasoning.clone())); }
    if !a.key_var.is_empty() {
        let key = token_from(tokens, &a.key_var).ok_or_else(|| format!("{} is not in ~/.tokens", a.key_var))?;
        env.push(("PYTHIA_API_KEY".into(), key));
    }
    Ok((args, env))
}

/// A parameter that may be left to the provider: a check box, and the
/// value's editor while it's on. True when either changed.
fn optional<T: Copy>(ui: &mut egui::Ui, v: &mut Option<T>, on: T, edit: impl FnOnce(&mut egui::Ui, &mut T) -> egui::Response) -> bool {
    ui.horizontal(|ui| {
        let mut set = v.is_some();
        let mut changed = ui.checkbox(&mut set, "").on_hover_text("Off: the provider's default (not sent).").changed();
        if changed { *v = set.then_some(on); }
        match v {
            Some(x) => changed |= edit(ui, x).changed(),
            None => { ui.weak("provider default"); }
        }
        changed
    }).inner
}

fn tokens_file() -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    std::fs::read_to_string(home.join(".tokens")).unwrap_or_default()
}

/// The OpenRouter default before 2026-10-18 (Maddy moved it to -1017).
const OLD_OPENROUTER_MODEL: &str = "deepseek/deepseek-v4.1-flash";

/// Settings saved before the agent section existed: a bare goal; and an
/// agent on the old OpenRouter default moves to today's.
fn migrate(saved: &mut Saved) {
    for c in &mut saved.configs {
        if let Some(a) = c.agent.as_mut().filter(|a| a.model == OLD_OPENROUTER_MODEL) { a.model = OPENROUTER.1.into(); }
        if let Some(goal) = c.agent_goal.take() {
            c.agent.get_or_insert_with(|| AgentSettings::new(goal));
        }
        for f in std::mem::take(&mut c.crt_faults) {
            if !c.crt_fault_levels.iter().any(|&(g, _)| g == f) { c.crt_fault_levels.push((f, 1.0)); }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Config {
    name: String,
    /// None = the built-in Palimpsest ROM.
    rom: Option<String>,
    disks: [Option<String>; 2],
    /// Each drive's disk was made here (New): it saves in place whatever
    /// `changes` says, since there's no original to protect.
    #[serde(default)]
    fresh: [bool; 2],
    /// Hard disks on the Apple II SCSI Card, by SCSI ID 0-6: Remove leaves
    /// a gap and Add takes the lowest free ID, so a disk keeps its ID and
    /// its place in the boot order (scsi mailbox #4).
    #[serde(default)]
    hard_disks: [Option<String>; 7],
    /// Each hard disk was made here (New Blank): it saves in place.
    #[serde(default)]
    hd_fresh: [bool; 7],
    /// The card's ROM, 341-0437-A; None: the emulator's default,
    /// roms/341-0437-A.bin. The card is fitted only with a hard disk.
    #[serde(default)]
    scsi_rom: Option<String>,
    #[serde(default = "default_scsi_slot")]
    scsi_slot: usize,
    /// The hard disks' sound, 0-100% (50: as tuned; 0: off).
    #[serde(default = "default_drive_volume")]
    drive_volume: u8,
    /// Where the hard disks are heard from (scsi::room::Place's name);
    /// None: never chosen, so the default, whatever it is now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drive_place: Option<String>,
    ram_kb: usize,
    joystick: bool,
    /// The monitor look (display only; the agent sees clean pixels).
    #[serde(default)]
    crt: Monitor,
    #[serde(default)]
    crt_age: Age,
    /// Older settings: faults on or off (see `migrate`).
    #[serde(default, skip_serializing)]
    crt_faults: Vec<Fault>,
    /// Faults and their strengths (0-2).
    #[serde(default)]
    crt_fault_levels: Vec<(Fault, f32)>,
    /// Audio faults and their strengths (0-2).
    #[serde(default)]
    audio_faults: Vec<(AudioFault, f32)>,
    /// Some = a broken board: cracked joints and failing parts.
    #[serde(default)]
    board: Option<Profile>,
    /// Show a broken board's faults (off: diagnose it yourself).
    #[serde(default)]
    board_shown: bool,
    /// Run the ROM's self-test (Control-Command-Option-Reset) at launch.
    #[serde(default)]
    self_test: bool,
    /// A dump of the ADB microcontroller's ROM (the self-test checksums it).
    #[serde(default)]
    adb_rom: Option<String>,
    #[serde(default)]
    fullscreen: bool,
    changes: Changes,
    /// Older settings: the goal alone (see `migrate`).
    #[serde(default, skip_serializing)]
    agent_goal: Option<String>,
    /// Some = the Pythia agent runs on this machine.
    #[serde(default)]
    agent: Option<AgentSettings>,
    /// The deck UI library's disk in drive 2 (3.5"): deck_args.
    #[serde(default)]
    deck: bool,
    /// A modem on the modem port (dial-out): modem_args. Off by default.
    #[serde(default)]
    modem: bool,
    /// Addresses the modem never dials (--modem-deny). (An older
    /// settings file's modem_allow, the allow list of the deny-private
    /// default, is ignored: it never becomes a deny list.)
    #[serde(default)]
    modem_deny: String,
    /// Some = a ZipGS accelerator card (accel_args). None by default.
    #[serde(default)]
    accel: Option<ZipSettings>,
}

/// A ZipGS (docs/design/accelerators.md): its model, clock and cache
/// size, its switches, and the 1500's DMA kit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct ZipSettings {
    /// A `catalog::MODELS` name. Saved before models: the ZipGSX, which
    /// is what the old `zip` spec is.
    #[serde(default = "ZipSettings::old_model")]
    model: String,
    mhz: u32,
    cache_kb: u32,
    /// DIP switches set differently from the manual's, by name
    /// (`accel::zip::Dips::set`). Empty: as shipped.
    #[serde(default)]
    switches: Vec<String>,
    /// The model's DMA kit is fitted (`catalog::Model::dma_kit`).
    #[serde(default)]
    dma_kit: bool,
}

impl ZipSettings {
    fn old_model() -> String { "zipgsx".into() }

    fn of(model: &str, mhz: u32, cache_kb: u32, switches: Vec<String>) -> Self {
        ZipSettings { model: model.into(), mhz, cache_kb, switches, dma_kit: false }
    }

    /// Its catalog entry (the ZipGSX for a name the catalog doesn't know).
    fn catalog(&self) -> &'static catalog::Model {
        catalog::model(&self.model).unwrap_or_else(|| catalog::model("zipgsx").expect("the ZipGSX"))
    }

    /// Another model: the clock and switches carry over; a cache size or
    /// DMA kit the new one doesn't have doesn't.
    fn set_model(&mut self, name: &str) {
        let Some(m) = catalog::model(name) else { return };
        self.model = m.name.into();
        if !m.cache_kb.contains(&self.cache_kb) { self.cache_kb = m.default_kb; }
        if m.dma_kit.is_none() { self.dma_kit = false; }
    }

    /// The `--accel` spec.
    fn spec(&self) -> String {
        let mut sw = Vec::new();
        if self.dma_kit && self.catalog().dma_kit.is_some() { sw.push("dma".to_string()); }
        sw.extend(self.switches.iter().cloned());
        let s = format!("{}:{}:{}", self.catalog().name, self.mhz, self.cache_kb);
        if sw.is_empty() { s } else { format!("{s}:{}", sw.join(",")) }
    }

    /// The DIP switches as set: the manual's, with `switches` applied.
    fn dips(&self) -> honeycrisp::accel::zip::Dips {
        let mut d = honeycrisp::accel::zip::Dips::default();
        for s in &self.switches { let _ = d.set(s); }
        d
    }

    /// A catalog switch (`catalog::SWITCHES`), on or off.
    fn switch(&self, name: &str) -> bool { self.dips().get(name).unwrap_or(false) }

    /// Set one; `switches` keeps only the ones that differ from the manual.
    fn set_switch(&mut self, name: &str, on: bool) {
        let mut d = self.dips();
        if d.put(name, on).is_ok() { self.switches = d.names(); }
    }
}

impl Config {
    fn new(name: &str) -> Self {
        Config {
            name: name.into(),
            rom: None,
            disks: [None, None],
            fresh: [false, false],
            hard_disks: Default::default(),
            hd_fresh: [false; 7],
            scsi_rom: None,
            scsi_slot: default_scsi_slot(),
            drive_volume: default_drive_volume(),
            drive_place: None,
            ram_kb: 1152,
            joystick: false,
            crt: Monitor::Clean,
            crt_age: Age::New,
            crt_faults: Vec::new(),
            crt_fault_levels: Vec::new(),
            audio_faults: Vec::new(),
            board: None,
            board_shown: false,
            self_test: false,
            adb_rom: None,
            fullscreen: false,
            changes: Changes::PrivateCopy,
            agent_goal: None,
            agent: None,
            deck: false,
            modem: false,
            modem_deny: String::new(),
            accel: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    configs: Vec<Config>,
    selected: usize,
}

/// Before the emulator was Honeycrisp its settings lived in `old`: move them
/// over once, unless the new folder already exists.
fn adopt_old_support(old: &Path, new: &Path) {
    if old.is_dir() && !new.exists() {
        if let Err(e) = std::fs::rename(old, new) { eprintln!("moving {} to {}: {e}", old.display(), new.display()); }
    }
}

fn support_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = home.join("Library/Application Support/Honeycrisp");
    adopt_old_support(&home.join("Library/Application Support/iigs"), &dir);
    dir
}

fn settings_path() -> PathBuf {
    support_dir().join("launcher.json")
}

/// The emulator binary: next to this launcher (cargo puts both in the same
/// target directory), else whatever `honeycrisp` is on PATH.
/// The web relay: next to this launcher, else on PATH.
fn relay_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("honeycrisp-relay")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("honeycrisp-relay"))
}

/// Start the relay on localhost with the launcher's token file; its log
/// goes beside the machines' logs.
fn start_relay() -> Result<Child, String> {
    let log = support_dir().join("logs").join("relay.log");
    if let Some(dir) = log.parent() { std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; }
    let out = std::fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    Command::new(relay_path())
        .args(["--token-file", &honeycrisp::relay::token_path().to_string_lossy()])
        .stdout(out).stderr(err)
        .spawn().map_err(|e| format!("could not start {}: {e}", relay_path().display()))
}

fn emulator_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("honeycrisp")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("honeycrisp"))
}

/// What a file is, judged from its size and header.
fn describe_image(path: &str) -> String {
    let Ok(meta) = std::fs::metadata(path) else { return "missing".into() };
    let len = meta.len();
    let two_img = std::fs::read(path).ok().filter(|d| d.len() >= 4 && &d[..4] == b"2IMG").is_some();
    match (two_img, len) {
        (true, _) => "2IMG image".into(),
        (_, 819_200) => "3.5\" 800K".into(),
        (_, 143_360) => "5.25\" 140K".into(),
        (_, 131_072) => "128K ROM (ROM 00/01)".into(),
        (_, 262_144) => "256K ROM (ROM 03)".into(),
        (_, n) => format!("{n} bytes - not a size the emulator knows"),
    }
}

/// A blank disk's volume name, from its file's name by ProDOS's rule:
/// letters, digits and periods, upper case, a letter first, 15 at most.
fn volume_for(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_uppercase()).unwrap_or_default();
    let mut v: String = stem.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
    if v.chars().all(|c| c == '.') { v.clear(); }
    if v.is_empty() { return "UNTITLED".into(); }
    if !v.starts_with(|c: char| c.is_ascii_alphabetic()) { v.insert(0, 'D'); }
    v.chars().take(15).collect()
}

/// Write a freshly formatted ProDOS disk of `kb` (140 or 800) at `path`,
/// dated now, named for its file, holding an empty PYNAMES so Threadsnake
/// can write any Python name to it: the web page's New Blank Disk.
fn make_blank(path: &Path, kb: u32) -> Result<(), String> {
    use honeycrisp::prodos::{blank_at, prodos_stamp, BLOCKS_140K, BLOCKS_800K};
    let blocks = if kb == 140 { BLOCKS_140K } else { BLOCKS_800K };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let img = blank_at(&volume_for(path), blocks, prodos_stamp(now))?;
    honeycrisp::frontend::write_atomic(path, &img).map_err(|e| format!("couldn't write {e}"))
}

fn default_scsi_slot() -> usize {
    honeycrisp::slot::scsi::DEFAULT_SLOT
}

fn default_drive_volume() -> u8 {
    honeycrisp::slot::scsi::DEFAULT_DRIVE_VOLUME
}

fn default_drive_place() -> String {
    honeycrisp::scsi::room::Place::default().name().into()
}

/// The place a config hears its drives from: its choice, or the default.
fn drive_place(cfg: &Config) -> String {
    cfg.drive_place.clone().unwrap_or_else(default_drive_place)
}

/// What a hard-disk file is: a partitioned disk, a ProDOS volume, a blank.
fn describe_hd(path: &str) -> String {
    let Ok(d) = std::fs::read(path) else { return "missing".into() };
    let mb = d.len() as f64 / 1_048_576.0;
    match honeycrisp::scsi::apm::format_of(&d) {
        Ok(f) => format!("{mb:.1} MB {}", honeycrisp::scsi::apm::format_words(f)),
        Err(e) => e,
    }
}

/// A new blank hard disk's partitions' names, from its file's name: the
/// one name alone, or numbered (WORK1, WORK2, ...) within ProDOS's 15.
fn hd_volume_names(path: &Path, parts: usize) -> Vec<String> {
    let base = volume_for(path);
    if parts == 1 { return vec![base]; }
    (1..=parts).map(|i| {
        let n = i.to_string();
        format!("{}{n}", base.chars().take(15 - n.len()).collect::<String>())
    }).collect()
}

/// Write a new blank hard disk of `blocks` at `path` (an .hda: Apple
/// Partition Map, ProDOS partitions of at most 65,535 blocks, named for the
/// file). The names it got.
fn make_blank_hd(path: &Path, blocks: u32) -> Result<Vec<String>, String> {
    use honeycrisp::scsi::apm::{blank, blank_layout};
    let names = hd_volume_names(path, blank_layout(blocks).len());
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let img = blank(blocks, &refs, honeycrisp::prodos::prodos_stamp(now))?;
    honeycrisp::frontend::write_atomic(path, &img).map_err(|e| format!("couldn't write {e}"))?;
    Ok(names)
}

/// The hard disks' flags: each at its ID, from a private copy or saved
/// back as `changes` says (a disk made here saves in place), and the card's
/// ROM and slot. Nothing when there's no hard disk: no card is fitted.
fn hd_args(cfg: &Config) -> Result<Vec<String>, String> {
    let mut a: Vec<String> = Vec::new();
    for (id, d) in cfg.hard_disks.iter().enumerate() {
        let Some(d) = d else { continue };
        if !Path::new(d).exists() {
            return Err(format!("hard disk {id} not found: {d}"));
        }
        let (copy, save) = if cfg.hd_fresh[id] { (false, true) } else { disk_mode_for(cfg.changes) };
        let path = if copy { private_copy(cfg, d)? } else { PathBuf::from(d) };
        a.extend(["--hd-id".into(), id.to_string(), path.to_string_lossy().into_owned()]);
        if save { a.extend(["--writeback-hd-id".into(), id.to_string()]); }
    }
    if a.is_empty() { return Ok(a); }
    if let Some(r) = &cfg.scsi_rom { a.extend(["--scsi-rom".into(), r.clone()]); }
    if cfg.scsi_slot != default_scsi_slot() { a.extend(["--scsi-slot".into(), cfg.scsi_slot.to_string()]); }
    if cfg.drive_volume != default_drive_volume() { a.extend(["--drive-volume".into(), cfg.drive_volume.to_string()]); }
    if drive_place(cfg) != default_drive_place() { a.extend(["--drive-place".into(), drive_place(cfg)]); }
    Ok(a)
}

fn disk_mode_for(changes: Changes) -> (bool, bool) {
    match changes {
        Changes::Discard => (false, false),
        Changes::PrivateCopy => (true, true),
        Changes::Original => (false, true),
    }
}

/// How drive `i`'s disk launches: (from a private copy, saved back). A
/// disk made here saves in place; the others follow `changes`.
fn disk_mode(cfg: &Config, i: usize) -> (bool, bool) {
    if cfg.fresh[i] { return (false, true); }
    disk_mode_for(cfg.changes)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.into())
}

fn safe_dir_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// For a private-copy config, the copy of `original` to run with (made on
/// first use, then reused so the guest's saves persist).
fn private_copy(cfg: &Config, original: &str) -> Result<PathBuf, String> {
    let dir = support_dir().join("copies").join(safe_dir_name(&cfg.name));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dest = dir.join(file_name(original));
    if !dest.exists() {
        std::fs::copy(original, &dest).map_err(|e| format!("copy {original}: {e}"))?;
    }
    Ok(dest)
}

/// Where a machine's output (the agent's log among it) goes.
fn display_args(cfg: &Config) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    if cfg.crt != Monitor::Clean {
        a.extend(["--crt".into(), cfg.crt.name().into()]);
        if cfg.crt_age != Age::New { a.extend(["--crt-age".into(), cfg.crt_age.name().into()]); }
        let on: Vec<(Fault, f32)> = cfg.crt_fault_levels.iter().copied().filter(|&(_, l)| l > 0.0).collect();
        if !on.is_empty() {
            a.extend(["--crt-faults".into(), honeycrisp::crt::format_faults(&on)]);
        }
    }
    if cfg.fullscreen { a.push("--fullscreen".into()); }
    if cfg.self_test { a.push("--self-test".into()); }
    a
}

fn rom_args(cfg: &Config) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(rom) = &cfg.rom { a.extend(["--rom".to_string(), rom.clone()]); }
    if let Some(adb) = &cfg.adb_rom { a.extend(["--adb-rom".to_string(), adb.clone()]); }
    a
}

fn audio_args(cfg: &Config) -> Vec<String> {
    let on: Vec<(AudioFault, f32)> = cfg.audio_faults.iter().copied().filter(|&(_, l)| l > 0.0).collect();
    if on.is_empty() { vec![] } else { vec!["--audio-faults".into(), honeycrisp::amp::format_faults(&on)] }
}

/// Write a broken board's profile into `dir` and name it for the emulator.
fn board_args(cfg: &Config, dir: &Path) -> Result<Vec<String>, String> {
    let Some(p) = &cfg.board else { return Ok(vec![]) };
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.json", safe_dir_name(&cfg.name)));
    std::fs::write(&path, p.to_json()).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(vec!["--board".into(), path.display().to_string()])
}

fn new_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 % 1_000_000)
}

/// One editable fault: part, which line or pin, contact, strength. False = remove it.
fn fault_row(ui: &mut egui::Ui, i: usize, f: &mut BoardFault, changed: &mut bool) -> bool {
    let mut keep = true;
    ui.horizontal(|ui| {
        let kinds = [
            ("Slow RA", Site::SlowRa { line: 0 }),
            ("Slow data pin", Site::SlowData { bank: 0, bit: 0 }),
            ("Slow DRAM RAS/CAS", Site::SlowChip { bank: 0, nibble: 0 }),
            ("Fast RA", Site::FastRa { line: 0 }),
            ("Slot buffer bit", Site::SlotData { bit: 0 }),
            ("Mega II data bit", Site::Mega2Data { bit: 0 }),
            ("Fast data pin", Site::FastData { bank: 0, bit: 0 }),
            ("ROM address pin", Site::RomAddr { line: 0 }),
            ("ROM data pin", Site::RomData { bit: 0 }),
            ("VGC colour bit", Site::VgcRgb { channel: Channel::Red, bit: 0 }),
            ("Clock battery", Site::Battery),
        ];
        let same = |a: &Site, b: &Site| std::mem::discriminant(a) == std::mem::discriminant(b);
        let current = kinds.iter().find(|(_, k)| same(k, &f.site)).map_or("", |(n, _)| n);
        egui::ComboBox::from_id_salt(("part", i)).selected_text(current).show_ui(ui, |ui| {
            for (name, k) in kinds {
                if ui.selectable_label(same(&k, &f.site), name).clicked() && !same(&k, &f.site) {
                    f.site = k;
                    *changed = true;
                }
            }
        });
        let mut picked = false;
        let mut num = |ui: &mut egui::Ui, label: &str, v: &mut u8, max: u8| {
            ui.label(label);
            if ui.add(egui::DragValue::new(v).range(0..=max)).changed() { *changed = true; }
        };
        match &mut f.site {
            Site::SlowRa { line } | Site::FastRa { line } => num(ui, "RA", line, 7),
            Site::SlowData { bank, bit } => { num(ui, "bank $E", bank, 1); num(ui, "D", bit, 7); }
            Site::SlowChip { bank, nibble } => { num(ui, "bank $E", bank, 1); num(ui, "nibble", nibble, 1); }
            Site::SlotData { bit } | Site::Mega2Data { bit } | Site::RomData { bit } => num(ui, "D", bit, 7),
            Site::FastData { bank, bit } => { num(ui, "bank $0", bank, 1); num(ui, "D", bit, 7); }
            Site::RomAddr { line } => num(ui, "A", line, 16),
            Site::VgcRgb { channel, bit } => {
                egui::ComboBox::from_id_salt(("channel", i)).selected_text(format!("{channel:?}")).show_ui(ui, |ui| {
                    for c in [Channel::Red, Channel::Green, Channel::Blue] {
                        if ui.selectable_value(channel, c, format!("{c:?}")).changed() { picked = true; }
                    }
                });
                num(ui, "bit", bit, 3);
            }
            Site::Battery => { ui.label("dead"); }
        }
        if picked { *changed = true; }
        egui::ComboBox::from_id_salt(("contact", i)).selected_text(format!("{:?}", f.contact)).show_ui(ui, |ui| {
            for c in [Contact::Thermal, Contact::Flex, Contact::Open, Contact::Resistive] {
                if ui.selectable_value(&mut f.contact, c, format!("{c:?}")).changed() { *changed = true; }
            }
        });
        if ui.add(egui::Slider::new(&mut f.strength, 0.0..=2.0).max_decimals(2)).changed() { *changed = true; }
        if ui.button("✕").on_hover_text("Remove this fault").clicked() { keep = false; *changed = true; }
    });
    ui.label(egui::RichText::new(f.site.describe()).small().weak());
    keep
}

fn log_path(cfg: &Config) -> PathBuf {
    support_dir().join("logs").join(format!("{}.log", safe_dir_name(&cfg.name)))
}

/// The deck library's arguments: with cfg.deck, the app's deck disk
/// (honeycrisp::deck::image: 800K, volume DECK) written into `dir` and
/// put in drive 2, which an 800K image makes the 3.5" drive 2, where
/// Threadsnake's `import deck` looks ('/DECK' in sys.path). Refused when
/// drive 2 already holds a disk.
/// The modem: off unless switched on; a deny list rides along.
fn accel_args(cfg: &Config) -> Vec<String> {
    match cfg.accel {
        Some(ref z) => vec!["--accel".into(), z.spec()],
        None => Vec::new(),
    }
}

fn modem_args(cfg: &Config) -> Vec<String> {
    if !cfg.modem { return Vec::new(); }
    let deny = cfg.modem_deny.trim();
    if deny.is_empty() { vec!["--modem".into()] } else { vec!["--modem-deny".into(), deny.into()] }
}

fn deck_args(cfg: &Config, dir: &Path) -> Result<Vec<String>, String> {
    if !cfg.deck {
        return Ok(Vec::new());
    }
    if cfg.disks[1].is_some() {
        return Err("the deck library goes in drive 2, which holds a disk: eject it, or turn the deck library off".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join("deck.po");
    std::fs::write(&path, honeycrisp::deck::image()?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(vec!["--disk2".into(), path.to_string_lossy().into_owned()])
}

fn launch(cfg: &Config) -> Result<Child, String> {
    let mut cmd = Command::new(emulator_path());
    let log = log_path(cfg);
    if let Some(dir) = log.parent() { std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; }
    let out = std::fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    cmd.stdout(out).stderr(err);
    cmd.args(rom_args(cfg));
    for (i, d) in cfg.disks.iter().enumerate() {
        let Some(d) = d else { continue };
        if !Path::new(d).exists() {
            return Err(format!("drive {} image not found: {d}", i + 1));
        }
        let (copy, save) = disk_mode(cfg, i);
        let path = if copy { private_copy(cfg, d)? } else { PathBuf::from(d) };
        cmd.arg(if i == 0 { "--disk" } else { "--disk2" }).arg(path);
        if save { cmd.arg("--writeback-drive").arg((i + 1).to_string()); }
    }
    cmd.args(deck_args(cfg, &support_dir())?);
    cmd.args(hd_args(cfg)?);
    cmd.args(modem_args(cfg));
    cmd.args(accel_args(cfg));
    if cfg.joystick {
        cmd.arg("--joystick");
    }
    cmd.args(display_args(cfg));
    cmd.args(audio_args(cfg));
    cmd.args(board_args(cfg, &support_dir().join("boards"))?);
    if let Some(a) = &cfg.agent {
        let (args, env) = agent_launch(a, &tokens_file())?;
        cmd.args(args);
        cmd.envs(env);
    }
    cmd.arg("--ram").arg(cfg.ram_kb.to_string());
    cmd.spawn().map_err(|e| format!("could not start {}: {e}", emulator_path().display()))
}

/// The saved settings at `path`, and a one-line notice when there's
/// something to say. Missing: the defaults. Unreadable: the file is moved
/// to `launcher.json.bad-<stamp>` first, so the next save can't overwrite
/// the machines in it. The bool is whether saving may go ahead: false
/// when it couldn't be moved (the notice says so).
fn read_saved(path: &std::path::Path, stamp: u64) -> (Saved, Option<String>, bool) {
    let Ok(data) = std::fs::read(path) else { return (Saved::default(), None, true) };
    match serde_json::from_slice::<Saved>(&data) {
        Ok(s) => (s, None, true),
        Err(e) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let bad = path.with_file_name(format!("{name}.bad-{stamp}"));
            let (note, may_save) = match std::fs::rename(path, &bad) {
                Ok(()) => (format!("{name} couldn't be read ({e}); kept as {}, starting from the defaults",
                    bad.file_name().unwrap().to_string_lossy()), true),
                Err(re) => (format!("{name} couldn't be read ({e}) or set aside ({re}); not saving over it"), false),
            };
            (Saved::default(), Some(note.replace('\n', " ")), may_save)
        }
    }
}

struct Running {
    name: String,
    child: Child,
}

struct App {
    saved: Saved,
    running: Vec<Running>,
    /// The web relay, when started here.
    relay: Option<Child>,
    status: String,
    renaming: Option<String>,
    /// An unreadable launcher.json that couldn't be set aside: never
    /// overwritten.
    save_off: bool,
}

impl App {
    fn load() -> Self {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (mut saved, note, may_save) = read_saved(&settings_path(), stamp);
        let save_off = !may_save;
        migrate(&mut saved);
        let mut app = App { saved, running: vec![], relay: None, status: note.unwrap_or_default(), renaming: None, save_off };
        if app.saved.configs.is_empty() {
            app.saved.configs.push(Config::new("Palimpsest (built-in ROM)"));
        }
        app.saved.selected = app.saved.selected.min(app.saved.configs.len() - 1);
        app
    }

    fn save(&mut self) {
        if self.save_off { return; }
        let res = std::fs::create_dir_all(support_dir())
            .and_then(|_| std::fs::write(settings_path(), serde_json::to_vec_pretty(&self.saved).unwrap()));
        if let Err(e) = res {
            self.status = format!("couldn't save settings: {e}");
        }
    }

    fn reap(&mut self) {
        let mut finished = vec![];
        self.running.retain_mut(|r| match r.child.try_wait() {
            Ok(Some(s)) => {
                finished.push(format!("{} exited ({s})", r.name));
                false
            }
            _ => true,
        });
        if let Some(f) = finished.pop() {
            self.status = f;
        }
    }

    /// The web relay: start and stop it, and show the token the web page's
    /// settings need. Only on localhost; it carries the web modem's calls.
    fn relay_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Web relay");
        if let Some(c) = self.relay.as_mut() {
            if let Ok(Some(st)) = c.try_wait() {
                self.status = format!("relay stopped ({st}); see logs/relay.log");
                self.relay = None;
            }
        }
        match self.relay.is_some() {
            false => {
                if ui.button("Start relay").on_hover_text("Lets Honeycrisp on the web dial out through this Mac (ws://127.0.0.1:6502). Only pages with the token can use it.").clicked() {
                    match start_relay() {
                        Ok(c) => { self.relay = Some(c); self.status = "relay on ws://127.0.0.1:6502".into(); }
                        Err(e) => self.status = e,
                    }
                }
            }
            true => {
                ui.label("ws://127.0.0.1:6502");
                ui.horizontal(|ui| {
                    if ui.button("Copy token").on_hover_text("Paste it into the web page's modem settings.").clicked() {
                        match honeycrisp::relay::load_or_create_token(&honeycrisp::relay::token_path()) {
                            Ok(t) => { ui.ctx().copy_text(t); self.status = "relay token copied".into(); }
                            Err(e) => self.status = e,
                        }
                    }
                    if ui.button("Stop").clicked() {
                        if let Some(mut c) = self.relay.take() { let _ = c.kill(); let _ = c.wait(); }
                        self.status = "relay stopped".into();
                    }
                });
            }
        }
    }

    fn config_list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Machines");
        ui.add_space(4.0);
        let mut changed = false;
        for i in 0..self.saved.configs.len() {
            let sel = i == self.saved.selected;
            if ui.selectable_label(sel, &self.saved.configs[i].name).clicked() && !sel {
                self.saved.selected = i;
                self.renaming = None;
                changed = true;
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("New").clicked() {
                self.saved.configs.push(Config::new("New machine"));
                self.saved.selected = self.saved.configs.len() - 1;
                self.renaming = Some("New machine".into());
                changed = true;
            }
            if ui.button("Duplicate").clicked() {
                let mut c = self.saved.configs[self.saved.selected].clone();
                c.name = format!("{} copy", c.name);
                self.saved.configs.push(c);
                self.saved.selected = self.saved.configs.len() - 1;
                changed = true;
            }
            let can_delete = self.saved.configs.len() > 1;
            if ui.add_enabled(can_delete, egui::Button::new("Delete")).clicked() {
                self.saved.configs.remove(self.saved.selected);
                self.saved.selected = self.saved.selected.saturating_sub(1);
                changed = true;
            }
        });
        if changed {
            self.save();
        }
    }

    /// Launch and its companions: in a bar that stays put while the editor scrolls.
    fn launch_bar(&mut self, ui: &mut egui::Ui) {
        let idx = self.saved.selected;
        if idx >= self.saved.configs.len() { return; }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let launch_btn = egui::Button::new(egui::RichText::new("  Launch  ").size(18.0));
            if ui.add(launch_btn).clicked() {
                let cfg = self.saved.configs[idx].clone();
                match launch(&cfg) {
                    Ok(child) => {
                        self.status = format!("started {}  (log: {})", cfg.name, log_path(&cfg).display());
                        self.running.push(Running { name: cfg.name, child });
                    }
                    Err(e) => self.status = e,
                }
            }
            if self.saved.configs[idx].changes == Changes::PrivateCopy {
                let dir = support_dir().join("copies").join(safe_dir_name(&self.saved.configs[idx].name));
                if dir.exists() && ui.button("Reset private copies").on_hover_text(
                    "Delete this machine's private disk copies; the next launch starts from the originals again.",
                ).clicked() {
                    self.status = match std::fs::remove_dir_all(&dir) {
                        Ok(_) => "private copies reset".into(),
                        Err(e) => format!("couldn't reset: {e}"),
                    };
                }
            }
        });
        ui.add_space(6.0);
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let idx = self.saved.selected;

        // Name (click Rename to edit).
        ui.horizontal(|ui| {
            match &mut self.renaming {
                Some(buf) => {
                    let r = ui.text_edit_singleline(buf);
                    if ui.button("OK").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        let name = buf.trim().to_string();
                        if !name.is_empty() {
                            self.saved.configs[idx].name = name;
                            changed = true;
                        }
                        self.renaming = None;
                    }
                }
                None => {
                    ui.heading(&self.saved.configs[idx].name);
                    if ui.small_button("Rename").clicked() {
                        self.renaming = Some(self.saved.configs[idx].name.clone());
                    }
                }
            }
        });
        ui.separator();

        let mut status = None;
        let cfg = &mut self.saved.configs[idx];
        egui::Grid::new("cfg").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
            ui.label("ROM");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.radio(cfg.rom.is_none(), "Built-in Palimpsest").clicked() && cfg.rom.is_some() {
                        cfg.rom = None;
                        changed = true;
                    }
                    if ui.button("Choose ROM file...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_title("Choose an Apple IIgs ROM image")
                            .add_filter("ROM images", &["bin", "rom", "ROM"])
                            .add_filter("All files", &["*"])
                            .pick_file()
                        {
                            cfg.rom = Some(p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                });
                if let Some(r) = &cfg.rom {
                    ui.label(format!("{}  ({})", file_name(r), describe_image(r))).on_hover_text(r);
                }
            });
            ui.end_row();

            ui.label("ADB micro ROM");
            ui.horizontal(|ui| {
                match &cfg.adb_rom {
                    Some(r) => { ui.label(file_name(r)).on_hover_text(r); }
                    None => { ui.label("none"); }
                }
                if ui.button("Choose…").on_hover_text("A 3K or 4K dump of the M50740 ADB microcontroller's ROM. The ROM's self-test checksums it (test 09).").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_title("Choose the ADB microcontroller ROM").pick_file() {
                        cfg.adb_rom = Some(p.to_string_lossy().into_owned());
                        changed = true;
                    }
                }
                if cfg.adb_rom.is_some() && ui.button("Clear").clicked() {
                    cfg.adb_rom = None;
                    changed = true;
                }
            });
            ui.end_row();

            for d in 0..2 {
                ui.label(format!("Drive {}", d + 1));
                ui.horizontal(|ui| {
                    if ui.button("Choose...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_title(format!("Disk image for drive {}", d + 1))
                            .add_filter("Disk images", &["po", "2mg", "2MG", "PO", "dsk", "do", "DSK"])
                            .add_filter("All files", &["*"])
                            .pick_file()
                        {
                            cfg.disks[d] = Some(p.to_string_lossy().into_owned());
                            cfg.fresh[d] = false;
                            changed = true;
                        }
                    }
                    ui.menu_button("New", |ui| {
                        for (kb, label) in [(140, "5.25\" disk (140K)..."), (800, "3.5\" disk (800K)...")] {
                            if ui.button(label).clicked() {
                                ui.close();
                                if let Some(p) = rfd::FileDialog::new()
                                    .set_title(format!("New blank disk for drive {}", d + 1))
                                    .add_filter("ProDOS disk", &["po"])
                                    .set_file_name("UNTITLED.po")
                                    .save_file()
                                {
                                    let p = if p.extension().is_none() { p.with_extension("po") } else { p };
                                    match make_blank(&p, kb) {
                                        Ok(()) => {
                                            status = Some(format!("made {} ({kb}K, volume /{}) in drive {}", p.display(), volume_for(&p), d + 1));
                                            cfg.disks[d] = Some(p.to_string_lossy().into_owned());
                                            cfg.fresh[d] = true;
                                            changed = true;
                                        }
                                        Err(e) => status = Some(e),
                                    }
                                }
                            }
                        }
                    }).response.on_hover_text("A freshly formatted ProDOS disk, saved where you choose and put in this drive");
                    match cfg.disks[d].clone() {
                        Some(p) => {
                            if ui.button("Eject").clicked() {
                                cfg.disks[d] = None;
                                cfg.fresh[d] = false;
                                changed = true;
                            }
                            let made = if cfg.fresh[d] { ", made here: saves in place" } else { "" };
                            ui.label(format!("{}  ({}{made})", file_name(&p), describe_image(&p))).on_hover_text(&p);
                        }
                        None => {
                            ui.weak("empty");
                        }
                    }
                });
                ui.end_row();
            }

            ui.label("Hard disks");
            ui.vertical(|ui| {
                for id in 0..7 {
                    let Some(p) = cfg.hard_disks[id].clone() else { continue };
                    ui.horizontal(|ui| {
                        ui.label(format!("ID {id}"));
                        if ui.button("Remove").on_hover_text("Off the card. The others keep their IDs.").clicked() {
                            cfg.hard_disks[id] = None;
                            cfg.hd_fresh[id] = false;
                            changed = true;
                        }
                        let made = if cfg.hd_fresh[id] { ", made here: saves in place" } else { "" };
                        ui.label(format!("{}  ({}{made})", file_name(&p), describe_hd(&p))).on_hover_text(&p);
                    });
                }
                let free = (0..7).find(|&i| cfg.hard_disks[i].is_none());
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(free.is_some(), |ui| {
                        if ui.button("Add…").on_hover_text("A hard disk image: a partitioned disk (.hda, .img), a ProDOS volume (.hdv, .po, .2mg) or a blank one. It takes the lowest free SCSI ID; ID 6 boots first.").clicked() {
                            if let (Some(id), Some(p)) = (free, rfd::FileDialog::new()
                                .set_title("Hard disk image")
                                .add_filter("Hard disk images", &["hda", "hdv", "po", "2mg", "img", "HDA", "HDV", "PO", "2MG", "IMG"])
                                .add_filter("All files", &["*"])
                                .pick_file())
                            {
                                cfg.hard_disks[id] = Some(p.to_string_lossy().into_owned());
                                cfg.hd_fresh[id] = false;
                                changed = true;
                            }
                        }
                        ui.menu_button("New Blank…", |ui| {
                            for (i, (label, blocks)) in honeycrisp::scsi::apm::PRESETS.iter().enumerate() {
                                let text = if i == honeycrisp::scsi::apm::DEFAULT_PRESET { format!("{label} (default)") } else { label.to_string() };
                                if ui.button(text).clicked() {
                                    ui.close();
                                    if let (Some(id), Some(p)) = (free, rfd::FileDialog::new()
                                        .set_title("New blank hard disk")
                                        .add_filter("Hard disk", &["hda"])
                                        .set_file_name("HD.hda")
                                        .save_file())
                                    {
                                        let p = if p.extension().is_none() { p.with_extension("hda") } else { p };
                                        match make_blank_hd(&p, *blocks) {
                                            Ok(names) => {
                                                status = Some(format!("made {} ({label}: /{}) at SCSI ID {id}", p.display(), names.join(", /")));
                                                cfg.hard_disks[id] = Some(p.to_string_lossy().into_owned());
                                                cfg.hd_fresh[id] = true;
                                                changed = true;
                                            }
                                            Err(e) => status = Some(e),
                                        }
                                    }
                                }
                            }
                        }).response.on_hover_text("A new hard disk: ProDOS partitions of up to 32 MB, named for its file, saved where you choose");
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Card ROM");
                    match &cfg.scsi_rom {
                        Some(r) => { ui.label(file_name(r)).on_hover_text(r); }
                        None => { ui.weak("roms/341-0437-A.bin"); }
                    }
                    if ui.button("Choose…").on_hover_text("The Apple II SCSI Card's ROM, 341-0437-A (16K), which Honeycrisp doesn't include. The card is fitted only when there's a hard disk.").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("Choose the SCSI card ROM (341-0437-A)").pick_file() {
                            cfg.scsi_rom = Some(p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                    ui.label("Slot");
                    egui::ComboBox::from_id_salt("scsi_slot").selected_text(cfg.scsi_slot.to_string()).show_ui(ui, |ui| {
                        for n in 1..=7usize {
                            if ui.selectable_value(&mut cfg.scsi_slot, n, n.to_string()).changed() { changed = true; }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Drive sound");
                    let r = ui.add(egui::Slider::new(&mut cfg.drive_volume, 0..=100).suffix("%"))
                        .on_hover_text("The hard disks' seeks and spindle, mixed beside the IIgs's own audio. 50% is as tuned; 0 is silent.");
                    if r.changed() { changed = true; }
                    use honeycrisp::scsi::room::Place;
                    let now = drive_place(cfg);
                    let shown = now.parse::<Place>().map_or(now.clone(), |p| p.label().into());
                    egui::ComboBox::from_id_salt("drive_place").selected_text(shown).show_ui(ui, |ui| {
                        for p in Place::ALL {
                            if ui.selectable_label(now == p.name(), p.label()).clicked() && now != p.name() {
                                cfg.drive_place = Some(p.name().into());
                                changed = true;
                            }
                        }
                    }).response.on_hover_text("Where the drive is heard from: alone and dry, or in the 40SC's case on the desk, in a small room, or under the desk.");
                });
            });
            ui.end_row();

            ui.label("Memory");
            egui::ComboBox::from_id_salt("ram")
                .selected_text(match cfg.ram_kb {
                    128 => "128K (no card)".to_string(),
                    k if k >= 1024 => format!("{:.2} MB", k as f32 / 1024.0),
                    k => format!("{k}K"),
                })
                .show_ui(ui, |ui| {
                    for (kb, label) in [
                        (128, "128K (no card)"),
                        (1152, "1.125 MB (1 MB card)"),
                        (4224, "4.125 MB (4 MB card)"),
                        (8320, "8.125 MB (8 MB card)"),
                    ] {
                        if ui.selectable_value(&mut cfg.ram_kb, kb, label).changed() {
                            changed = true;
                        }
                    }
                });
            ui.end_row();

            ui.label("Accelerator");
            ui.horizontal(|ui| {
                let current = cfg.accel.as_ref().map(|z| z.catalog().name);
                egui::ComboBox::from_id_salt("accel")
                    .selected_text(cfg.accel.as_ref().map_or("None", |z| z.catalog().label))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(current.is_none(), "None").clicked() && current.is_some() { cfg.accel = None; changed = true; }
                        for m in catalog::MODELS {
                            let here = current == Some(m.name);
                            if ui.selectable_label(here, m.label).on_hover_text(m.about).clicked() && !here {
                                match &mut cfg.accel {
                                    Some(z) => z.set_model(m.name),
                                    None => cfg.accel = Some(ZipSettings::of(m.name, m.default_mhz, m.default_kb, Vec::new())),
                                }
                                changed = true;
                            }
                        }
                    });
                if let Some(z) = &mut cfg.accel {
                    let m = z.catalog();
                    egui::ComboBox::from_id_salt("accel-mhz").selected_text(format!("{} MHz", z.mhz)).show_ui(ui, |ui| {
                        for &mhz in m.mhz {
                            if ui.selectable_value(&mut z.mhz, mhz, format!("{mhz} MHz")).changed() { changed = true; }
                        }
                    });
                    egui::ComboBox::from_id_salt("accel-cache").selected_text(format!("{}K cache", z.cache_kb)).show_ui(ui, |ui| {
                        for &kb in m.cache_kb {
                            if ui.selectable_value(&mut z.cache_kb, kb, format!("{kb}K cache")).changed() { changed = true; }
                        }
                    });
                    if let Some(kit) = m.dma_kit {
                        if ui.checkbox(&mut z.dma_kit, kit).on_hover_text("A slot card that gives the ZipChip GS DMA ($C059 bit 1)").changed() { changed = true; }
                    }
                    let n = z.switches.len();
                    ui.menu_button(if n == 0 { "Switches: as shipped".to_string() } else { format!("Switches: {n} changed") }, |ui| {
                        for s in catalog::SWITCHES {
                            if s.name == "slot1" { ui.separator(); }
                            let mut on = z.switch(s.name);
                            if ui.checkbox(&mut on, s.label).on_hover_text(s.about).changed() {
                                z.set_switch(s.name, on);
                                changed = true;
                            }
                        }
                    });
                }
            });
            ui.end_row();

            ui.label("Monitor");
            egui::ComboBox::from_id_salt("crt")
                .selected_text(cfg.crt.label())
                .show_ui(ui, |ui| {
                    for m in Monitor::ALL {
                        if ui.selectable_value(&mut cfg.crt, m, m.label()).changed() {
                            changed = true;
                        }
                    }
                })
                .response
                .on_hover_text("The look of the screen. Display only: the agent always sees clean pixels. F10 cycles while running.");
            ui.end_row();

            if cfg.crt != Monitor::Clean {
                ui.label("Condition");
                egui::ComboBox::from_id_salt("crt_age")
                    .selected_text(cfg.crt_age.label())
                    .show_ui(ui, |ui| {
                        for a in Age::ALL {
                            if ui.selectable_value(&mut cfg.crt_age, a, a.label()).changed() {
                                changed = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text("How far gone the tube is: color fringing, line wobble, a rolling hum bar, all drifting. F9 cycles while running.");
                ui.end_row();

                ui.label("Faults");
                ui.vertical(|ui| {
                    for f in Fault::ALL {
                        let mut l = cfg.crt_fault_levels.iter().find(|&&(g, _)| g == f).map_or(0.0, |&(_, l)| l);
                        let slider = egui::Slider::new(&mut l, 0.0..=2.0).logarithmic(true).smallest_positive(0.02).max_decimals(2).text(f.label());
                        if ui.add(slider).on_hover_text("0 = off, 1 = typical, 2 = twice as bad").changed() {
                            cfg.crt_fault_levels.retain(|&(g, _)| g != f);
                            if l > 0.0 { cfg.crt_fault_levels.push((f, l)); }
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            }

            ui.label("Sound");
            ui.vertical(|ui| {
                for f in AudioFault::ALL {
                    let mut l = cfg.audio_faults.iter().find(|&&(g, _)| g == f).map_or(0.0, |&(_, l)| l);
                    let slider = egui::Slider::new(&mut l, 0.0..=2.0).logarithmic(true).smallest_positive(0.02).max_decimals(2).text(f.label());
                    if ui.add(slider).on_hover_text("0 = off, 1 = typical, 2 = twice as bad").changed() {
                        cfg.audio_faults.retain(|&(g, _)| g != f);
                        if l > 0.0 { cfg.audio_faults.push((f, l)); }
                        changed = true;
                    }
                }
            });
            ui.end_row();

            ui.label("Board");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let mut broken = cfg.board.is_some();
                    if ui.radio_value(&mut broken, false, "Healthy").changed()
                        | ui.radio_value(&mut broken, true, "Broken").on_hover_text("Cracked joints and failing parts on the schematic's own nets.").changed() {
                        cfg.board = broken.then(|| Profile::random(new_seed()));
                        changed = true;
                    }
                });
                if cfg.board.is_none() { return; }
                ui.horizontal(|ui| {
                    if ui.button("Roll a random board").clicked() {
                        cfg.board = Some(Profile::random(new_seed()));
                        changed = true;
                    }
                    if ui.button("Import twin…").on_hover_text("A board profile (JSON) describing a real machine's faults.").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("Board profile", &["json"]).pick_file() {
                            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Profile::from_json(&t)) {
                                Ok(p) => { cfg.board = Some(p); cfg.board_shown = true; changed = true; }
                                Err(e) => { rfd::MessageDialog::new().set_title("Not a board profile").set_description(format!("{}: {e}", path.display())).show(); }
                            }
                        }
                    }
                    if ui.button("Export twin…").clicked() {
                        if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.json", safe_dir_name(&cfg.name))).save_file() {
                            if let Some(p) = &cfg.board { let _ = std::fs::write(path, p.to_json()); }
                        }
                    }
                    if ui.checkbox(&mut cfg.board_shown, "Show the faults").on_hover_text("Off: diagnose it yourself. The emulator's log names them at startup.").changed() { changed = true; }
                });
                let Some(p) = &mut cfg.board else { return };
                if let Some(name) = &p.name { ui.strong(name); }
                if !cfg.board_shown {
                    let seed = p.seed.map_or(String::new(), |s| format!(", rolled from seed {s}"));
                    ui.label(format!("{} fault(s) hidden{seed}", p.faults.len()));
                    return;
                }
                let (mut i, mut edited) = (0, false);
                p.faults.retain_mut(|f| { i += 1; fault_row(ui, i, f, &mut edited) });
                // Edited, it is no longer the board that seed rolls.
                if edited { p.seed = None; changed = true; }
                if ui.button("Add a fault").clicked() {
                    p.faults.push(BoardFault { site: Site::SlowRa { line: 0 }, strength: 1.0, contact: Contact::Thermal });
                    p.seed = None;
                    changed = true;
                }
            });
            ui.end_row();

            ui.label("Window");
            ui.vertical(|ui| {
                if ui.checkbox(&mut cfg.fullscreen, "Start full screen (F8 toggles)").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut cfg.self_test, "Run the ROM self-test at launch (F7 any time)")
                    .on_hover_text("Control-Command-Option-Reset, which can't be typed here: Control-Command is the mouse-capture chord.").changed() {
                    changed = true;
                }
            });
            ui.end_row();

            ui.label("Disk changes");
            ui.vertical(|ui| {
                for (v, label, tip) in [
                    (Changes::PrivateCopy, "Keep in a private copy",
                     "The first launch copies each image into the launcher's folder; saves go there and persist. Your original files are never touched."),
                    (Changes::Discard, "Discard (read-only)", "Everything the IIgs writes is thrown away when you quit."),
                    (Changes::Original, "Write to the original files", "Saves go straight into the image files you chose."),
                ] {
                    if ui.radio_value(&mut cfg.changes, v, label).on_hover_text(tip).changed() {
                        changed = true;
                    }
                }
            });
            ui.end_row();

            ui.label("Libraries");
            if ui.checkbox(&mut cfg.deck, "Library disk in drive 2 (import deck; import socket, ssl)")
                .on_hover_text("Puts the library disk (3.5\", volume DECK) in drive 2 for Threadsnake programs: deck, the UI library (windows, buttons, menus), and socket and ssl, for the modem. Their cards: /DECK/deck/CARD.txt, /DECK/socket/CARD.txt")
                .changed() {
                changed = true;
            }
            ui.end_row();

            ui.label("Network");
            ui.vertical(|ui| {
                if ui.checkbox(&mut cfg.modem, "Modem on the modem port (dial-out: ATDT host:port)")
                    .on_hover_text("A Hayes modem on SCC channel A. While it's on, programs on this machine, an agent's included, can reach this computer, your LAN and your tailnet, as well as the internet. Every call is logged, with the address it reached.")
                    .changed() {
                    changed = true;
                }
                if cfg.modem {
                    ui.horizontal(|ui| {
                        ui.label("Refuse:");
                        if ui.text_edit_singleline(&mut cfg.modem_deny)
                            .on_hover_text("Addresses the modem must never dial, comma-separated ip[/prefix][:port] (e.g. 100.64.0.0/10 for the tailnet; this computer takes both 127.0.0.1 and ::1, since localhost may be either). Empty: anything reachable.")
                            .changed() {
                            changed = true;
                        }
                    });
                }
            });
            ui.end_row();

            ui.label("Input");
            if ui.checkbox(&mut cfg.joystick, "Start in joystick mode (arrows = stick)").changed() {
                changed = true;
            }
            ui.end_row();

            ui.label("Agent");
            ui.vertical(|ui| {
                let mut on = cfg.agent.is_some();
                if ui.checkbox(&mut on, "Pythia agent").on_hover_text("An AI card in slot 4 operates this machine toward a goal.").changed() {
                    cfg.agent = on.then(|| cfg.agent.take().unwrap_or_else(|| AgentSettings::new(String::new())));
                    changed = true;
                }
                let Some(a) = &mut cfg.agent else { return };
                ui.horizontal(|ui| {
                    ui.label("Your name");
                    if ui.add(egui::TextEdit::singleline(&mut a.user_name).desired_width(160.0))
                        .on_hover_text("What the agent's history calls you when you type into a session or take over.").changed() { changed = true; }
                });
                ui.horizontal(|ui| {
                    let mut log = a.log_dir.is_some();
                    if ui.checkbox(&mut log, "Log runs for training").on_hover_text(
                        "Each run as one JSONL file: every model call as chat messages, ready to fine-tune on, with the frames it was shown beside it. Never the API key.").changed() {
                        a.log_dir = log.then(|| a.log_dir.take().unwrap_or_else(|| DEFAULT_LOG_DIR.into()));
                        changed = true;
                    }
                    if let Some(d) = &mut a.log_dir {
                        if ui.add(egui::TextEdit::singleline(d).desired_width(240.0)).changed() { changed = true; }
                    }
                });
                ui.label("Goal");
                if ui.add(egui::TextEdit::multiline(&mut a.goal).desired_rows(3).desired_width(420.0)).changed() { changed = true; }
                ui.horizontal(|ui| {
                    ui.label("Types into");
                    if ui.radio_value(&mut a.input, AgentInput::Applesoft, "Applesoft (ROM 01)")
                        .on_hover_text("Boots ROM 01 to Applesoft; the agent sees the BASIC program and run state.").changed() { changed = true; }
                    if ui.radio_value(&mut a.input, AgentInput::Keyboard, "Keyboard (any program)")
                        .on_hover_text("Boots as configured; the agent types on the real keyboard, so it can answer any prompt.").changed() { changed = true; }
                    if ui.radio_value(&mut a.input, AgentInput::Palimpsest, "Threadsnake on Palimpsest (full control)")
                        .on_hover_text("The built-in ROM's Python: the agent runs code directly, with no per-action check. KILL (F5 or the panel's button) and the audit log stay.").changed() { changed = true; }
                });
                if a.input == AgentInput::Applesoft && cfg.rom.is_none() {
                    ui.colored_label(egui::Color32::from_rgb(220, 120, 60), "Applesoft needs a ROM 01 file chosen above.");
                }
                if a.input == AgentInput::Palimpsest && cfg.rom.is_some() {
                    ui.colored_label(egui::Color32::from_rgb(220, 120, 60), "Palimpsest runs on the built-in ROM: clear the ROM above.");
                }
                if a.input == AgentInput::Palimpsest && ui.checkbox(&mut a.debug, "Debugger: an error a program doesn't catch pauses")
                    .on_hover_text("The paused program keeps every frame. F6 brings in Pythia to look at it; Ctrl-C lets it go. No model call until F6. With no goal, no session starts.").changed() { changed = true; }
                if ui.checkbox(&mut a.dma, "DMA: may read and write memory (never $C000-$CFFF)").changed() { changed = true; }
                if ui.checkbox(&mut a.revise, "May revise its own goal (yours stays in view)")
                    .on_hover_text("The agent can restate the goal: sharper, or a nearer target. Done still answers to your goal.").changed() { changed = true; }
                ui.horizontal(|ui| {
                    ui.label("Notes");
                    if ui.button("Choose...").on_hover_text("Knowledge for the program being operated (see notes/ in the repo).").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("Notes for the agent").add_filter("Text", &["txt", "md"]).pick_file() {
                            a.notes = Some(p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                    match a.notes.clone() {
                        Some(n) => {
                            ui.label(file_name(&n)).on_hover_text(&n);
                            if ui.small_button("Clear").clicked() { a.notes = None; changed = true; }
                        }
                        None => { ui.weak("none"); }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Model server");
                    for (label, (url, model, key)) in [("LM Studio (local)", LMSTUDIO), ("OpenRouter", OPENROUTER)] {
                        if ui.small_button(label).clicked() {
                            a.endpoint = url.into(); a.model = model.into(); a.key_var = key.into();
                            changed = true;
                        }
                    }
                });
                egui::Grid::new("agent").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Endpoint");
                    if ui.add(egui::TextEdit::singleline(&mut a.endpoint).desired_width(300.0)).changed() { changed = true; }
                    ui.end_row();
                    ui.label("Model");
                    if ui.add(egui::TextEdit::singleline(&mut a.model).desired_width(300.0)).changed() { changed = true; }
                    ui.end_row();
                    ui.label("API key");
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut a.key_var).desired_width(160.0).hint_text("none"))
                            .on_hover_text("The NAME of a variable in ~/.tokens; the key itself is read at launch and never saved here.").changed() { changed = true; }
                        if !a.key_var.is_empty() {
                            if token_from(&tokens_file(), &a.key_var).is_some() { ui.weak("found in ~/.tokens"); }
                            else { ui.colored_label(egui::Color32::from_rgb(220, 120, 60), "not in ~/.tokens"); }
                        }
                    });
                    ui.end_row();
                    ui.label("Reasoning");
                    egui::ComboBox::from_id_salt("reasoning")
                        .selected_text(if a.reasoning.is_empty() { "model default" } else { a.reasoning.as_str() })
                        .show_ui(ui, |ui| {
                            for (v, l) in [("", "model default"), ("low", "low"), ("medium", "medium"), ("high", "high")] {
                                if ui.selectable_label(a.reasoning == v, l).clicked() { a.reasoning = v.into(); changed = true; }
                            }
                        });
                    ui.end_row();
                    // Each parameter: off is the provider's default, and isn't sent.
                    ui.label("Max tokens / step");
                    if optional(ui, &mut a.max_tokens, 4000, |ui, v| ui.add(egui::DragValue::new(v).range(1..=128000).speed(500))) { changed = true; }
                    ui.end_row();
                    ui.label("Temperature");
                    if optional(ui, &mut a.temperature, 0.7, |ui, v| ui.add(egui::DragValue::new(v).range(0.0..=2.0).speed(0.05).max_decimals(2))) { changed = true; }
                    ui.end_row();
                    ui.label("Top P");
                    if optional(ui, &mut a.top_p, 0.9, |ui, v| ui.add(egui::DragValue::new(v).range(0.0..=1.0).speed(0.01).max_decimals(2))) { changed = true; }
                    ui.end_row();
                    ui.label("Seed");
                    if optional(ui, &mut a.seed, 0, |ui, v| ui.add(egui::DragValue::new(v).range(0..=honeycrisp::slot::pythia::wire::MAX_SEED))) { changed = true; }
                    ui.end_row();
                    ui.label("Step limit");
                    if ui.add(egui::DragValue::new(&mut a.steps).range(1..=5000).speed(10)).changed() { changed = true; }
                    ui.end_row();
                    ui.label("Context size (tokens)").on_hover_text("What the agent sees each turn: the model's window less Max tokens");
                    if ui.add(egui::DragValue::new(&mut a.context_tokens).range(8_000..=1_000_000).speed(1000)).changed() { changed = true; }
                    ui.end_row();
                });
            });
            ui.end_row();
        });

        ui.add_space(10.0);
        ui.collapsing("Keys inside the emulator", |ui| {
            ui.label("F12: Reset    F11: joystick mode on/off    F10: monitor look    F9: tube condition    F8: full screen    F7: ROM self-test    F6: type into a running session (with none: Pythia to a pause, or a follow-up)    F5: KILL    F4: take over from the agent / resume it");
            ui.label("Control+Command: capture / release the mouse");
            ui.label("Command = Open-Apple, Option = Option (joystick buttons 0 / 1)");
        });

        if let Some(s) = status {
            self.status = s;
        }
        if changed {
            self.save();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.reap();
        egui::Panel::left("machines").resizable(true).default_size(220.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("machines").auto_shrink([false, false]).show(ui, |ui| {
                self.config_list(ui);
                ui.add_space(16.0);
                self.relay_panel(ui);
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.running.is_empty() {
                        let names: Vec<&str> = self.running.iter().map(|r| r.name.as_str()).collect();
                        ui.label(format!("running: {}", names.join(", ")));
                    }
                });
            });
        });
        egui::Panel::bottom("launch").show(ui, |ui| self.launch_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("editor").auto_shrink([false, false]).show(ui, |ui| self.editor(ui));
        });
        // Keep polling running children so the status updates when they exit.
        if !self.running.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

impl Drop for App {
    /// The relay started here stops with the launcher.
    fn drop(&mut self) {
        if let Some(mut c) = self.relay.take() { let _ = c.kill(); let _ = c.wait(); }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 720.0]).with_title("Honeycrisp"),
        ..Default::default()
    };
    eframe::run_native("Honeycrisp", options, Box::new(|_cc| Ok(Box::new(App::load()))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifier #18 via the lead: a launcher.json that doesn't parse was
    /// replaced by the defaults at the next save, losing every machine.
    /// It's kept beside it as launcher.json.bad-<stamp>, and said.
    #[test]
    fn an_unreadable_launcher_json_is_kept_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("hc-launcher-json-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("launcher.json");

        let (saved, note, ok) = read_saved(&path, 7);
        assert!(saved.configs.is_empty() && note.is_none() && ok, "missing: the defaults, quietly");

        std::fs::write(&path, b"{\"configs\": [{\"name\": \"Mine\"").unwrap();
        let (saved, note, ok) = read_saved(&path, 1234);
        assert!(saved.configs.is_empty() && ok, "the defaults; saving may go ahead (the old file is safe)");
        let note = note.expect("a notice");
        assert!(note.contains("launcher.json.bad-1234") && !note.contains('\n'), "{note}");
        assert!(!path.exists(), "moved aside, so a save can't overwrite it");
        assert_eq!(std::fs::read(dir.join("launcher.json.bad-1234")).unwrap(), b"{\"configs\": [{\"name\": \"Mine\"");

        std::fs::write(&path, serde_json::to_vec(&Saved::default()).unwrap()).unwrap();
        let (_, note, _) = read_saved(&path, 99);
        assert!(note.is_none(), "a good file: no notice");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_roundtrips_through_json() {
        let mut c = Config::new("GS/OS");
        c.rom = Some("/x/rom01.bin".into());
        c.disks[1] = Some("/x/b.po".into());
        c.changes = Changes::Original;
        let s = Saved { configs: vec![c], selected: 0 };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.configs[0].disks[1].as_deref(), Some("/x/b.po"));
        assert_eq!(back.configs[0].changes, Changes::Original);
    }

    #[test]
    fn an_accelerator_is_off_by_default_and_passes_its_spec() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let saved: Saved = serde_json::from_str(old).unwrap();
        let c = &saved.configs[0];
        assert!(c.accel.is_none() && accel_args(c).is_empty(), "old settings: no card");
        assert!(accel_args(&Config::new("x")).is_empty(), "new machines: no card");
        let zip = Config { accel: Some(ZipSettings::of("zipgsx", 16, 64, Vec::new())), ..c.clone() };
        assert_eq!(accel_args(&zip), ["--accel", "zipgsx:16:64"]);
        // U8: the switches that differ from the manual's, by name.
        let off = Config { accel: Some(ZipSettings::of("zipgsx", 16, 64, vec!["nocounter".into(), "nocps".into()])), ..c.clone() };
        assert_eq!(accel_args(&off), ["--accel", "zipgsx:16:64:nocounter,nocps"]);
        assert!(honeycrisp::accel::from_spec(&accel_args(&off)[1]).unwrap().is_some());
        // Saved before U8: no switches field.
        let older: ZipSettings = serde_json::from_str(r#"{"mhz":8,"cache_kb":8}"#).unwrap();
        assert!(older.switches.is_empty());
        assert_eq!((older.model.as_str(), older.dma_kit), ("zipgsx", false), "saved before models: the ZipGSX `zip` always was");
        // The emulator accepts every spec the launcher's menus can make:
        // they're the core's catalog.
        for m in catalog::MODELS { for &mhz in m.mhz { for &kb in m.cache_kb {
            let c = Config { accel: Some(ZipSettings::of(m.name, mhz, kb, Vec::new())), ..c.clone() };
            assert!(honeycrisp::accel::from_spec(&accel_args(&c)[1]).unwrap().is_some());
        } } }
        let back: Saved = serde_json::from_str(&serde_json::to_string(&Saved { configs: vec![zip], selected: 0 }).unwrap()).unwrap();
        assert_eq!(back.configs[0].accel, Some(ZipSettings::of("zipgsx", 16, 64, Vec::new())), "saved and read back");
    }

    /// A model change keeps what the new model has, and drops what it
    /// doesn't: a cache it wasn't sold with, the 1500's DMA kit.
    #[test]
    fn choosing_a_model_keeps_only_what_it_offers() {
        let mut z = ZipSettings::of("zipgsx", 16, 64, vec!["nocounter".into()]);
        z.set_model("zipgs");
        assert_eq!((z.mhz, z.cache_kb, z.switches.clone()), (16, 8, vec!["nocounter".to_string()]));
        z.dma_kit = true;
        let c = Config { accel: Some(z.clone()), ..Config::new("x") };
        assert_eq!(accel_args(&c), ["--accel", "zipgs:16:8:dma,nocounter"]);
        assert_eq!(honeycrisp::accel::from_spec(&accel_args(&c)[1]).unwrap().unwrap().describe(), "ZipChip GS 16 MHz 8K dma nocounter");
        z.set_model("zipplus");
        assert_eq!((z.cache_kb, z.dma_kit), (16, false));
        z.set_model("zipgsx");
        assert_eq!(z.cache_kb, 16, "the GSX has 16K too");
    }

    /// The Switches menu's checkboxes are the catalog's, each showing the
    /// switch's state; the spec keeps only what differs from the manual.
    #[test]
    fn the_switches_menu_is_the_catalogs_and_keeps_only_changes() {
        let mut z = ZipSettings::of("zipgsx", 16, 64, vec!["nocounter".into()]);
        let shown: Vec<(&str, bool)> = catalog::SWITCHES.iter().map(|s| (s.name, z.switch(s.name))).collect();
        let want: Vec<(&str, bool)> = catalog::SWITCHES.iter().map(|s| (s.name, s.default && s.name != "counter")).collect();
        assert_eq!(shown, want);
        z.set_switch("counter", true);
        assert!(z.switches.is_empty(), "back to the manual's: nothing to name");
        for s in catalog::SWITCHES {
            let mut z = ZipSettings::of("zipgsx", 8, 8, Vec::new());
            z.set_switch(s.name, !s.default);
            let c = Config { accel: Some(z), ..Config::new("x") };
            let label = honeycrisp::accel::from_spec(&accel_args(&c)[1]).unwrap().unwrap().describe();
            assert!(label.ends_with(s.name), "{label}");
        }
    }

    #[test]
    fn the_modem_is_off_by_default_and_passes_its_deny_list() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let saved: Saved = serde_json::from_str(old).unwrap();
        let c = &saved.configs[0];
        assert!(!c.modem && modem_args(c).is_empty(), "old settings: no modem");
        assert!(modem_args(&Config::new("x")).is_empty(), "new machines: no modem");
        let on = Config { modem: true, ..c.clone() };
        assert_eq!(modem_args(&on), ["--modem"]);
        let tailnet = Config { modem_deny: " 100.64.0.0/10 ".into(), ..on.clone() };
        assert_eq!(modem_args(&tailnet), ["--modem-deny", "100.64.0.0/10"]);
        assert!(modem_args(&Config { modem: false, ..tailnet }).is_empty(), "the list alone doesn't turn it on");
        // An older file's allow list (the deny-private days) is dropped, never read as a deny list.
        let older = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard","modem":true,"modem_allow":"192.168.1.20"}],"selected":0}"#;
        let o: Saved = serde_json::from_str(older).unwrap();
        assert_eq!(modem_args(&o.configs[0]), ["--modem"]);
    }

    /// deck (docs/design/deck-library.md U7): "Deck library" writes the
    /// app's deck disk (800K, volume DECK) to the support folder and puts
    /// it in drive 2 (an 800K image there is the 3.5" drive 2, which
    /// Threadsnake's import reads); it refuses a drive 2 already holding
    /// a disk; old settings have it off.
    #[test]
    fn the_deck_library_goes_in_drive_2() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let saved: Saved = serde_json::from_str(old).unwrap();
        let c = &saved.configs[0];
        assert!(!c.deck);
        let dir = std::env::temp_dir().join(format!("hc-deck-{}", std::process::id()));
        assert!(deck_args(c, &dir).unwrap().is_empty());
        let on = Config { deck: true, ..c.clone() };
        let args = deck_args(&on, &dir).unwrap();
        assert_eq!(args[0], "--disk2");
        let img = std::fs::read(&args[1]).unwrap();
        assert_eq!(img, honeycrisp::deck::image().unwrap());
        let mut full = on.clone();
        full.disks[1] = Some("/x/b.po".into());
        assert!(deck_args(&full, &dir).unwrap_err().contains("drive 2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_monitor_look_is_a_flag_and_old_configs_get_clean_pixels() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let saved: Saved = serde_json::from_str(old).unwrap();
        let c = &saved.configs[0];
        assert_eq!((c.crt, c.crt_age, c.fullscreen), (Monitor::Clean, Age::New, false));
        assert!(c.crt_fault_levels.is_empty());
        assert!(display_args(c).is_empty());
        let worn = Config { crt: Monitor::Trinitron, crt_age: Age::Worn, fullscreen: true, ..c.clone() };
        assert_eq!(display_args(&worn), ["--crt", "trinitron", "--crt-age", "worn", "--fullscreen"]);
        let broken = Config { crt_fault_levels: vec![(Fault::Psu, 0.5), (Fault::Ghost, 1.0)], ..worn.clone() };
        assert_eq!(display_args(&broken), ["--crt", "trinitron", "--crt-age", "worn", "--crt-faults", "psu=0.50,ghost=1.00", "--fullscreen"]);
        // A clean screen has no tube to age or break.
        assert_eq!(display_args(&Config { crt: Monitor::Clean, ..broken }), ["--fullscreen"]);
    }

    #[test]
    fn tokens_are_read_from_key_value_lines() {
        let f = "# keys\nexport OPENROUTER_TOKEN=\"sk-or-1\"\nOTHER=x\n";
        assert_eq!(token_from(f, "OPENROUTER_TOKEN").as_deref(), Some("sk-or-1"));
        assert_eq!(token_from(f, "OTHER").as_deref(), Some("x"));
        assert_eq!(token_from(f, "MISSING"), None);
    }

    #[test]
    fn agent_settings_become_flags_and_environment_with_the_key_only_in_the_environment() {
        let a = AgentSettings {
            goal: "write an OS".into(), input: AgentInput::Keyboard, dma: true,
            notes: Some("/n/palimpsest.txt".into()), endpoint: "https://openrouter.ai/api/v1".into(),
            model: "deepseek/deepseek-v4.1-flash-1017".into(), key_var: "OPENROUTER_TOKEN".into(),
            reasoning: "medium".into(), max_tokens: Some(32000), steps: 400, revise: true, debug: false, user_name: default_user_name(), log_dir: None, context_tokens: 32_000,
            temperature: None, top_p: None, seed: None,
        };
        let (args, env) = agent_launch(&a, "OPENROUTER_TOKEN=sk-or-secret\n").unwrap();
        assert_eq!(args, ["--agent", "write an OS", "--agent-steps", "400", "--agent-user", "User", "--agent-keyboard", "--agent-dma", "--agent-revise", "--agent-notes", "/n/palimpsest.txt", "--agent-context", "32000", "--agent-max-tokens", "32000"]);
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("PYTHIA_URL"), Some("https://openrouter.ai/api/v1"));
        assert_eq!(get("PYTHIA_MODEL"), Some("deepseek/deepseek-v4.1-flash-1017"));
        assert_eq!(get("PYTHIA_REASONING"), Some("medium"));
        assert_eq!(get("PYTHIA_MAX_TOKENS"), None, "a flag now, beside the other three");
        assert_eq!(get("PYTHIA_API_KEY"), Some("sk-or-secret"));
        assert!(!args.iter().any(|a| a.contains("secret")), "the key is never an argument");
        // A named key that isn't in ~/.tokens is an error, not a silent no-key run.
        assert!(agent_launch(&a, "").is_err());
        // Applesoft, no DMA, local: no key, no reasoning.
        let local = AgentSettings { input: AgentInput::Applesoft, dma: false, notes: None, key_var: String::new(), reasoning: String::new(), revise: false, ..a };
        let (args, env) = agent_launch(&local, "").unwrap();
        assert!(!args.contains(&"--agent-revise".to_string()));
        assert!(!args.contains(&"--agent-keyboard".to_string()) && !args.contains(&"--agent-dma".to_string()));
        assert!(!env.iter().any(|(n, _)| n == "PYTHIA_API_KEY" || n == "PYTHIA_REASONING"));
    }

    #[test]
    fn the_four_parameters_become_flags_and_unset_ones_stay_the_providers() {
        let a = AgentSettings::new("g".into());
        assert_eq!((a.temperature, a.top_p, a.max_tokens, a.seed), (None, None, Some(4000), None), "new settings: 4000, as before");
        let flags = |a: &AgentSettings| agent_launch(a, "").unwrap().0.into_iter().skip_while(|f| !f.starts_with("--agent-temperature") && !f.starts_with("--agent-top-p") && !f.starts_with("--agent-max-tokens") && !f.starts_with("--agent-seed")).collect::<Vec<_>>();
        assert_eq!(flags(&a), ["--agent-max-tokens", "4000"]);
        let all = AgentSettings { temperature: Some(0.3), top_p: Some(0.9), max_tokens: None, seed: Some(7), ..AgentSettings::new("g".into()) };
        assert_eq!(flags(&all), ["--agent-temperature", "0.3", "--agent-top-p", "0.9", "--agent-max-tokens", "default", "--agent-seed", "7"],
            "max_tokens off: the provider's, said explicitly (the CLI's own default is 4000)");
        // Saved before the parameters existed: they load unset, max_tokens kept.
        let old = r#"{"goal":"g","input":"Palimpsest","dma":false,"notes":null,"endpoint":"e","model":"m","key_var":"","reasoning":"","max_tokens":1,"steps":1}"#;
        let o: AgentSettings = serde_json::from_str(old).unwrap();
        assert_eq!((o.temperature, o.top_p, o.max_tokens, o.seed), (None, None, Some(1), None));
        let back: AgentSettings = serde_json::from_str(&serde_json::to_string(&all).unwrap()).unwrap();
        assert_eq!((back.temperature, back.max_tokens, back.seed), (Some(0.3), None, Some(7)), "off survives a save");
    }

    #[test]
    fn the_palimpsest_agent_launches_with_its_own_flag() {
        let a = AgentSettings { input: AgentInput::Palimpsest, dma: true, ..AgentSettings::new("define fib".into()) };
        let (args, _) = agent_launch(&a, "").unwrap();
        assert!(args.contains(&"--agent-palimpsest".to_string()), "{args:?}");
        assert!(!args.contains(&"--agent-keyboard".to_string()));
        assert!(!args.contains(&"--agent-dma".to_string()), "full control has no DMA option: {args:?}");
    }

    #[test]
    fn the_debugger_toggle_launches_palimpsest_with_or_without_a_goal() {
        // Design P6 (b): --agent-debug, a launcher toggle.
        let mut a = AgentSettings { input: AgentInput::Palimpsest, debug: true, ..AgentSettings::new("find the bug".into()) };
        let (args, _) = agent_launch(&a, "").unwrap();
        assert!(args.contains(&"--agent-debug".to_string()) && args.contains(&"--agent-palimpsest".to_string()), "{args:?}");
        assert!(args.contains(&"--agent".to_string()), "a goal starts a session too: {args:?}");
        a.goal = "  ".into();
        let (args, _) = agent_launch(&a, "").unwrap();
        assert!(args.contains(&"--agent-debug".to_string()), "{args:?}");
        assert!(!args.contains(&"--agent".to_string()), "no goal: the debugger alone, no session until F6: {args:?}");
        // Only Palimpsest has a debugger.
        let other = AgentSettings { input: AgentInput::Keyboard, debug: true, ..AgentSettings::new("x".into()) };
        assert!(!agent_launch(&other, "").unwrap().0.contains(&"--agent-debug".to_string()));
        // Settings saved before the toggle existed load with it off.
        let old = r#"{"goal":"g","input":"Palimpsest","dma":false,"notes":null,"endpoint":"e","model":"m","key_var":"","reasoning":"","max_tokens":1,"steps":1}"#;
        assert!(!serde_json::from_str::<AgentSettings>(old).unwrap().debug);
    }

    #[test]
    fn the_users_name_is_a_setting_that_defaults_to_user() {
        // Mailbox #22: no person's name is built in.
        let a = AgentSettings::new("g".into());
        assert_eq!(a.user_name, "User");
        let args = agent_launch(&a, "").unwrap().0;
        assert!(args.windows(2).any(|w| w == ["--agent-user", "User"]), "{args:?}");
        let ada = AgentSettings { user_name: "Ada".into(), ..AgentSettings::new("g".into()) };
        assert!(agent_launch(&ada, "").unwrap().0.windows(2).any(|w| w == ["--agent-user", "Ada"]));
        let old = r#"{"goal":"g","input":"Palimpsest","dma":false,"notes":null,"endpoint":"e","model":"m","key_var":"","reasoning":"","max_tokens":1,"steps":1}"#;
        assert_eq!(serde_json::from_str::<AgentSettings>(old).unwrap().user_name, "User", "saved settings load with the default");
    }

    #[test]
    fn the_agents_context_size_is_a_setting_that_defaults_to_32000() {
        let a = AgentSettings::new("g".into());
        assert_eq!(a.context_tokens, 32_000);
        let big = AgentSettings { context_tokens: 100_000, ..AgentSettings::new("g".into()) };
        assert!(agent_launch(&big, "").unwrap().0.windows(2).any(|w| w == ["--agent-context", "100000"]));
        let old = r#"{"goal":"g","input":"Palimpsest","dma":false,"notes":null,"endpoint":"e","model":"m","key_var":"","reasoning":"","max_tokens":1,"steps":1}"#;
        assert_eq!(serde_json::from_str::<AgentSettings>(old).unwrap().context_tokens, 32_000, "saved settings load with the default");
    }

    #[test]
    fn agent_runs_are_logged_for_training_by_default_and_can_be_turned_off() {
        let a = AgentSettings::new("g".into());
        assert_eq!(a.log_dir.as_deref(), Some(DEFAULT_LOG_DIR));
        let args = agent_launch(&a, "").unwrap().0;
        assert!(args.windows(2).any(|w| w == ["--agent-log", DEFAULT_LOG_DIR]), "{args:?}");
        let off = AgentSettings { log_dir: None, ..AgentSettings::new("g".into()) };
        assert!(!agent_launch(&off, "").unwrap().0.contains(&"--agent-log".to_string()));
        let old = r#"{"goal":"g","input":"Palimpsest","dma":false,"notes":null,"endpoint":"e","model":"m","key_var":"","reasoning":"","max_tokens":1,"steps":1}"#;
        assert_eq!(serde_json::from_str::<AgentSettings>(old).unwrap().log_dir.as_deref(), Some(DEFAULT_LOG_DIR), "saved settings log too");
    }

    #[test]
    fn an_old_goal_only_config_becomes_agent_settings() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard","agent_goal":"PRINT 4"}],"selected":0}"#;
        let mut saved: Saved = serde_json::from_str(old).unwrap();
        migrate(&mut saved);
        let a = saved.configs[0].agent.as_ref().unwrap();
        assert_eq!(a.goal, "PRINT 4");
        assert_eq!(a.input, AgentInput::Applesoft);
        assert!(saved.configs[0].agent_goal.is_none());
    }

    #[test]
    fn each_machine_logs_to_its_own_file() {
        let p = log_path(&Config::new("Beyond Zork / ROM 01"));
        assert!(p.ends_with("logs/Beyond_Zork___ROM_01.log"), "{}", p.display());
    }

    #[test]
    fn copy_dirs_are_filesystem_safe() {
        assert_eq!(safe_dir_name("GS/OS 6.0.4 (ROM 01)"), "GS_OS_6_0_4__ROM_01_");
    }

    #[test]
    fn checkbox_faults_become_full_strength_sliders() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard","crt":"Composite","crt_faults":["Psu","Rf"]}],"selected":0}"#;
        let mut saved: Saved = serde_json::from_str(old).unwrap();
        migrate(&mut saved);
        assert_eq!(saved.configs[0].crt_fault_levels, [(Fault::Psu, 1.0), (Fault::Rf, 1.0)]);
        assert!(!serde_json::to_string(&saved).unwrap().contains("\"crt_faults\""));
    }

    #[test]
    fn audio_faults_are_a_flag_with_strengths() {
        let mut c = Config::new("a");
        assert!(audio_args(&c).is_empty());
        c.audio_faults = vec![(AudioFault::Buzz, 0.5), (AudioFault::Crackle, 0.0), (AudioFault::Bass, 1.0)];
        assert_eq!(audio_args(&c), ["--audio-faults", "buzz=0.50,bass=1.00"]);
    }

    #[test]
    fn a_broken_board_is_written_out_and_passed_as_a_file() {
        let dir = std::env::temp_dir().join(format!("honeycrisp-board-test-{}", std::process::id()));
        let mut c = Config::new("Bad Board/1");
        assert!(board_args(&c, &dir).unwrap().is_empty(), "a healthy board passes nothing");
        c.board = Some(honeycrisp::board::Profile::random(7));
        let args = board_args(&c, &dir).unwrap();
        assert_eq!(args[0], "--board");
        assert!(args[1].ends_with("Bad_Board_1.json"), "{}", args[1]);
        let back = honeycrisp::board::Profile::from_json(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
        assert_eq!(Some(back), c.board);
        std::fs::remove_dir_all(&dir).ok();
        // Older settings have no board.
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        assert!(serde_json::from_str::<Saved>(old).unwrap().configs[0].board.is_none());
    }

    #[test]
    fn settings_from_before_the_rename_move_into_the_new_folder() {
        let root = std::env::temp_dir().join(format!("honeycrisp-move-test-{}", std::process::id()));
        let (old, new) = (root.join("iigs"), root.join("Honeycrisp"));
        std::fs::create_dir_all(old.join("copies")).unwrap();
        std::fs::write(old.join("launcher.json"), "{}").unwrap();
        adopt_old_support(&old, &new);
        assert!(new.join("launcher.json").exists() && new.join("copies").is_dir());
        assert!(!old.exists());
        // Once moved, a second launch leaves things alone.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("launcher.json"), "stale").unwrap();
        adopt_old_support(&old, &new);
        assert_eq!(std::fs::read_to_string(new.join("launcher.json")).unwrap(), "{}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_self_test_at_launch_is_a_flag() {
        let mut c = Config::new("a");
        assert!(!display_args(&c).contains(&"--self-test".to_string()));
        c.self_test = true;
        assert!(display_args(&c).contains(&"--self-test".to_string()));
    }

    #[test]
    fn the_adb_micro_rom_is_passed_when_chosen() {
        let mut c = Config::new("a");
        assert!(rom_args(&c).is_empty());
        c.rom = Some("/r/rom01.bin".into());
        c.adb_rom = Some("/r/adb.bin".into());
        assert_eq!(rom_args(&c), ["--rom", "/r/rom01.bin", "--adb-rom", "/r/adb.bin"]);
    }

    #[test]
    fn a_blank_disks_volume_is_named_for_its_file_by_prodos_rules() {
        assert_eq!(volume_for(Path::new("/x/Songs.po")), "SONGS");
        assert_eq!(volume_for(Path::new("/x/my work-disk 2.po")), "MYWORKDISK2");
        assert_eq!(volume_for(Path::new("/x/2024.po")), "D2024");
        assert_eq!(volume_for(Path::new("/x/a.very.long.name.indeed.po")), "A.VERY.LONG.NAM");
        assert_eq!(volume_for(Path::new("/x/---.po")), "UNTITLED");
        for p in ["/x/Songs.po", "/x/2024.po", "/x/---.po", "/x/a.very.long.name.indeed.po"] {
            assert!(honeycrisp::prodos::valid_prodos(&volume_for(Path::new(p))), "{p}");
        }
    }

    #[test]
    fn a_blank_disk_is_a_clean_prodos_volume_of_its_size_ready_for_python() {
        let dir = std::env::temp_dir().join(format!("hc-blank-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (kb, blocks) in [(140, 280), (800, 1600)] {
            let p = dir.join(format!("Work{kb}.po"));
            make_blank(&p, kb).unwrap();
            let img = std::fs::read(&p).unwrap();
            assert_eq!(img.len(), blocks * 512);
            let r = honeycrisp::prodos::check(&img);
            assert!(r.errors.is_empty(), "{:?}", r.errors);
            let v = honeycrisp::prodos::Volume::new(&img);
            assert_eq!(v.name(), format!("WORK{kb}"));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_disk_made_here_saves_in_place_whatever_the_machines_setting() {
        let mut c = Config::new("a");
        c.disks = [Some("/x/sys.po".into()), Some("/x/new.po".into())];
        c.fresh = [false, true];
        c.changes = Changes::Discard;
        assert_eq!(disk_mode(&c, 0), (false, false), "the system disk: discarded");
        assert_eq!(disk_mode(&c, 1), (false, true), "the new disk: saved in place");
        c.changes = Changes::PrivateCopy;
        assert_eq!(disk_mode(&c, 0), (true, true));
        assert_eq!(disk_mode(&c, 1), (false, true), "no private copy of a disk made here");
        c.changes = Changes::Original;
        assert_eq!(disk_mode(&c, 0), (false, true));
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let s: Saved = serde_json::from_str(old).unwrap();
        assert_eq!(s.configs[0].fresh, [false, false], "old configs: nothing made here");
    }

    #[test]
    fn the_openrouter_default_is_v4_1_flash_1017_and_the_old_default_moves_to_it() {
        assert_eq!(OPENROUTER.1, "deepseek/deepseek-v4.1-flash-1017");
        let mut s = Saved::default();
        let mut a = Config::new("a");
        a.agent = Some(AgentSettings { model: "deepseek/deepseek-v4.1-flash".into(), ..AgentSettings::new("g".into()) });
        let mut b = Config::new("b");
        b.agent = Some(AgentSettings { model: "qwen/qwen3".into(), ..AgentSettings::new("g".into()) });
        s.configs = vec![a, b];
        migrate(&mut s);
        assert_eq!(s.configs[0].agent.as_ref().unwrap().model, "deepseek/deepseek-v4.1-flash-1017", "the old default: moved");
        assert_eq!(s.configs[1].agent.as_ref().unwrap().model, "qwen/qwen3", "a choice: kept");
    }

    #[test]
    fn hard_disks_keep_their_ids_through_a_save_and_old_configs_have_none() {
        let mut c = Config::new("a");
        c.hard_disks[0] = Some("/x/a.hda".into());
        c.hard_disks[2] = Some("/x/c.hdv".into());
        c.hd_fresh[2] = true;
        c.scsi_rom = Some("/r/341-0437-A.bin".into());
        c.scsi_slot = 5;
        let saved = Saved { configs: vec![c], selected: 0 };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let b = &back.configs[0];
        assert_eq!(b.hard_disks[0].as_deref(), Some("/x/a.hda"));
        assert_eq!(b.hard_disks[1], None, "#4: a gap stays a gap");
        assert_eq!(b.hard_disks[2].as_deref(), Some("/x/c.hdv"));
        assert_eq!((b.hd_fresh[2], b.scsi_slot, b.scsi_rom.as_deref()), (true, 5, Some("/r/341-0437-A.bin")));
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let o: Saved = serde_json::from_str(old).unwrap();
        assert!(o.configs[0].hard_disks.iter().all(Option::is_none));
        assert_eq!((o.configs[0].scsi_slot, o.configs[0].scsi_rom.clone()), (7, None));
        assert!(hd_args(&o.configs[0]).unwrap().is_empty(), "no hard disk: no card, no flags");
    }

    #[test]
    fn the_drive_volume_is_saved_and_passed_with_the_hard_disks() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let o: Saved = serde_json::from_str(old).unwrap();
        assert_eq!(o.configs[0].drive_volume, 50, "older settings: the default");
        let dir = std::env::temp_dir().join(format!("hc-dvol-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.hda");
        std::fs::write(&a, [0u8; 1024]).unwrap();
        let mut cfg = Config::new("dv");
        cfg.drive_volume = 20;
        assert!(hd_args(&cfg).unwrap().is_empty(), "no hard disk: no card, no flags");
        cfg.hard_disks[0] = Some(a.to_string_lossy().into_owned());
        cfg.hd_fresh[0] = true;
        assert!(hd_args(&cfg).unwrap().ends_with(&["--drive-volume".into(), "20".into()]));
        cfg.drive_volume = 0;
        assert!(hd_args(&cfg).unwrap().ends_with(&["--drive-volume".into(), "0".into()]));
        cfg.drive_volume = 50;
        assert!(!hd_args(&cfg).unwrap().contains(&"--drive-volume".to_string()), "the default needs no flag");
        cfg.drive_volume = 70;
        let back: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(back.drive_volume, 70);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A config that never chose a place follows the default (under the
    /// desk, Maddy's pick, 2026-10-25), even after it's saved; a chosen
    /// one is kept and passed unless it is the default.
    #[test]
    fn the_drive_place_is_saved_and_passed_with_the_hard_disks() {
        let old = r#"{"configs":[{"name":"a","rom":null,"disks":[null,null],"ram_kb":1152,"joystick":false,"changes":"Discard"}],"selected":0}"#;
        let o: Saved = serde_json::from_str(old).unwrap();
        assert_eq!(o.configs[0].drive_place, None, "older settings: never chose");
        assert_eq!(drive_place(&o.configs[0]), "under-desk");
        let dir = std::env::temp_dir().join(format!("hc-dplace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.hda");
        std::fs::write(&a, [0u8; 1024]).unwrap();
        let mut cfg = Config::new("dp");
        assert_eq!(cfg.drive_place, None, "a new config follows the default");
        let saved: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(saved.drive_place, None, "and still does once saved");
        cfg.drive_place = Some("room".into());
        assert!(hd_args(&cfg).unwrap().is_empty(), "no hard disk: no card, no flags");
        cfg.hard_disks[0] = Some(a.to_string_lossy().into_owned());
        cfg.hd_fresh[0] = true;
        assert!(hd_args(&cfg).unwrap().ends_with(&["--drive-place".into(), "room".into()]));
        cfg.drive_place = Some("under-desk".into());
        assert!(!hd_args(&cfg).unwrap().contains(&"--drive-place".to_string()), "the default needs no flag");
        cfg.drive_place = None;
        assert!(!hd_args(&cfg).unwrap().contains(&"--drive-place".to_string()));
        cfg.drive_place = Some("desk".into());
        let back: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(back.drive_place.as_deref(), Some("desk"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hard_disks_launch_at_their_ids_and_save_as_their_mode_says() {
        let dir = std::env::temp_dir().join(format!("hc-hd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, c) = (dir.join("a.hda"), dir.join("c.hdv"));
        std::fs::write(&a, [0u8; 1024]).unwrap();
        std::fs::write(&c, [0u8; 1024]).unwrap();
        let mut cfg = Config::new("hd");
        cfg.hard_disks[0] = Some(a.to_string_lossy().into_owned());
        cfg.hard_disks[2] = Some(c.to_string_lossy().into_owned());
        cfg.hd_fresh[2] = true;
        cfg.changes = Changes::Discard;
        let args = hd_args(&cfg).unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(args, ["--hd-id".to_string(), "0".into(), s(&a), "--hd-id".into(), "2".into(), s(&c), "--writeback-hd-id".into(), "2".into()],
            "ID 0 discards; ID 2 was made here and saves in place");
        cfg.changes = Changes::Original;
        cfg.scsi_slot = 4;
        cfg.scsi_rom = Some("/r/rom.bin".into());
        let args = hd_args(&cfg).unwrap();
        assert!(args.windows(2).any(|w| w == ["--writeback-hd-id", "0"]));
        assert!(args.ends_with(&["--scsi-rom".into(), "/r/rom.bin".into(), "--scsi-slot".into(), "4".into()]));
        cfg.hard_disks[5] = Some("/nowhere/x.hda".into());
        assert!(hd_args(&cfg).unwrap_err().contains("hard disk 5"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_blank_hard_disk_is_apples_40sc_by_default_named_for_its_file() {
        let dir = std::env::temp_dir().join(format!("hc-blankhd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Work.hda");
        let (_, blocks) = honeycrisp::scsi::apm::PRESETS[honeycrisp::scsi::apm::DEFAULT_PRESET];
        assert_eq!(make_blank_hd(&p, blocks).unwrap(), ["WORK1", "WORK2"]);
        let img = std::fs::read(&p).unwrap();
        assert_eq!(img.len(), 82_020 * 512);
        let parts = honeycrisp::scsi::apm::partitions(&img);
        assert_eq!(parts.len(), 3, "the map and two volumes");
        for (q, name) in parts[1..].iter().zip(["WORK1", "WORK2"]) {
            let vol = &img[q.start as usize * 512..(q.start + q.size) as usize * 512];
            assert!(honeycrisp::prodos::check(vol).ok());
            assert_eq!(honeycrisp::prodos::Volume::new(vol).name(), name);
        }
        assert!(describe_hd(&p.to_string_lossy()).contains("partitioned disk"));
        let raw = dir.join("raw.img");
        std::fs::write(&raw, vec![0u8; 4096 * 512]).unwrap();
        assert!(describe_hd(&raw.to_string_lossy()).contains("raw disk (no partition map)"));
        assert_eq!(hd_volume_names(Path::new("/x/a.very.long.name.hda"), 2), ["A.VERY.LONG.NA1", "A.VERY.LONG.NA2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}


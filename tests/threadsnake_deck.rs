//! deck, the cyberdeck UI library on disk (docs/design/deck-library.md).
//!
//! Every `tests/deck/cases/NAME.py` runs twice: on CPython, with the fake
//! `iigs` (tests/deck/fake/iigs.py, a byte-exact model of the SHR screen)
//! and `libs/` on its path; and on the machine, with deck's disk (built
//! as the app builds it, the sources stripped: honeycrisp::deck) in slot 6
//! and the case in the program buffer. Their printed output must match,
//! and so must their screens: the pixels, the SCBs and the palettes, byte
//! for byte (when the case imported iigs). So the fake is checked against the machine by every case,
//! and deck's drawing by both.
//!
//! A case's header lines: `# frames: N` raises its frame budget (default
//! 12,000); `# cpython-only` runs it on CPython alone (it drives the fake's
//! test hooks: key(), set_mouse()), where it must succeed;
//! `# expected-fail: WHY` marks a case the machine gets wrong until a ROM
//! fix merges (WHY names it): the machine must still differ from
//! CPython, so the mark is removed when the fix lands.
//! Skips, saying why, when `python3` is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

use honeycrisp::threadsnake::Repl;

/// (import deck alone is ~3,450 frames: the disk reads ~1.2 KB a second)
const DEFAULT_FRAMES: u64 = 12_000;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn python() -> Option<PathBuf> {
    let out = Command::new("python3").arg("-c").arg("import sys; print(sys.executable)").output().ok()?;
    let exe = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !exe.is_empty()).then(|| PathBuf::from(exe))
}

/// deck's disk as the app builds it (honeycrisp::deck::nodes: the sources
/// stripped), as a 140K ProDOS volume named DECK: every machine case so
/// runs the stripped library against CPython's commented one.
fn deck_disk() -> Vec<u8> {
    honeycrisp::prodos::build(&honeycrisp::deck::nodes(), "DECK", honeycrisp::prodos::BLOCKS_140K).unwrap()
}

/// The screen as the fake dumps it: bank $E1's $2000-$9FFF.
type Screen = Vec<u8>;

/// CPython on `case`: its output (and its error's last line), and the
/// screen it left.
fn cpython(py: &Path, case: &Path) -> (String, Screen, bool) {
    cpython_with(py, case, &repo().join("libs"))
}

/// cpython, with deck from `libs` (a folder holding deck/).
fn cpython_with(py: &Path, case: &Path, libs: &Path) -> (String, Screen, bool) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dump = std::env::temp_dir().join(format!("deck-screen-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let path = format!("{}:{}", repo().join("tests/deck/fake").display(), libs.display());
    let out = Command::new(py)
        .args(["-B", "-s"])
        .arg(case)
        .env("PYTHONPATH", &path)
        .env("DECK_SCREEN_OUT", &dump)
        .env("DECK_REPO", repo())
        .output()
        .unwrap();
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        if let Some(last) = String::from_utf8_lossy(&out.stderr).lines().last() {
            s.push_str(last);
            s.push('\n');
        }
    }
    let screen = std::fs::read(&dump).unwrap_or_default();
    let _ = std::fs::remove_file(&dump);
    (s, screen, out.status.success())
}

/// The machine on `src`, deck's disk in slot 6: its output and screen.
fn machine(src: &str, disk: &[u8], frames: u64) -> Result<(String, Screen), String> {
    let mut r = Repl::boot()?;
    r.insert_disk(disk)?;
    r.load_program(src)?;
    let out = r.exec("run()", frames)?;
    Ok((out.text, r.m.sys.mem.slow[0x1_2000..0x1_A000].to_vec()))
}

/// The first difference between two screens, in the parts the machine
/// shows: the pixels, the SCBs ($9D00-$9DC7) and the palettes ($9E00-).
fn screen_difference(want: &[u8], got: &[u8]) -> Option<String> {
    if want.len() != got.len() {
        return Some(format!("the fake's screen has {} bytes, the machine's {}", want.len(), got.len()));
    }
    let shown = |i: usize| i < 0x7DC8 || i >= 0x7E00;
    (0..want.len()).find(|&i| shown(i) && want[i] != got[i]).map(|i| {
        let a = 0x2000 + i;
        let at = if a < 0x9D00 { format!("line {}, byte {}", (a - 0x2000) / 160, (a - 0x2000) % 160) } else { format!("${a:04X}") };
        format!("screen differs at {at}: CPython {:02X}, the machine {:02X}", want[i], got[i])
    })
}

fn cases() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(repo().join("tests/deck/cases")).unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    v.sort();
    v
}

/// Run the cases whose names pass `pick`; the failures, described.
fn run_cases(pick: impl Fn(&str) -> bool) -> Vec<String> {
    let Some(py) = python() else {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return Vec::new();
    };
    let disk = deck_disk();
    let mut bad = Vec::new();
    for case in cases() {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        if !pick(&name) {
            continue;
        }
        let src = std::fs::read_to_string(&case).unwrap();
        let (want, wscreen, ok) = cpython(&py, &case);
        if !ok {
            bad.push(format!("{name}: fails on CPython:\n{want}"));
            continue;
        }
        if src.lines().any(|l| l.trim() == "# cpython-only") {
            eprintln!("{name}: CPython only, ok");
            continue;
        }
        let frames = src.lines().find_map(|l| l.trim().strip_prefix("# frames:")).map_or(DEFAULT_FRAMES, |n| n.trim().parse().unwrap());
        let expect_fail = src.lines().find_map(|l| l.trim().strip_prefix("# expected-fail:")).map(str::trim);
        let result = machine(&src, &disk, frames);
        if let Some(why) = expect_fail {
            match result {
                Ok((got, gscreen)) if got == want && (wscreen.is_empty() || screen_difference(&wscreen, &gscreen).is_none()) =>
                    bad.push(format!("{name}: expected to fail ({why}), but the machine matches CPython: remove the mark")),
                _ => eprintln!("{name}: fails on the machine, as expected ({why})"),
            }
            continue;
        }
        match result {
            Err(e) => bad.push(format!("{name}: {e}")),
            Ok((got, gscreen)) => {
                if got != want {
                    bad.push(format!("{name}: output differs\n--- CPython\n{want}--- the machine\n{got}"));
                } else if let Some(d) = (!wscreen.is_empty()).then(|| screen_difference(&wscreen, &gscreen)).flatten() {
                    bad.push(format!("{name}: {d}"));
                } else {
                    eprintln!("{name}: ok");
                }
            }
        }
    }
    bad
}

/// U1: the fake iigs draws as the machine does (both modes), and deck
/// imports from its disk.
#[test]
fn deck_u1_fake_and_disk() {
    let bad = run_cases(|n| n.starts_with("fake_") || n.starts_with("import_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// The machine's clock ticks a frame (src/machine.rs's pin: 238,944).
const TICKS_A_FRAME: u64 = 238_944;

/// The machine's own time (`sys.ticks`) at each `iigs.ticks()` call while
/// `run()` runs `program`: real time, whatever the frame clock counts
/// (accelerators U9: a disk native samples it less than once a frame, so
/// a guest-measured interval across one undercounts).
fn real_at_ticks(r: &mut Repl, program: &str) -> Vec<u64> {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let bp = img.symbols["igb_ticks"];
    r.load_program(program).unwrap();
    let mut at = Vec::new();
    let o = r.exec_hook("run()", 20_000, bp, &mut |m| at.push(m.sys.ticks)).unwrap();
    assert!(!o.text.contains("Error"), "{}", o.text);
    at
}

/// What run() on `setup` then `body` costs, deck's disk in: (CPU cycles,
/// clock ticks). Ticks are time, slow-RAM stalls included (the SHR bank
/// is 1 MHz memory), so a frame budget is checked in ticks; cycles are
/// the CPU's own work. Subtract the same with an empty body.
fn cost_of(setup: &str, body: &str) -> (u64, u64) {
    let mut r = Repl::boot().unwrap();
    if std::env::var("DECK_800K").is_ok() {
        r.insert_disk(&honeycrisp::deck::image().unwrap()).unwrap();
    } else {
        r.insert_disk(&deck_disk()).unwrap();
    }
    r.load_program(&format!("{setup}\n{body}")).unwrap();
    let (c0, t0) = (r.m.cpu.cycles, r.m.sys.ticks);
    let o = r.exec("run()", 20_000).unwrap();
    assert!(!o.text.contains("Error"), "{body}: {}", o.text);
    (r.m.cpu.cycles - c0, r.m.sys.ticks - t0)
}

/// A probe for development (not a pin): DECK_PROBE=FILE runs FILE's
/// `# setup` part, then reports each `# case NAME` part's cycles.
#[test]
#[ignore]
fn deck_probe() {
    let Ok(f) = std::env::var("DECK_PROBE") else { return };
    let src = std::fs::read_to_string(f).unwrap();
    let mut parts: Vec<(String, String)> = Vec::new();
    for l in src.lines() {
        if let Some(n) = l.strip_prefix("# case ") { parts.push((n.to_string(), String::new())); continue; }
        if l.starts_with("# setup") { parts.push(("setup".into(), String::new())); continue; }
        if let Some(p) = parts.last_mut() { p.1.push_str(l); p.1.push('\n'); }
    }
    let setup = parts.iter().find(|p| p.0 == "setup").map(|p| p.1.clone()).unwrap_or_default();
    let (ec, et) = cost_of(&setup, "pass\n");
    for (name, body) in parts.iter().filter(|p| p.0 != "setup") {
        let (c, t) = cost_of(&setup, body);
        let (c, t) = (c.saturating_sub(ec), t.saturating_sub(et));
        eprintln!("{name}: {c} cycles, {:.2} frames", t as f64 / TICKS_A_FRAME as f64);
    }
}

/// U2: deck.screen and deck.theme in both modes: roles, palettes, the
/// rectangle algebra, dirty rectangles, and the drawing rule (a covered
/// draw skipped and its layer stale; clipped while repainting).
#[test]
fn deck_u2_screen_and_theme() {
    let bad = run_cases(|n| n.starts_with("screen_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// U3: deck.font's faces, deck.wm's windows (stacking, focus, hit tests,
/// exposure, children under the drawing rule, dragging by copy in both
/// modes) and deck.cursor at every pixel phase.
#[test]
fn deck_u3_font_wm_cursor() {
    let bad = run_cases(|n| n.starts_with("font_") || n.starts_with("wm_") || n.starts_with("cursor_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// U4: deck.events' dispatch, timers and loop (CPython cases: the queue
/// as iigs.events gives it, and the adapter over mouse() and $C000).
#[test]
fn deck_u4_events_and_app() {
    let bad = run_cases(|n| n.starts_with("events_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// A long ROM symbol's address (the ROM's own assembly).
fn rom_sym(name: &str) -> u32 {
    static S: std::sync::OnceLock<std::collections::HashMap<String, u32>> = std::sync::OnceLock::new();
    let s = S.get_or_init(|| honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap().symbols);
    *s.get(name).unwrap_or_else(|| panic!("no symbol {name}"))
}

/// A booted machine running `src` (deck's disk in), typed `run()`
/// without waiting, run until super hi-res is on.
fn running(src: &str) -> Repl {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    r.load_program(src).unwrap();
    r.sync();
    for c in b"run()\r" {
        r.press(*c);
    }
    // (import deck reads ~40 KB from the 5.25" disk at ~1.2 KB/s: about
    // 3,450 frames, measured; mailbox #12 (deck-impl))
    for _ in 0..8000 {
        if r.m.sys.video.newvideo & 0x80 != 0 {
            return r;
        }
        r.frames(1);
    }
    panic!("no super hi-res: {}", String::from_utf8_lossy(&r.m.sys.scc.b.tx));
}

/// Serial output from byte `tx0` on, once the prompt is back (or
/// `frames` have run out).
fn until_prompt(r: &mut Repl, tx0: usize, frames: u64) -> String {
    for _ in 0..frames {
        if r.m.sys.scc.b.tx[tx0..].ends_with(b">>> ") {
            break;
        }
        r.frames(1);
    }
    String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned()
}

/// A key through the ADB keyboard (the $C000 latch), not the type-ahead
/// queue (verifier's #6 V-c trap note).
fn key(r: &mut Repl, c: u8, frames: u64) {
    r.m.sys.adb.key_down(c);
    r.m.sys.adb.key_up();
    r.frames(frames);
}

/// Steer the pointer to SHR (x, y) in 320 pixels, `down` held, over
/// `n` frames.
fn point(r: &mut Repl, x: i32, y: i32, down: bool, n: usize) {
    let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
    for _ in 0..n {
        r.m.mouse_to(bx + 2 * x, by + y, down);
        r.frames(1);
    }
}

const PROBE_APP: &str = "import deck
from deck import screen
deck.start(320)
class P:
    focusable = True
    def __init__(self):
        self.x, self.y, self.w, self.h = 8, 8, 40, 12
    def paint(self):
        self.win.fill(self.x, self.y, self.w, self.h, screen.ACCENT)
    def on_down(self, x, y):
        print('down', x, y)
    def on_up(self, x, y, inside):
        print('up', inside)
    def on_key(self, code, mods):
        print('key', code)
        return code != 27
w = deck.Window('IN', 20, 20, 160, 80)
p = w.add(P())
w.set_focus(p)
deck.after(1, lambda: print('ready'))
deck.run()
print('done')
";

/// U4 on the machine: a deck app driven through the ADB: a click on a
/// child (its content coordinates), a burst of keys one frame apart to the
/// focused child (iigs.events), Esc ends
/// run() and the text screen comes back.
#[test]
fn deck_u4_input_on_the_machine() {
    let mut r = running(PROBE_APP);
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        if r.m.sys.scc.b.tx[tx0..].ends_with(b"ready\r\n") || r.m.sys.scc.b.tx[tx0..].ends_with(b"ready\n") { break; }
        r.frames(1);
    }
    // the child is at content (8, 8)-(47, 19); content origin (24, 32)
    point(&mut r, 44, 46, false, 40);
    point(&mut r, 44, 46, true, 3);
    point(&mut r, 44, 46, false, 3);
    // a burst, a frame apart: iigs.events queues each (through the old
    // adapter, $C000's one latch lost all but the last; before main
    // 2bb0847 a key waiting through a busy step's polls was lost too)
    key(&mut r, b'a', 1);
    key(&mut r, b'x', 1);
    key(&mut r, b'y', 1);
    key(&mut r, 27, 30);
    let out = until_prompt(&mut r, tx0, 600);
    assert!(out.replace('\r', "").contains("ready\ndown 20 14\nup True\nkey 97\nkey 120\nkey 121\nkey 27\ndone\n"), "{out}");
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "the text screen at the end");
}

/// The share of a frame a settled idle deck loop (no input, no timers)
/// spends outside its sleeps: the time from vbl()'s or wait()'s entry to
/// its return is sleeping, the rest the loop's. 200 steps; the first 60
/// (deck's lately-busy frames, IDLE_AFTER, and the start) aren't counted.
fn idle_share() -> f64 {
    idle_share_with("")
}

/// idle_share, with `extra` (lines of Python) after the window is made.
fn idle_share_with(extra: &str) -> f64 {
    idle_share_of(&format!("import deck\nfrom deck import events\ndeck.start(320)\nw = deck.Window('IDLE', 20, 20, 160, 80)\n{extra}events.capture(True)\nfor i in range(200):\n    events.step()\n"))
}

/// The share of a frame `src` (a program ending in 200 steps) spends
/// outside its sleeps, past its first 60.
fn idle_share_of(src: &str) -> f64 {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    r.load_program(src).unwrap();
    let sleeps = [(rom_sym("igb_vbl"), rom_sym("ig_vblx")), (rom_sym("ev_wait"), rom_sym("ev_waitx"))];
    let (mut waiting, mut since, mut n, mut first, mut last) = (0u64, None, 0, None, 0u64);
    let o = r.exec_hook("run()", 12_000, honeycrisp::threadsnake::EVERY, &mut |m| {
        let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
        if sleeps.iter().any(|s| s.0 == pc) {
            since = Some(m.sys.ticks);
        } else if sleeps.iter().any(|s| s.1 == pc) {
            if let Some(t) = since.take() {
                n += 1;
                if n > 60 {
                    waiting += m.sys.ticks - t;
                    first.get_or_insert(t);
                    last = m.sys.ticks;
                }
            }
        }
    }).unwrap();
    assert!(!o.text.contains("Error"), "{}", o.text);
    let total = last - first.expect("the loop slept");
    let share = (total - waiting) as f64 / total as f64;
    eprintln!("idle: {:.1} frames for the last {} steps; the loop's share {:.1}% of a frame", total as f64 / TICKS_A_FRAME as f64, n - 60, 100.0 * share);
    share
}

/// U4's target (the design's): a settled idle deck loop costs at most 10%
/// of a frame. Met with iigs.wait: deck sleeps up to IDLE_WAIT frames or
/// to the next timer, an event or a pointer move waking it at once
/// (measured 1.3%; stepping every frame it was 29.7%).
#[test]
fn deck_u4_idle_loop_costs_at_most_a_tenth_of_a_frame() {
    let share = idle_share();
    assert!(share <= 0.10, "idle loop {:.1}% of a frame", 100.0 * share);
}

/// idle_share with a clock, as the demo's: a label set once a second.
fn idle_with_a_clock() -> f64 {
    idle_share_with("from deck.widgets import Label\nl = w.add(Label('0', 4, 4))\nn = [0]\ndef tick():\n    n[0] += 1\n    l.set(str(n[0]))\ndeck.every(60, tick)\n")
}

/// The shipped demo.py as Maddy runs it: on its own disk in drive 1,
/// started by `import demo` at the prompt (the real run()), deck's app
/// disk (honeycrisp::deck::image: 800K, the sources stripped) in the
/// 3.5" drive 2. A poke to $6000 just before deck.run() (the test's copy
/// only) says it is up; returned then.
fn demo_from_its_disk() -> Repl {
    let demo = std::fs::read_to_string(repo().join("examples/deck_demo/demo.py")).unwrap();
    assert!(demo.contains("\ndeck.run()\n"));
    let demo = demo.replace("\ndeck.run()\n", "\npoke(0x6000, 1)\ndeck.run()\n");
    let disk = honeycrisp::prodos::build(&[honeycrisp::prodos::Node::File("demo.py".into(), demo.into_bytes())], "DEMO", honeycrisp::prodos::BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &disk).unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    r.m.sys.mem.fast[0x6000] = 0;
    for c in b"import demo\r" {
        r.press(*c);
    }
    let mut shr_on = None;
    for f in 0..12_000u64 {
        if shr_on.is_none() && r.m.sys.video.newvideo & 0x80 != 0 { shr_on = Some(f); }
        if r.m.sys.mem.fast[0x6000] == 1 {
            eprintln!("the demo: SHR on at frame {:?}, up (the poke) at {f}", shr_on);
            break;
        }
        r.frames(1);
    }
    assert_eq!(r.m.sys.mem.fast[0x6000], 1, "the demo came up: {}", String::from_utf8_lossy(&r.m.sys.scc.b.tx));
    r
}

/// SHR pixel (x, y) of a 320 screen: its colour number.
fn pixel320(r: &Repl, x: usize, y: usize) -> u8 {
    let b = r.m.sys.mem.slow[0x1_2000 + y * 160 + x / 2];
    if x & 1 == 0 { b >> 4 } else { b & 15 }
}

/// What Maddy saw (2026-10-19): the demo from its disk, deck in the 3.5"
/// drive 2, drew window frames but no text and no fills, and the pointer
/// left a trail. The 3.5" driver's sector buffers (sony.s sn_raw ..
/// sn_ws, $03:2000-$29C9) shared bank $03 with graphics' state, and a
/// sector read overwrote iigs.clip's (then at $03:238E): every native
/// honouring the clip drew nothing (an empty clip) or garbage (a file's
/// bytes), grab ignored it, so the pointer's save-under went back
/// clipped away. Through the real path (`import demo`, the stripped
/// disk, the pointer moved by the ADB): the callsign label (UPLINK's
/// content at (168, 16), DIM) has its text, and a pointer moved over the
/// empty desk and away leaves those bytes as they were.
#[test]
fn deck_the_demo_from_its_disk_draws_text_and_the_pointer_leaves_no_trail() {
    let mut r = demo_from_its_disk();
    r.frames(120);
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80, "super hi-res");
    let dim = (168..232).flat_map(|x| (16..24).map(move |y| (x, y))).filter(|&(x, y)| pixel320(&r, x, y) == 4).count();
    assert!(dim >= 40, "the 'callsign' label's text: {dim} DIM pixels in its box");
    // the empty desk under the windows (y 170..190): its bytes, the
    // pointer elsewhere (it starts at the top left)
    let desk = |r: &Repl| (168..190).flat_map(|y| { let a = 0x1_2000 + y * 160 + 40; r.m.sys.mem.slow[a..a + 20].to_vec() }).collect::<Vec<u8>>();
    let before = desk(&r);
    point(&mut r, 90, 175, false, 40);
    assert_ne!(desk(&r), before, "the pointer drawn over the desk");
    point(&mut r, 280, 20, false, 40);
    r.frames(30);
    assert_eq!(desk(&r), before, "the desk under the pointer, put back byte for byte");
}

/// The demo's idle by the method the verifier and I agreed (mailbox #21,
/// lead): the shipped demo.py on a disk, started by `import demo` (the
/// real run()), deck's app disk in the 3.5" drive 2; a poke to $6000
/// just before deck.run() (the test's copy only) says it is up; 600
/// frames to settle, then a 600-frame window (its clock live, ten ticks;
/// the pointer shown and still; no input); busy is the time outside
/// vbl()'s and wait()'s sleeps. The share of a frame busy.
fn demo_idle_agreed() -> f64 {
    let mut r = demo_from_its_disk();
    // (a few frames' shift moves the reading <= 0.1 point; half a second,
    // a clock tick's work then astride an edge, ~1 point: measured)
    r.frames(600);
    let sleeps = [(rom_sym("igb_vbl"), rom_sym("ig_vblx")), (rom_sym("ev_wait"), rom_sym("ev_waitx"))];
    let (mut since, mut sleeping) = (None, 0u64);
    let t0 = r.m.sys.ticks;
    // (the state at t0 is the first boundary's: an exit seen first means
    // a sleep was under way at t0, so it counts from t0)
    let mut seen = false;
    for _ in 0..600 {
        r.m.run_frame_each(&mut |m| {
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            if since.is_none() && sleeps.iter().any(|s| s.0 == pc) {
                since = Some(m.sys.ticks);
                seen = true;
            } else if sleeps.iter().any(|s| s.1 == pc) {
                if let Some(t) = since.take() {
                    sleeping += m.sys.ticks - t;
                } else if !seen {
                    sleeping += m.sys.ticks - t0;
                }
                seen = true;
            }
        });
    }
    let t1 = r.m.sys.ticks;
    if let Some(t) = since { sleeping += t1 - t; }
    let share = 1.0 - sleeping as f64 / (t1 - t0) as f64;
    eprintln!("the demo idle (the agreed method): {:.1}% of a frame busy", 100.0 * share);
    share
}

/// The demo's idle by the agreed method, pinned at what it measures
/// (docs/deck.md says it; the verifier confirms it). ~3 s: it runs in
/// the unit loop.
#[test]
fn deck_the_demo_idle_is_pinned() {
    let share = demo_idle_agreed();
    assert!(share <= 0.125, "the demo idle: {:.1}%", 100.0 * share);
}

/// (the test app's: deck_u4_idle_with_a_clock_costs_at_most_a_tenth.)
/// The lead's target for it: at most 10% with the demo's clock (the
/// verifier's probe found 50.6%: a timer restarted the busy spell).
/// Met once wait woke on pointer moves (main 6feb552) and deck could
/// sleep to the next timer: measured 7.4% (1.3% with no clock).
#[test]
fn deck_u4_idle_with_a_clock_costs_at_most_a_tenth_of_a_frame() {
    let share = idle_with_a_clock();
    assert!(share <= 0.10, "idle loop with a clock {:.1}% of a frame", 100.0 * share);
}

thread_local! {
    /// drag_rate's last release, end to end, in frames.
    static END_TO_END: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A deck app whose window `w` (W x H) is dragged by its title through
/// the ADB for 120 frames, the pointer moving (dx, dy) a frame: the
/// outline's moves a second, counted by the app in ticks, and the
/// release end to end: from the button's up to the screen's last change.
fn drag_rate(w: i32, h: i32, dx: i32, dy: i32, lower: bool) -> (f64, u64) {
    let tweak = std::env::var("DECK_DRAG_TWEAK").unwrap_or_default().replace(';', "\n");
    let src = format!("import deck, iigs
from deck import wm, events
{tweak}
deck.start(320)
{}w = deck.Window('DRAG', 20, 20, {w}, {h})
n = [0, 0, 0]
orig = wm.drag_to
def counted(x, y):
    d = wm._drag[0]
    r = d[6] + 1000 * d[7]
    orig(x, y)
    if d[6] + 1000 * d[7] != r:
        t = iigs.ticks()
        if n[0] == 0:
            n[1] = t
        n[0] += 1
        n[2] = t
wm.drag_to = counted
rel = [0]
end = wm.drag_end
def timed():
    t = iigs.ticks()
    end()
    rel[0] = iigs.ticks() - t
wm.drag_end = timed
deck.after(1, lambda: print('ready'))
deck.run()
print(n[0], n[2] - n[1], rel[0], w.rect)
", if lower { "low = deck.Window('LOW', 100, 60, 180, 120)\n" } else { "" });
    let mut r = running(&src);
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        if String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains("ready") { break; }
        r.frames(1);
    }
    // onto the title bar, press, then move steadily
    point(&mut r, 60, 24, false, 60);
    point(&mut r, 60, 24, true, 4);
    let (mut x, mut y) = (60, 24);
    for _ in 0..120 {
        x += dx;
        y += dy;
        point(&mut r, x, y, true, 1);
    }
    // the release, end to end (the verifier's meter, #13): from the
    // button's up to the screen's last change (SHR bytes hashed a frame)
    // (mouse_to sends nothing while a report is pending: wait for the
    // ADB to be idle, then the up, and check it was sent)
    while !r.m.sys.adb.mouse_idle() { r.frames(1); }
    r.m.mouse_to(honeycrisp::video::BORDER_X as i32 + 2 * x, honeycrisp::video::BORDER_Y as i32 + y, false);
    assert!(!r.m.sys.adb.mouse_button(), "the button's up was sent");
    let shr = |r: &Repl| r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
    let mut prev = shr(&r);
    let mut last_change = 0;
    for f in 1..=60 {
        r.frames(1);
        let now = shr(&r);
        if now != prev { last_change = f; }
        prev = now;
    }
    eprintln!("the release, button up to the last change: {last_change} frames");
    END_TO_END.with(|e| e.set(last_change));
    key(&mut r, 27, 30);
    let out = until_prompt(&mut r, tx0, 600).replace('\r', "");
    let last = out.lines().filter(|l| !l.is_empty() && *l != "ready" && !l.starts_with(">>>")).last().unwrap_or("").to_string();
    assert!(!last.contains("(20, 20,"), "the release moved the window: {last}");
    let v: Vec<u64> = last.split_whitespace().take(3).filter_map(|t| t.parse().ok()).collect();
    assert_eq!(v.len(), 3, "{out}");
    assert!(v[0] >= 10, "the outline hardly moved: {out}");
    let rate = (v[0] - 1) as f64 * 60.0 / v[1] as f64;
    let e2e = END_TO_END.with(|e| e.get());
    eprintln!("drag {w}x{h} by ({dx}, {dy}) a frame{}: the outline {} moves in {} frames: {rate:.1} a second; the release {} frames in the app, {e2e} end to end", if lower { " across a lower window" } else { "" }, v[0], v[1], v[2]);
    (rate, e2e)
}

/// The outline drag as it stands (lead #L10), with iigs.clip and the xor
/// rect (main 89317cf), pinned against creeping back. Measured
/// 2026-10-19 through the ADB, 320: the outline 14.9 a second at any
/// size (the pointer shown: its hide and show are ~0.9 frames a step;
/// hidden, 19.8); the release, button up to the screen's last change,
/// 11 frames at 120 x 64 on the bare desk, 15 across a lower window
/// (was 37 before the native clip).
#[test]
fn deck_drag_rate_is_pinned() {
    let (rate, release) = drag_rate(120, 64, 2, 1, false);
    assert!(rate >= 14.5, "{rate:.1} a second");
    assert!(release <= 12, "the release: {release} frames");
    let (rate, release) = drag_rate(120, 64, 2, 1, true);
    assert!(rate >= 14.5, "across a window: {rate:.1} a second");
    assert!(release <= 16, "the release across a window: {release} frames");
}

/// #L10's targets: the outline follows at 20 a second or more; a release
/// across a lower window within 12 frames, end to end. Not met (14.9 and
/// 15): the pointer's hide and show each step (19.8 a second with it
/// hidden during a drag: a product call, asked), and the release's copy,
/// desk fill and the lower window's chrome natives at its full size
/// (mailbox #21 (deck-impl)).
#[test]
#[ignore = "the pointer's cost during a drag; the release's natives (mailbox #21 (deck-impl))"]
fn deck_drag_holds_20_updates_a_second() {
    let (rate, _) = drag_rate(120, 64, 2, 1, false);
    assert!(rate >= 20.0, "120x64: {rate:.1} a second");
    let (rate, release) = drag_rate(120, 64, 2, 1, true);
    assert!(rate >= 20.0 && release <= 12, "across a window: {rate:.1} a second, release {release} frames");
}

/// A probe (not a pin): the drag rate at several window sizes.
#[test]
#[ignore]
fn deck_drag_rates() {
    for (w, h) in [(80, 48), (96, 56), (112, 60), (120, 64), (160, 80), (200, 100)] {
        drag_rate(w, h, 2, 1, false);
    }
    drag_rate(120, 64, 2, 1, true);
}
/// A probe for development (not a pin): DECK_PROFILE=FILE runs FILE on
/// the machine and prints where the time went, by the ROM symbol each
/// instruction is under (clock ticks, so slow-RAM waits count).
#[test]
#[ignore]
fn deck_profile() {
    let Ok(f) = std::env::var("DECK_PROFILE") else { return };
    let src = std::fs::read_to_string(f).unwrap();
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let mut syms: Vec<(u32, String)> = img.symbols.iter().filter(|(k, v)| !k.contains('@') && !k.contains('.') && **v >= 0xFC0000).map(|(k, &v)| (v, k.clone())).collect();
    syms.sort();
    let name = |pc: u32| -> String {
        if pc < 0xFC0000 { return format!("ram{:02X}", pc >> 16); }
        match syms.binary_search_by_key(&pc, |s| s.0) { Ok(i) => syms[i].1.clone(), Err(0) => "?".into(), Err(i) => syms[i - 1].1.clone() }
    };
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    // setup: everything up to a line '# go'; profiled: the rest
    let (setup, body) = src.split_once("# go\n").unwrap();
    r.load_program(setup).unwrap();
    r.exec("run()", 12_000).unwrap();
    let body = body.to_string();
    r.exec(&format!("exec({:?})", body), 12_000).ok();
    let mut flat: std::collections::HashMap<String, u64> = Default::default();
    let mut last: Option<(u32, u64)> = None;
    let mut total = 0;
    // DECK_PROFILE_COUNT=SYM: also count the times SYM's first
    // instruction runs (vm_next: bytecodes dispatched)
    let count_at = std::env::var("DECK_PROFILE_COUNT").ok().map(|n| rom_sym(&n));
    let mut hits = 0u64;
    let o = r.exec_hook(&format!("exec({body:?})"), 12_000, honeycrisp::threadsnake::EVERY, &mut |m| {
        let t = m.sys.ticks;
        if count_at == Some((m.cpu.pbr as u32) << 16 | m.cpu.pc as u32) { hits += 1; }
        if let Some((pc, t0)) = last { *flat.entry(name(pc)).or_default() += t - t0; total += t - t0; }
        last = Some(((m.cpu.pbr as u32) << 16 | m.cpu.pc as u32, t));
    }).unwrap();
    eprintln!("{}total {:.2} frames; {hits} hits", o.text, total as f64 / TICKS_A_FRAME as f64);
    let mut v: Vec<_> = flat.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, t) in v.iter().take(std::env::var("DECK_PROFILE_N").ok().and_then(|n| n.parse().ok()).unwrap_or(30)) { eprintln!("{:8.3} f {:5.1}% {k}", *t as f64 / TICKS_A_FRAME as f64, 100.0 * *t as f64 / total as f64); }
}


/// U5: the widgets (both modes), through the calls the loop makes, the
/// screen compared with the machine's.
#[test]
fn deck_u5_widgets() {
    let bad = run_cases(|n| n.starts_with("widgets_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// Frames one `body` costs on the machine, after `setup`: N runs of it
/// in a loop, the empty loop's subtracted, by the clock (slow-RAM waits
/// count).
/// As `frames_each`, but timed alone: real time between `iigs.ticks()`
/// calls around the loop and around an empty one, in the same run, so the
/// setup's disk reads (whose time varies run to run) aren't in it
/// (accelerators U9, lead #38).
fn frames_alone(setup: &str, body: &str, n: u64) -> f64 {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    let lp = |b: &str| format!("for i in range({n}):\n    {}", b.replace('\n', "\n    "));
    let at = real_at_ticks(&mut r, &format!("import iigs\n{setup}\niigs.ticks()\n{}\niigs.ticks()\n{}\niigs.ticks()\n", lp(body), lp("pass")));
    ((at[1] - at[0]) as f64 - (at[2] - at[1]) as f64) / n as f64 / TICKS_A_FRAME as f64
}

fn frames_each(setup: &str, body: &str, n: u64) -> f64 {
    let lp = |b: &str| format!("for i in range({n}):\n    {}", b.replace('\n', "\n    "));
    let (_, t) = cost_of(setup, &lp(body));
    let (_, t0) = cost_of(setup, &lp("pass"));
    (t - t0) as f64 / n as f64 / TICKS_A_FRAME as f64
}

const WIDGET_APP: &str = "import deck
from deck.widgets import Label, Button, TextInput
deck.start(320)
w = deck.Window('UPLINK', 20, 20, 200, 100)
log = w.add(Label('idle', 4, 4))
t = w.add(TextInput(4, 20, 180, on_enter=lambda s: log.set('> ' + s)))
b = w.add(Button('PING', 4, 40, on_click=lambda: log.set('pong')))
w.set_focus(t)
";

/// A press's redraw, the click's (with the label it sets), and a key's
/// echo, in frames (the machine's clock).
fn press_click_echo() -> (f64, f64, f64) {
    let press = frames_each(WIDGET_APP, "b.on_down(1, 1)\nb.on_up(1, 1, False)", 20) / 2.0;
    let click = frames_each(WIDGET_APP, "b.on_down(1, 1)\nb.on_up(1, 1, True)", 20) / 2.0;
    // (20 keys into the empty field: each typed at the end, in view)
    let echo = frames_each(WIDGET_APP, "t.on_key(97, 0)", 20);
    eprintln!("a press's redraw {press:.2} frames; with the click's label {click:.2}; a key's echo {echo:.2}");
    (press, click, echo)
}

/// U5 as it stands, pinned against creeping back (measured 2026-10-18:
/// a press 2.20 frames, an echo 2.65; the natives alone are 0.3 and 0.2:
/// the rest is Python, mostly instance attributes, mailbox #17
/// (deck-impl)).
#[test]
fn deck_u5_press_and_echo_are_pinned() {
    let (press, _, echo) = press_click_echo();
    assert!(press <= 2.5, "a press: {press:.2} frames");
    assert!(echo <= 3.0, "an echo: {echo:.2} frames");
}

/// A press through the ADB as a user makes it (the verifier's meter):
/// frames from the button's going down to the first changed byte in the
/// widget's box, the focus coming from a TextInput (WIDGET_APP), for
/// each of three presses.
fn press_to_pixels() -> Vec<u64> {
    let src = format!("{WIDGET_APP}deck.after(1, lambda: print('ready'))\ndeck.run()\n");
    let mut r = running(&src);
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        if String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains("ready") { break; }
        r.frames(1);
    }
    // the button: content (4, 40) of a window at (20, 20): screen (28, 72), 40 x 12
    point(&mut r, 40, 78, false, 60);
    let bytes = |r: &Repl| (72..84).flat_map(|y| { let a = 0x1_2000 + y * 160 + 14; r.m.sys.mem.slow[a..a + 20].to_vec() }).collect::<Vec<u8>>();
    let mut times = Vec::new();
    for _ in 0..3 {
        let before = bytes(&r);
        r.m.mouse_to(honeycrisp::video::BORDER_X as i32 + 80, honeycrisp::video::BORDER_Y as i32 + 78, true);
        let mut n = 0;
        for f in 1..=60 {
            r.frames(1);
            if bytes(&r) != before { n = f; break; }
        }
        times.push(n);
        point(&mut r, 40, 78, false, 30);
        // the focus back to the text input, as the next press finds it
        point(&mut r, 40, 45, true, 4);
        point(&mut r, 40, 45, false, 30);
        point(&mut r, 40, 78, false, 30);
    }
    eprintln!("a press's pixels: {times:?} frames");
    times
}

/// A press's pixels as they stand, pinned (the verifier found 10, 17
/// the first time: the focus's full repaint came first). Measured 6:
/// ~2 of event latency, the press found by inline tests, the face drawn,
/// then the focus moved (its own repaint the indicator alone).
#[test]
fn deck_u5_a_press_shows_within_7_frames() {
    let t = press_to_pixels();
    assert!(t.iter().all(|&n| (1..=7).contains(&n)), "{t:?}");
}

/// The lead's target: within 4 frames.
#[test]
#[ignore = "~2 frames of event latency and ~4 of Python to the face (mailbox #22 (deck-impl))"]
fn deck_u5_a_press_shows_within_4_frames() {
    let t = press_to_pixels();
    assert!(t.iter().all(|&n| (1..=4).contains(&n)), "{t:?}");
}

/// The design's targets: a button press redraws only the button inside
/// one frame; a key typed into a TextInput echoes inside one frame. Not
/// met: an instance attribute costs ~2.2K cycles plus ~230 a letter of
/// its name, hashed at every access (mailbox #17 (deck-impl)).
#[test]
#[ignore = "needs cheaper attribute access in the VM (mailbox #17 (deck-impl))"]
fn deck_u5_press_and_echo_inside_a_frame() {
    let (press, _, echo) = press_click_echo();
    assert!(press <= 1.0, "a press: {press:.2} frames");
    assert!(echo <= 1.0, "an echo: {echo:.2} frames");
}

/// U6: ListView and Menu (with save-under), through the calls the loop
/// makes, the screen compared with the machine's.
#[test]
fn deck_u6_list_and_menu() {
    let bad = run_cases(|n| n.starts_with("menu_"));
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// The design's menu target: it opens and closes with save-under and no
/// full redraw (menu_list pins the screen restored byte for byte); the
/// cost of each, measured, and a highlight's move.
#[test]
fn deck_u6_menu_costs() {
    let app = "import deck\nfrom deck.widgets import Menu\ndeck.start(320)\nw = deck.Window('W', 10, 10, 200, 120)\nm = Menu(['Open', 'Save as', 'Close', 'Quit'])\n";
    let open = frames_each(app, "m.open(40, 40)\nm.close()", 10);
    let hot = frames_alone(&format!("{app}m.open(40, 40)\n"), "m.on_move(44, 43)\nm.on_move(44, 52)", 10) / 2.0;
    eprintln!("a menu's open and close {open:.2} frames; a highlight's move {hot:.2}");
    // measured 2026-10-18: 12.9 and 4.25 (two rows): Python, mostly
    // attribute access (mailbox #17 (deck-impl)); pinned against creep
    assert!(open <= 14.0, "open and close: {open:.2} frames");
    assert!(hot <= 5.0, "a highlight's move: {hot:.2} frames");
}

/// U7 (lead #L2): the API card ships on the disk as deck/CARD.txt, at
/// most 2 KB, and its example runs as written (on CPython with the fake,
/// and on the machine, screens compared), with `f` a function and a
/// quit after two frames.
#[test]
fn deck_u7_the_card_is_small_and_its_example_runs() {
    let card = std::fs::read_to_string(repo().join("libs/deck/CARD.txt")).unwrap();
    assert!(card.len() <= 2048, "the card is {} bytes", card.len());
    assert!(card.is_ascii(), "the card is ASCII (the machine's character set)");
    let lines: Vec<&str> = card.lines().collect();
    let a = lines.iter().position(|l| l.trim() == "import deck").expect("the example's import deck");
    let b = lines.iter().position(|l| l.trim().starts_with("deck.run()")).expect("the example's deck.run()");
    let mut src = String::from("def f():\n    pass\n");
    for l in &lines[a..b] {
        src.push_str(l.trim());
        src.push('\n');
    }
    src.push_str("deck.after(2, deck.quit)\ndeck.run(text=False)\nprint('ran', len(w.children))\n");
    let Some(py) = python() else {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return;
    };
    let path = std::env::temp_dir().join(format!("deck-card-{}.py", std::process::id()));
    std::fs::write(&path, &src).unwrap();
    let (want, wscreen, ok) = cpython(&py, &path);
    assert!(ok && want == "ran 3\n", "CPython: {want}\n{src}");
    let (got, gscreen) = machine(&src, &deck_disk(), DEFAULT_FRAMES).unwrap();
    assert_eq!(got, want, "the machine");
    assert_eq!(screen_difference(&wscreen, &gscreen), None);
}

/// Maddy's minesweeper run (2026-10-20): with no recipe for a widget of
/// its own, the agent read deck's sources for 12 steps, then drew its
/// cells in palette numbers, black on black in 'amber'. The card's recipe
/// (a Widget subclass: paint at self.at(), on_down, redraw) runs as
/// written, in a window, on CPython and on the machine, screens compared;
/// a press reaches on_down; and the card says colours are roles.
#[test]
fn deck_the_cards_widget_recipe_runs_and_colours_are_roles() {
    let card = std::fs::read_to_string(repo().join("libs/deck/CARD.txt")).unwrap();
    assert!(card.contains("Colours: always screen roles (DESK BG FG ACCENT DIM WARN OK), never palette numbers; themes remap them."), "{card}");
    let lines: Vec<&str> = card.lines().collect();
    let a = 1 + lines.iter().position(|l| l.starts_with("Own widgets:")).expect("the recipe");
    assert!(lines[a..].iter().take_while(|l| l.starts_with(' ')).any(|l| l.trim_start().starts_with("class ") && l.contains("Widget)")), "a Widget subclass");
    let b = a + lines[a..].iter().position(|l| l.trim_start().starts_with("w.add(")).expect("the recipe's w.add");
    let indent = lines[a].len() - lines[a].trim_start().len();
    let mut src = String::from("import deck\ndeck.start(320, 'amber')\nw = deck.Window('W', 20, 20, 120, 80)\n");
    for l in &lines[a..=b] {
        src.push_str(&l[indent.min(l.len() - l.trim_start().len())..]);
        src.push('\n');
    }
    let made = lines[b].trim_start().strip_prefix("w.add(").unwrap().trim_end_matches(')');
    src.push_str(&format!("c = w.children[-1]\nc.on_down(c.x, c.y)\ndeck.after(2, deck.quit)\ndeck.run(text=False)\nprint('made', {made:?}, len(w.children))\n"));
    let Some(py) = python() else {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return;
    };
    let path = std::env::temp_dir().join(format!("deck-recipe-{}.py", std::process::id()));
    std::fs::write(&path, &src).unwrap();
    let (want, wscreen, ok) = cpython(&py, &path);
    assert!(ok && want.starts_with("made"), "CPython: {want}\n{src}");
    let (got, gscreen) = machine(&src, &deck_disk(), DEFAULT_FRAMES).unwrap();
    assert_eq!(got, want, "the machine");
    assert_eq!(screen_difference(&wscreen, &gscreen), None);
}

/// U7: the app's own deck disk (honeycrisp::deck::image, 800K) in 3.5"
/// drive 2, a user's 5.25" disk the root: `import deck` finds it through
/// sys.path's '/DECK', and its card reads.
#[test]
fn deck_u7_the_apps_disk_imports_from_3_5_drive_2() {
    let user = honeycrisp::prodos::build(&[honeycrisp::prodos::Node::File("mine.py".into(), b"X = 1\n".to_vec())], "MINE", honeycrisp::prodos::BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &user).unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    let o = r.exec("import mine, deck, sys; print(mine.X, deck.VERSION, sys.path)", 12_000).unwrap();
    assert_eq!(o.text, "1 0.1 ['/', '/DECK']\n");
    let o = r.exec("f = open('/DECK/deck/CARD.txt'); print(f.read(5)); f.close()", 3_000).unwrap();
    assert_eq!(o.text, "DECK:\n");
}

/// The screen as the machine shows it (its framebuffer, borders and
/// all), as a PNG at `path`: DECK_SHOT=path with the demo's test.
fn shot(r: &Repl, path: &str) {
    let (w, h) = (honeycrisp::video::FB_W as u32, honeycrisp::video::FB_H as u32);
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = r.m.sys.fb.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// U7: examples/deck_demo on the machine, driven through the ADB: a
/// callsign typed and sent with Return, ENCRYPT ticked, SEND pressed,
/// MODE's menu picked from by press-drag-release, LOG dragged by its
/// title, the clock left to run; Esc ends it and it says what happened.
#[test]
fn deck_u7_the_demo_runs_on_the_machine() {
    let src = std::fs::read_to_string(repo().join("examples/deck_demo/demo.py")).unwrap();
    let mut r = running(&src);
    let tx0 = r.m.sys.scc.b.tx.len();
    r.frames(1500);
    for &c in b"K1MAD\r" {
        key(&mut r, c, 6);
    }
    // the form's content is at (168, 16): ENCRYPT (0, 26), SEND (0, 42),
    // MODE (56, 42) whose menu opens under it (y 70; rows 9 apart from 72)
    point(&mut r, 172, 44, false, 40);
    point(&mut r, 172, 44, true, 6);
    point(&mut r, 172, 44, false, 30);
    point(&mut r, 176, 61, false, 30);
    point(&mut r, 176, 61, true, 6);
    point(&mut r, 176, 61, false, 30);
    point(&mut r, 230, 61, false, 30);
    point(&mut r, 230, 61, true, 30);
    point(&mut r, 232, 85, true, 30);
    point(&mut r, 232, 85, false, 30);
    // LOG by its title, down 30
    point(&mut r, 60, 8, false, 40);
    point(&mut r, 60, 8, true, 6);
    for i in 0..30 {
        point(&mut r, 60, 9 + i, true, 1);
    }
    point(&mut r, 60, 38, false, 40);
    r.frames(200);
    if let Ok(path) = std::env::var("DECK_SHOT") {
        shot(&r, &path);
    }
    key(&mut r, 27, 30);
    let out = until_prompt(&mut r, tx0, 3000).replace('\r', "");
    assert!(out.contains("deck demo: 2 sent, 6 lines,"), "{out}");
    assert!(!out.contains("Error"), "{out}");
}

/// docs/deck.md's first window (the "Getting started" block) runs as
/// written (13 lines at most: ten past the imports and start), on CPython and
/// on the machine, screens equal, with a click on its button through
/// the calls the loop makes and a quit after two frames.
#[test]
fn deck_the_getting_started_example_runs() {
    let doc = std::fs::read_to_string(repo().join("docs/deck.md")).unwrap();
    let start = doc.find("## Getting started").expect("a Getting started section");
    let a = doc[start..].find("```python\n").unwrap() + start + 10;
    let b = doc[a..].find("```").unwrap() + a;
    let code = &doc[a..b];
    assert!(code.lines().count() <= 13, "the first window is short: {} lines", code.lines().count());
    let run = code.find("deck.run()").expect("it ends in deck.run()");
    let src = format!("{}b = w.children[-1]\nb.on_down(1, 1)\nb.on_up(1, 1, True)\ndeck.after(2, deck.quit)\ndeck.run(text=False)\nprint(shown.text)\n", &code[..run]);
    let Some(py) = python() else {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return;
    };
    let path = std::env::temp_dir().join(format!("deck-start-{}.py", std::process::id()));
    std::fs::write(&path, &src).unwrap();
    let (want, wscreen, ok) = cpython(&py, &path);
    assert!(ok && want == "pressed 1 times\n", "CPython: {want}\n{src}");
    let (got, gscreen) = machine(&src, &deck_disk(), DEFAULT_FRAMES).unwrap();
    assert_eq!(got, want, "the machine");
    assert_eq!(screen_difference(&wscreen, &gscreen), None);
}

/// docs/deck.md's import note, deck in 3.5" drive 2 and already imported
/// once: a second `import deck` (and its widgets) at the prompt is instant
/// (at most the one frame boundary its ticks may cross); a program started
/// with run() (which clears the session first) brings them in again from
/// the disk, in real frames (the machine's clock) about 39 s: measured
/// 2,337 on b058d1e and 2,331 with U9. (Before accelerators U9 this was
/// pinned at 240 of the program's own ticks; that clock undercounted the
/// disk reads 10.7x, 218 ticks for 2,337 frames.)
#[test]
fn deck_a_second_import_is_instant_at_the_prompt() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    assert_eq!(r.exec("import deck, iigs; from deck import widgets", 12_000).unwrap().text, "");
    let o = r.exec("t = iigs.ticks(); import deck; from deck import widgets; print(iigs.ticks() - t)", 600).unwrap();
    let n: u64 = o.text.trim().parse().unwrap();
    assert!(n <= 1, "at the prompt: {n} frames");
    let at = real_at_ticks(&mut r, "import iigs\nt = iigs.ticks()\nimport deck\nfrom deck import widgets\nprint(iigs.ticks() - t)\n");
    let n = (at[1] - at[0]) as f64 / TICKS_A_FRAME as f64;
    eprintln!("a second import under run(): {n:.0} real frames");
    assert!(n <= 2_400.0, "under run(): {n:.0} real frames");
}

/// A probe for development (not a pin): DECK_RUN=FILE runs FILE on the
/// machine with deck's disk and prints what it printed.
#[test]
#[ignore]
fn deck_run() {
    let Ok(f) = std::env::var("DECK_RUN") else { return };
    let (out, _) = machine(&std::fs::read_to_string(f).unwrap(), &deck_disk(), 20_000).unwrap();
    eprintln!("{out}");
}

/// The pointer's first move after a quiet spell shows at once: iigs.wait
/// wakes on a move (main 6feb552), so deck sleeps long and still follows.
/// Frames from the ADB move to the screen's first change, after 200
/// quiet frames, three times.
#[test]
fn deck_the_pointers_first_move_after_quiet_shows_at_once() {
    let src = format!("{WIDGET_APP}deck.after(1, lambda: print('ready'))\ndeck.run()\n");
    let mut r = running(&src);
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        if String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains("ready") { break; }
        r.frames(1);
    }
    let shr = |r: &Repl| r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
    let mut times = Vec::new();
    for k in 0..3 {
        r.frames(200);
        while !r.m.sys.adb.mouse_idle() { r.frames(1); }
        let before = shr(&r);
        r.m.sys.adb.mouse_move(if k % 2 == 0 { 6 } else { -6 }, 3, false);
        let mut n = 0;
        for f in 1..=30 {
            r.frames(1);
            if shr(&r) != before { n = f; break; }
        }
        times.push(n);
    }
    eprintln!("the pointer's first move after quiet: {times:?} frames");
    assert!(times.iter().all(|&n| (1..=2).contains(&n)), "{times:?}");
}

/// The disk's stripped sources (honeycrisp::deck::strip) behave as the
/// commented ones: every case on CPython with each, the same output and
/// the same screen.
#[test]
fn deck_the_stripped_library_behaves_as_the_source() {
    let Some(py) = python() else {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return;
    };
    let dir = std::env::temp_dir().join(format!("deck-stripped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("deck")).unwrap();
    let mut before = 0;
    let mut after = 0;
    for (n, s) in honeycrisp::deck::FILES {
        let t = if n.ends_with(".py") { honeycrisp::deck::strip(s) } else { s.to_string() };
        if n.ends_with(".py") { before += s.len(); after += t.len(); }
        std::fs::write(dir.join("deck").join(n), t).unwrap();
    }
    eprintln!("deck's sources: {before} bytes, stripped {after} ({}%)", 100 * after / before);
    let mut bad = Vec::new();
    for case in cases() {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let (want, wscreen, ok) = cpython(&py, &case);
        let (got, gscreen, ok2) = cpython_with(&py, &case, &dir);
        if ok != ok2 || got != want {
            bad.push(format!("{name}: the source printed\n{want}the stripped\n{got}"));
        } else if let Some(d) = (!wscreen.is_empty()).then(|| screen_difference(&wscreen, &gscreen)).flatten() {
            bad.push(format!("{name}: {d}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// The drag outline doesn't flicker, judged on the picture: over 120
/// frames of motion through the ADB, the frames the machine shows with
/// the outline missing. The pointer is off (its arrow is in the outline's
/// colour); the window's chrome has none of it, so the outline is the
/// only FG-coloured thing on the screen: a frame with fewer than half the
/// FG pixels of the motion's typical (median) frame is a frame without
/// it. Returns (frames without it, motion frames).
fn outline_gaps(w: i32, h: i32) -> (u64, u64) {
    let src = format!("import deck\ndeck.start(320, 'neon', pointer=False)\nw = deck.Window('DRAG', 20, 20, {w}, {h})\ndeck.after(1, lambda: print('ready'))\ndeck.run()\n");
    let mut r = running(&src);
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        if String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains("ready") { break; }
        r.frames(1);
    }
    point(&mut r, 60, 24, false, 60);
    point(&mut r, 60, 24, true, 10);
    let fg = honeycrisp::video::rgb12(0x0FD);
    let (mut x, mut y) = (60, 24);
    let mut counts = Vec::new();
    for _ in 0..120 {
        x += 2;
        y += 1;
        point(&mut r, x, y, true, 1);
        counts.push(r.m.sys.fb.iter().filter(|&&p| p == fg).count());
    }
    point(&mut r, x, y, false, 20);
    key(&mut r, 27, 30);
    let mut sorted = counts.clone();
    sorted.sort();
    let typical = sorted[sorted.len() / 2];
    assert!(typical > 0, "no outline seen at all");
    let gaps = counts.iter().filter(|&&c| c * 2 < typical).count() as u64;
    eprintln!("outline {w}x{h}: {gaps} of 120 motion frames shown without it (FG pixels a frame, median {typical})");
    (gaps, 120)
}

#[test]
fn deck_the_drag_outline_doesnt_flicker() {
    for (w, h) in [(120, 64), (200, 100)] {
        let (gaps, frames) = outline_gaps(w, h);
        assert!(gaps <= 3, "{w}x{h}: {gaps} of {frames} frames shown without the outline");
    }
}

/// Accelerators U10 (lead #38): a disk read's yields (track.s, prodos.s:
/// vm_poll between fields and blocks) do no frame's work, so U9's clock,
/// which counts nearly every frame, doesn't make reads miss address fields.
/// `import deck` and its Menu from the 140K disk, in real frames: on
/// b058d1e (before U9) 2,526; with U9 alone 2,830 (+12%).
#[test]
fn deck_a_disk_import_costs_what_it_did_before_u9() {
    const BASE: f64 = 2_526.0;
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    let at = real_at_ticks(&mut r, "import iigs\niigs.ticks()\nimport deck\nfrom deck.widgets import Menu\niigs.ticks()\n");
    let n = (at[1] - at[0]) as f64 / TICKS_A_FRAME as f64;
    eprintln!("deck and Menu from the 140K disk: {n:.0} real frames (b058d1e: {BASE})");
    assert!(n <= BASE * 1.01, "{n:.0} real frames, b058d1e {BASE}");
}

/// Accelerators U11 (lead #41, #43): across a disk read the frame clock
/// still counts frames (only the frame's work waits): at the read's yields
/// and at each address field it searches for. Its seek and spin-up waits
/// (cycle-counted, no sample) still lose theirs, so a program's own
/// iigs.ticks() across `import deck` is about 39% of the machine's frames
/// (746 of 1,913); b058d1e 10%, U9 19%, U10 2.8%. docs/threadsnake-
/// deviations.md says so.
#[test]
fn deck_ticks_keep_time_across_a_disk_import() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&deck_disk()).unwrap();
    let mut out = String::new();
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    r.load_program("import iigs\nt = iigs.ticks()\nimport deck\nprint(iigs.ticks() - t)\n").unwrap();
    let mut at = Vec::new();
    let o = r.exec_hook("run()", 20_000, img.symbols["igb_ticks"], &mut |m| at.push(m.sys.ticks)).unwrap();
    out.push_str(&o.text);
    let guest: f64 = out.trim().parse().unwrap();
    let host = (at[1] - at[0]) as f64 / TICKS_A_FRAME as f64;
    eprintln!("across import deck: guest {guest} ticks, host {host:.0} frames ({:.1}%)", guest / host * 100.0);
    assert!(guest >= host * 0.38 && guest <= host * 1.01, "guest {guest} ticks, host {host:.0} frames");
}

//! deck, the cyberdeck UI library on disk (docs/design/deck-library.md).
//!
//! Every `tests/deck/cases/NAME.py` runs twice: on CPython, with the fake
//! `iigs` (tests/deck/fake/iigs.py, a byte-exact model of the SHR screen)
//! and `libs/` on its path; and on the machine, with deck's disk (built
//! from `libs/`, as `honeycrisp-disk libs deck.po` builds it) in slot 6
//! and the case in the program buffer. Their printed output must match,
//! and so must their screens: the pixels, the SCBs and the palettes, byte
//! for byte (when the case imported iigs). So the fake is checked against the machine by every case,
//! and deck's drawing by both.
//!
//! A case's header lines: `# frames: N` raises its frame budget (default
//! 3000); `# cpython-only` runs it on CPython alone (it drives the fake's
//! test hooks: key(), set_mouse()), where it must succeed.
//! Skips, saying why, when `python3` is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

use honeycrisp::threadsnake::Repl;

const DEFAULT_FRAMES: u64 = 3000;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn python() -> Option<PathBuf> {
    let out = Command::new("python3").arg("-c").arg("import sys; print(sys.executable)").output().ok()?;
    let exe = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !exe.is_empty()).then(|| PathBuf::from(exe))
}

/// deck's disk: `libs/` as a 140K ProDOS volume named DECK.
fn deck_disk() -> Vec<u8> {
    let nodes = honeycrisp::prodos::read_folder(&repo().join("libs")).unwrap();
    honeycrisp::prodos::build(&nodes, "DECK", honeycrisp::prodos::BLOCKS_140K).unwrap()
}

/// The screen as the fake dumps it: bank $E1's $2000-$9FFF.
type Screen = Vec<u8>;

/// CPython on `case`: its output (and its error's last line), and the
/// screen it left.
fn cpython(py: &Path, case: &Path) -> (String, Screen, bool) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dump = std::env::temp_dir().join(format!("deck-screen-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let path = format!("{}:{}", repo().join("tests/deck/fake").display(), repo().join("libs").display());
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
        eprintln!("skipping: no python3");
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
        match machine(&src, &disk, frames) {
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

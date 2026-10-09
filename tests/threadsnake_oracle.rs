//! The Threadsnake oracle: every `tests/threadsnake/NAME.py` runs on CPython
//! and on the emulated IIgs (`run()` at the `>>>` prompt, output read from
//! SCC channel B), and the two outputs must match byte for byte.
//!
//! A program that fails on CPython is expected to print what it printed,
//! then the last line of stderr (the exception line).
//!
//! A known deviation names its IIgs output in `# iigs: TEXT` lines (one per
//! output line); then the IIgs must print exactly those, CPython must print
//! something else, and `docs/threadsnake-deviations.md` must link the file.
//!
//! `# frames: N` raises a program's frame budget (default 3000).
//! Skips, saying why, when `python3` is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

use honeycrisp::threadsnake::Repl;

const DEFAULT_FRAMES: u64 = 3000;

fn cpython(path: &Path) -> Option<String> {
    let out = Command::new("python3").arg("-I").arg(path).output().ok()?;
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        if let Some(last) = err.lines().last() {
            s.push_str(last);
            s.push('\n');
        }
    }
    Some(s)
}

fn iigs(src: &str, frames: u64) -> Result<(String, u64), String> {
    let mut r = Repl::boot()?;
    r.load_program(src)?;
    let out = r.exec("run()", frames)?;
    Ok((out.text, out.frames))
}

fn first_difference(a: &str, b: &str) -> String {
    for (n, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            return format!("line {}: expected {x:?}, got {y:?}", n + 1);
        }
    }
    format!("line counts differ: expected {}, got {}", a.lines().count(), b.lines().count())
}

/// Check one program; Err describes the mismatch.
fn check(path: &Path, deviations: &str) -> Result<String, String> {
    let src = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let frames = src
        .lines()
        .find_map(|l| l.trim().strip_prefix("# frames:"))
        .map_or(DEFAULT_FRAMES, |n| n.trim().parse().expect("# frames: N"));
    let deviation: Vec<&str> = src
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("# iigs:"))
        .map(|t| t.strip_prefix(' ').unwrap_or(t))
        .collect();
    let python = cpython(path).ok_or("python3 did not run")?;
    let expected = if deviation.is_empty() {
        python
    } else {
        let e: String = deviation.iter().map(|l| format!("{l}\n")).collect();
        if e == python {
            return Err(format!("{name}: `# iigs:` output equals CPython's; not a deviation"));
        }
        if !deviations.contains(&format!("tests/threadsnake/{name}")) {
            return Err(format!("{name}: deviation not listed in docs/threadsnake-deviations.md"));
        }
        e
    };
    let (got, used) = iigs(&src, frames).map_err(|e| format!("{name}: {e}"))?;
    if got != expected {
        return Err(format!(
            "{name}: {}\n--- expected ---\n{expected}--- IIgs ---\n{got}",
            first_difference(&expected, &got)
        ));
    }
    Ok(format!("{name}: ok, {used} frames"))
}

#[test]
fn every_program_matches_cpython() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: no python3 on PATH");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let deviations = std::fs::read_to_string(dir.join("docs/threadsnake-deviations.md")).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("tests/threadsnake"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no tests/threadsnake/*.py");
    let results: Vec<Result<String, String>> = std::thread::scope(|s| {
        let hs: Vec<_> = files.iter().map(|f| s.spawn(|| check(f, &deviations))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("panicked".into()))).collect()
    });
    let mut failed = Vec::new();
    for r in results {
        match r {
            Ok(m) => eprintln!("{m}"),
            Err(e) => failed.push(e),
        }
    }
    assert!(failed.is_empty(), "{} of {} programs differ:\n\n{}", failed.len(), files.len(), failed.join("\n\n"));
}

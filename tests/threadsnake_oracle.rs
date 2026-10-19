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
//! A SyntaxError is compared by type only: the IIgs must raise it where
//! CPython does (so nothing runs), but its message may differ
//! (docs/threadsnake-deviations.md). Every other line is compared exactly.
//!
//! CPython runs each program (but a deviation) twice; outputs that differ
//! (a set of strs printed as it iterates, its order set by the hash seed)
//! are an error.
//!
//! `# frames: N` raises a program's frame budget (default 3000).
//! `# torture: skip` keeps a program out of the collect-every-allocation run.
//! Skips, saying why, when `python3` is missing.
//!
//! A program with files (T6a): `tests/threadsnake/libs/CASE/main.py` and
//! the rest of its folder. CPython runs `main.py` in that folder (`-B`: no
//! `__pycache__` left in the tree); the IIgs gets the folder as a ProDOS
//! disk in slot 6 (src/prodos.rs) and `main.py` in the program buffer.
//! Its `# ...` lines are main.py's, and the deviations doc names
//! `tests/threadsnake/libs/CASE`. `# disk: 3.5` puts the folder on an
//! 800K disk in the 3.5" drive instead (T7a U5), with no 5.25" disk.

use std::path::{Path, PathBuf};
use std::process::Command;

use honeycrisp::cpu::Bus;
use honeycrisp::threadsnake::Repl;

const DEFAULT_FRAMES: u64 = 3000;

/// The CPython interpreter, resolved once: running pyenv's `python3` shim
/// per program costs several shell processes each (mailbox #11).
fn python() -> Option<&'static Path> {
    static EXE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        let out = Command::new("python3").arg("-c").arg("import sys; print(sys.executable)").output().ok()?;
        let exe = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (out.status.success() && !exe.is_empty()).then(|| PathBuf::from(exe))
    })
    .as_deref()
}

fn cpython(path: &Path) -> Option<String> {
    cpython_in(path, None)
}

/// CPython on `path`; a libs case runs in `dir` when given (T7b U8: a
/// copy of its folder, so a program that writes never writes the
/// checkout).
fn cpython_in(path: &Path, dir: Option<&Path>) -> Option<String> {
    let out = if path.file_name().is_some_and(|n| n == "main.py") {
        Command::new(python()?).args(["-B", "-E", "-s", "main.py"]).current_dir(dir.unwrap_or(path.parent()?)).output().ok()?
    } else {
        Command::new(python()?).arg("-I").arg(path).output().ok()?
    };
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

/// The program run on the IIgs: its output, its frames, and (a case that
/// writes, T7b U8) its disk's image afterwards.
fn iigs(src: &str, disk: Option<&[u8]>, frames: u64, torture: bool, writes: bool) -> Result<(String, u64, Option<Vec<u8>>), String> {
    let mut r = Repl::boot()?;
    if let Some(img) = disk {
        r.insert_disk(img)?;
    }
    if torture {
        r.torture();
    }
    r.load_program(src)?;
    let out = r.exec("run()", frames)?;
    if !writes {
        // (T6a U11b, reviewer #39: the reader writes nothing, ever; T7a-0,
        // lead #6: by the three-part check)
        r.disks_unchanged()?;
        return Ok((out.text, out.frames, None));
    }
    let img = disk.map(|i| if i.len() == honeycrisp::prodos::BLOCKS_800K * 512 {
        r.m.sys.iwm.drives35[0].disk.as_mut().map(|d| d.to_image()).unwrap_or_default()
    } else {
        r.m.sys.iwm.disks[0].as_ref().map(|d| d.to_image()).unwrap_or_default()
    });
    Ok((out.text, out.frames, img))
}

/// A copy of the case folder `from` in a fresh temp dir.
fn copy_case(from: &Path) -> Result<PathBuf, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let to = std::env::temp_dir().join(format!("ts-oracle-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&to);
    fn cp(a: &Path, b: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? {
            let e = e?;
            let (s, d) = (e.path(), b.join(e.file_name()));
            if s.is_dir() { cp(&s, &d)? } else { std::fs::copy(&s, &d).map(|_| ())? }
        }
        Ok(())
    }
    cp(from, &to).map_err(|e| format!("copying {}: {e}", from.display()))?;
    Ok(to)
}

/// T7b U8: a case that writes leaves a disk ProDOS reads (prodos::check: no
/// error and no leak), and every file CPython left in its folder is on
/// the disk with the same bytes (the disk's CR read as LF: ProDOS text).
fn same_files(name: &str, host: &Path, img: &[u8]) -> Result<(), String> {
    let rep = honeycrisp::prodos::check(img);
    if !rep.ok() || !rep.leaks.is_empty() {
        return Err(format!("{name}: the disk written doesn't check: {:?} leaks {:?}", rep.errors, rep.leaks));
    }
    let v = honeycrisp::prodos::Volume::new(img);
    fn walk(v: &honeycrisp::prodos::Volume, name: &str, dir: &Path, rel: &str) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let f = e.file_name().to_string_lossy().into_owned();
            if f.starts_with('.') || f == "__pycache__" { continue; }
            let path = if rel.is_empty() { f.clone() } else { format!("{rel}/{f}") };
            if e.path().is_dir() {
                walk(v, name, &e.path(), &path)?;
                continue;
            }
            let want = std::fs::read(e.path()).map_err(|e| e.to_string())?;
            let ent = v.lookup(&path).ok_or(format!("{name}: {path} is in CPython's folder, not on the disk"))?;
            let mut got = v.read(&ent);
            if ent.file_type == 0x04 {
                got.iter_mut().for_each(|b| if *b == b'\r' { *b = b'\n' });
            }
            if got != want {
                return Err(format!("{name}: {path} differs: CPython {:?}, disk {:?}", String::from_utf8_lossy(&want), String::from_utf8_lossy(&got)));
            }
        }
        Ok(())
    }
    walk(&v, name, host, "")
}

/// Equal, or equal but for the text of a final SyntaxError line.
fn same_output(expected: &str, got: &str) -> bool {
    if expected == got {
        return true;
    }
    fn split(s: &str) -> (&str, &str) {
        let t = s.strip_suffix('\n').unwrap_or(s);
        t.rsplit_once('\n').unwrap_or(("", t))
    }
    let ((ea, el), (ga, gl)) = (split(expected), split(got));
    ea == ga && el.starts_with("SyntaxError:") && gl.starts_with("SyntaxError:")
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
fn check(path: &Path, deviations: &str, torture: bool) -> Result<String, String> {
    let src = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lib = path.file_name().is_some_and(|n| n == "main.py");
    let name = if lib {
        format!("libs/{}", path.parent().unwrap().file_name().unwrap().to_string_lossy())
    } else {
        path.file_name().unwrap().to_string_lossy().into_owned()
    };
    let disk = if lib {
        // (T7a U5: `# disk: 3.5` puts the folder on an 800K disk, in 3.5"
        // drive 1, with no 5.25" disk: the root is the 3.5")
        let big = src.lines().any(|l| l.trim() == "# disk: 3.5");
        let blocks = if big { honeycrisp::prodos::BLOCKS_800K } else { honeycrisp::prodos::BLOCKS_140K };
        let nodes = honeycrisp::prodos::read_folder(path.parent().unwrap())?;
        Some(honeycrisp::prodos::build(&nodes, "LIBS", blocks)?)
    } else {
        None
    };
    let frames = src
        .lines()
        .find_map(|l| l.trim().strip_prefix("# frames:"))
        .map_or(DEFAULT_FRAMES, |n| n.trim().parse().expect("# frames: N"));
    let deviation: Vec<&str> = src
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("# iigs:"))
        .map(|t| t.strip_prefix(' ').unwrap_or(t))
        .collect();
    let writes = src.lines().any(|l| l.trim() == "# writes");
    let host = if lib { Some(copy_case(path.parent().unwrap())?) } else { None };
    let python = cpython_in(path, host.as_deref()).ok_or("python3 did not run")?;
    // Each run gets a fresh string-hash seed: a set of strs printed as it
    // iterates can differ between two runs, and match the IIgs by chance.
    // (A deviation is compared with its `# iigs:` lines instead.)
    if deviation.is_empty() {
        let again = if lib { copy_case(path.parent().unwrap())? } else { PathBuf::new() };
        let second = cpython_in(path, lib.then_some(again.as_path())).ok_or("python3 did not run")?;
        if lib { let _ = std::fs::remove_dir_all(&again); }
        if second != python {
            return Err(format!("{name}: nondeterministic in CPython: print it sorted"));
        }
    }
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
    let frames = if torture { frames * 20 } else { frames };
    let (got, used, img) = iigs(&src, disk.as_deref(), frames, torture, writes).map_err(|e| format!("{name}: {e}"))?;
    if let (Some(img), Some(host)) = (img.as_deref(), host.as_deref()) {
        if deviation.is_empty() {
            same_files(&name, host, img)?;
        }
    }
    if let Some(h) = host { let _ = std::fs::remove_dir_all(h); }
    let same = if deviation.is_empty() { same_output(&expected, &got) } else { got == expected };
    if !same {
        return Err(format!(
            "{name}: {}\n--- expected ---\n{expected}--- IIgs ---\n{got}",
            first_difference(&expected, &got)
        ));
    }
    Ok(format!("{name}: ok, {used} frames"))
}

#[test]
fn every_program_matches_cpython() {
    run_corpus(false);
}

/// The corpus again, collecting at every allocation with freed memory
/// poisoned: an object the collector does not see as reachable breaks
/// at once. Programs marked `# torture: skip` (too slow) sit out.
#[test]
fn every_program_survives_collection_at_every_allocation() {
    run_corpus(true);
}

fn run_corpus(torture: bool) {
    if python().is_none() {
        honeycrisp::machine::gate_missing("python3 on PATH");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let deviations = std::fs::read_to_string(dir.join("docs/threadsnake-deviations.md")).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("tests/threadsnake"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py"))
        .chain(std::fs::read_dir(dir.join("tests/threadsnake/libs")).into_iter().flatten()
            .map(|e| e.unwrap().path().join("main.py")))
        .filter(|p| !torture || !std::fs::read_to_string(p).unwrap().contains("# torture: skip"))
        // (TS_ORACLE_ONLY: only the cases whose path holds it; for a
        // unit's own run, never the gate's, which sets nothing)
        .filter(|p| std::env::var("TS_ORACLE_ONLY").map_or(true, |o| p.to_string_lossy().contains(&o)))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no tests/threadsnake/*.py");
    // A fixed pool of workers (TS_ORACLE_JOBS, default 4), not a thread
    // per program: ~500 at once took the Mac's load to 178 (mailbox #11).
    let jobs = std::env::var("TS_ORACLE_JOBS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<Result<String, String>>>> = files.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(f, &deviations, torture)))
                    .unwrap_or_else(|_| Err(format!("{}: panicked", f.display())));
                *slots[i].lock().unwrap() = Some(r);
            });
        }
    });
    let results: Vec<Result<String, String>> = slots.into_iter().map(|m| m.into_inner().unwrap().unwrap()).collect();
    let mut failed = Vec::new();
    for r in results {
        match r {
            Ok(m) => eprintln!("{m}"),
            Err(e) => failed.push(e),
        }
    }
    assert!(failed.is_empty(), "{} of {} programs differ:\n\n{}", failed.len(), files.len(), failed.join("\n\n"));
}

/// T6b-0: the two programs nearest the torture budget (98.1% and 95.9% of
/// 60,000 at T6a's close) are split into pieces of at most 70% each; the
/// budget stays where it is (Maddy, 2026-10-15).
#[test]
fn the_torture_heavy_programs_are_split() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/threadsnake");
    for gone in ["try_hard_classes", "gc_many_functions"] {
        assert!(!dir.join(format!("{gone}.py")).exists(), "{gone}.py");
        for piece in ["a", "b"] {
            assert!(dir.join(format!("{gone}_{piece}.py")).exists(), "{gone}_{piece}.py");
        }
    }
}

/// Read a 32-bit little-endian value from the emulated machine.
fn peek32(r: &mut Repl, addr: u32) -> u32 {
    (0..4).map(|i| (r.m.sys.read(addr + i) as u32) << (8 * i)).sum()
}

/// Verification 5: gc_stress.py needs many collections, and afterwards
/// the heap is as free as it was before (within 5%). run() collects
/// before it starts and records the free bytes in gc_free.
#[test]
fn gc_stress_gives_the_heap_back() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let (free, count) = (img.symbols["gc_free"], img.symbols["gc_count"]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let stress = std::fs::read_to_string(dir.join("tests/threadsnake/gc_stress.py")).unwrap();
    let mut r = Repl::boot().unwrap();
    r.load_program("").unwrap();
    r.exec("run()", 600).unwrap();
    let before = peek32(&mut r, free);
    let collections = peek32(&mut r, count);
    r.load_program(&stress).unwrap();
    let out = r.exec("run()", 60_000).unwrap();
    assert!(out.text.starts_with("100000 "), "{}", out.text);
    let during = peek32(&mut r, count) - collections;
    r.load_program("").unwrap();
    r.exec("run()", 600).unwrap();
    let after = peek32(&mut r, free);
    eprintln!("free heap before {before}, after {after}; {during} collections in {} frames", out.frames);
    assert!(during >= 3, "only {during} collections");
    assert!(after.abs_diff(before) * 20 <= before, "before {before}, after {after}");
}

/// Mailbox #71 F14, #75: 1,000 suspended generators survive collections
/// made while all of them are suspended (their frames are marked through
/// the generators, off the running chain), and give the right values on.
#[test]
fn a_thousand_suspended_generators_survive_collections() {
    let prog = "def gen(i):\n    data = [i, i + 1, str(i)]\n    total = 0\n    while True:\n        total += data[0]\n        got = yield total\n        if got is not None:\n            data = [got] * 2 + [str(got)]\n\
gens = [gen(i) for i in range(1000)]\nfor gg in gens:\n    next(gg)\n\
def gcs():\n    return peek(0x03A844) + 256 * peek(0x03A845)\n\
c0 = gcs()\nk = 0\nwhile k < 200000 and gcs() - c0 < 3:\n    junk = [str(k) + 'garbage'] * 10\n    k += 1\n\
print(gcs() - c0)\ns = 0\nfor gg in gens:\n    s += next(gg)\nprint(s)\n\
print(gens[999].send(7), gens[0].send(1), next(gens[500]), gens[3].send(None))\n";
    let mut r = Repl::boot().unwrap();
    r.load_program(prog).unwrap();
    let out = r.exec("run()", 60_000).unwrap().text;
    let lines: Vec<&str> = out.lines().collect();
    let gcs: u32 = lines[0].parse().unwrap_or_else(|_| panic!("{out}"));
    assert!(gcs >= 1, "no collection while they were suspended: {out}");
    assert_eq!(&lines[1..], ["999000", "2005 1 1500 9"], "{out}");
}

/// list.sort(key=) takes the items out of the list (mailbox #39, #40); an
/// error on the way puts them back, innermost sort first, and nothing is
/// left held: an aborted sort leaves its list as it was, and the heap too.
#[test]
fn aborted_key_sorts_put_their_lists_back() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let free = img.symbols["gc_free"];
    let mut r = Repl::boot().unwrap();
    // A key that appends, then raises: the original items, nothing appended.
    r.load_program("f = [3, 1, 2]\ndef k(x):\n    f.append(x)\n    return 1 // (x - 1)\nf.sort(key=k)\n").unwrap();
    let out = r.exec("run()", 600).unwrap();
    assert!(out.text.ends_with("ZeroDivisionError: integer division or modulo by zero\n"), "{}", out.text);
    assert_eq!(r.exec("print(f)", 100).unwrap().text, "[3, 1, 2]\n");
    // A sort inside a key that raises: both lists back.
    r.load_program("p = [3, 1, 2]\nq = [6, 5, 4]\ndef bad(x):\n    return 1 // 0\ndef outer(x):\n    q.sort(key=bad)\n    return x\np.sort(key=outer)\n").unwrap();
    r.exec("run()", 600).unwrap();
    assert_eq!(r.exec("print(p, q)", 100).unwrap().text, "[3, 1, 2] [6, 5, 4]\n");
    // Ctrl-C during the key calls.
    r.load_program("s = [3, 1, 2]\ndef slow(x):\n    i = 0\n    while i < 100000:\n        i += 1\n    return x\ns.sort(key=slow)\n").unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(30);
    r.press(3);
    r.frames(5);
    assert_eq!(r.exec("print(s, len(s))", 400).unwrap().text, "KeyboardInterrupt\n>>> [3, 1, 2] 3\n");
    // Twenty aborted sorts leave the heap as it was (within 5%).
    r.load_program("").unwrap();
    r.exec("run()", 600).unwrap();
    let before = peek32(&mut r, free);
    for _ in 0..20 {
        r.load_program("g = list(range(300))\ndef k(x):\n    g.append(x)\n    if x == 299:\n        return 1 // 0\n    return x\ng.sort(key=k)\n").unwrap();
        r.exec("run()", 2000).unwrap();
    }
    r.load_program("").unwrap();
    r.exec("run()", 600).unwrap();
    let after = peek32(&mut r, free);
    assert!(after as f64 >= before as f64 * 0.95, "free heap before {before}, after {after}");
}

/// Leaving a program without an error (monitor(), then Y) inside a key
/// puts the list back at the prompt, and a later error never writes the
/// old items into it (mailbox #42).
#[test]
fn leaving_mid_sort_puts_the_list_back_once() {
    let mut r = Repl::boot().unwrap();
    r.load_program("lst = [3, 1, 2]\ndef k(x):\n    monitor()\n    return x\nlst.sort(key=k)\n").unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(60);
    for c in b"Y\r" {
        r.press(*c);
    }
    r.frames(60);
    // (the prompt Y brought back is in this reply too)
    assert_eq!(r.exec("print(lst)", 200).unwrap().text, ">>> [3, 1, 2]\n");
    r.exec("lst.append(5)", 200).unwrap();
    let out = r.exec("1 // 0", 200).unwrap();
    assert!(out.text.contains("ZeroDivisionError"), "{}", out.text);
    assert_eq!(r.exec("print(lst)", 200).unwrap().text, "[3, 1, 2, 5]\n");
}

/// U3: Ctrl-C raises a KeyboardInterrupt like any other: an except clause
/// catches it and the program goes on; uncaught, every finally on the
/// way runs once, then >>>.
#[test]
fn ctrl_c_is_caught_and_runs_every_finally_once() {
    let mut r = Repl::boot().unwrap();
    let press = |r: &mut Repl| {
        for c in b"run()\r" {
            r.press(*c);
        }
        r.frames(30);
        r.press(3);
        r.frames(10);
    };
    r.load_program("try:\n    while True:\n        pass\nexcept KeyboardInterrupt:\n    print('caught')\nprint('after')\n").unwrap();
    press(&mut r);
    assert_eq!(r.exec("print(1)", 400).unwrap().text, "caught\nafter\n>>> 1\n");
    r.load_program("log = []\ndef f():\n    try:\n        while True:\n            pass\n    finally:\n        log.append('f')\ntry:\n    f()\nfinally:\n    log.append('module')\n").unwrap();
    press(&mut r);
    assert_eq!(r.exec("print(log)", 400).unwrap().text, "KeyboardInterrupt\n>>> ['f', 'module']\n");
}

/// U3 (#14's precondition): run() inside a program, and monitor()'s Y
/// back to >>>, leave by a silent exit through the unwinder, so every
/// finally on the way runs, once; then the program, or >>>.
#[test]
fn run_and_monitors_y_run_every_finally_once() {
    let mut r = Repl::boot().unwrap();
    r.load_program("if peek(0x0300) == 0:\n    poke(0x0300, 1)\n    try:\n        run()\n    finally:\n        print('finally')\nelse:\n    print('second run')\n").unwrap();
    r.exec("poke(0x0300, 0)", 200).unwrap();
    assert_eq!(r.exec("run()", 600).unwrap().text, "finally\nsecond run\n");
    r.load_program("log = []\ndef f():\n    try:\n        monitor()\n    finally:\n        log.append(1)\nf()\n").unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(60);
    for c in b"Y\r" {
        r.press(*c);
    }
    r.frames(60);
    assert_eq!(r.exec("print(log)", 200).unwrap().text, ">>> [1]\n");
}

/// T3 acceptance: the native stack is flat across a 500-deep chain of
/// raises, each caught and raised anew a frame up: the lowest native S
/// sampled at each frame's end is the 5-deep chain's.
#[test]
fn a_500_deep_raise_and_catch_chain_leaves_the_native_stack_flat() {
    let lowest = |n: u32| {
        let mut r = Repl::boot().unwrap();
        r.load_program(&format!("def f(n):\n    try:\n        if n == 0:\n            raise ValueError(0)\n        f(n - 1)\n    except ValueError as e:\n        raise ValueError(e.args[0] + 1)\ntry:\n    f({n})\nexcept ValueError as e:\n    print(e)\n")).unwrap();
        r.sync();
        for c in b"run()\r" {
            r.press(*c);
        }
        let mut low = 0xFFFFu16;
        for _ in 0..3000 {
            r.m.run_frame();
            if !r.m.cpu.e && r.m.cpu.s >= 0x0900 {
                low = low.min(r.m.cpu.s);
            }
            if String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with(&format!("{}\n>>> ", n + 1)) {
                break;
            }
        }
        let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
        assert!(tx.ends_with(&format!("{}\n>>> ", n + 1)), "{n} deep: {tx:?}");
        low
    };
    let (five, deep) = (lowest(5), lowest(500));
    assert!(deep + 16 >= five, "lowest S: {five:04X} 5 deep, {deep:04X} 500 deep");
}

/// T4 U9: the REPL's echo runs __repr__ (an instance's, or one inside a
/// container, through the prelude's <echo>), and checks it gives a str.
#[test]
fn the_echo_runs_an_instances_repr() {
    let mut r = Repl::boot().unwrap();
    r.load_program("class A:\n    def __repr__(self):\n        return 'A'\nclass B:\n    def __repr__(self):\n        return 5\n").unwrap();
    r.exec("run()", 600).unwrap();
    for (line, want) in [("A()", "A\n"), ("[A(), (A(),)]", "[A, (A,)]\n"), ("None", ""), ("x = A()", ""), ("x", "A\n"), ("'s'", "'s'\n")] {
        assert_eq!(r.exec(line, 300).unwrap().text, want, "{line}");
    }
    let out = r.exec("B()", 300).unwrap().text;
    assert!(out.ends_with("TypeError: __repr__ returned non-string (type int)\n"), "{out:?}");
    assert_eq!(r.exec("A()", 300).unwrap().text, "A\n", "after the error");
}

/// T4 U9 (#8.3, a pinned deviation): print builds all it prints in the
/// capture; one that fills is written out, so a print longer than the
/// capture still shows whole, and from there an instance that needs a
/// frame is the SystemError (CPython prints it).
#[test]
fn print_writes_out_a_full_capture_then_cant_restart() {
    let mut r = Repl::boot().unwrap();
    r.load_program("class A:\n    def __repr__(self):\n        return 'A'\nprint('x' * 40000, 'y' * 40000)\ntry:\n    print('z' * 40000, 'z' * 40000, [A()])\nexcept SystemError as e:\n    print(e)\nprint([A()], 'z' * 30000, [A()])\n").unwrap();
    let out = r.exec("run()", 200_000).unwrap().text;
    let want0 = format!("{} {}\n", "x".repeat(40000), "y".repeat(40000));
    assert!(out.starts_with(&want0), "the first print, whole");
    let rest = &out[want0.len()..];
    // (all that came before the argument that failed: both z strs and
    // their separators, as CPython had written them when it failed)
    let z = rest.chars().take_while(|&c| c == 'z' || c == ' ').count();
    assert_eq!(z, 80002, "what was written before [A()] ({:?})", &rest[..rest.len().min(80)]);
    let rest = &rest[z..];
    assert!(rest.starts_with("a Python frame is needed outside a restartable operation\n"), "{:?}", &rest[..rest.len().min(80)]);
    let last = &rest["a Python frame is needed outside a restartable operation\n".len()..];
    assert_eq!(last, format!("[A] {} [A]\n", "z".repeat(30000)), "a print the capture holds: redirected whole");
}

/// T4 U6c/U7 (#29.1, #34.1): which writes to a class's namespace bump
/// cl_epoch (every class's CL_HASP and CL_DMASK then stale): a dunder's
/// key, or a descriptor going in or out; a plain value's never does.
#[test]
fn only_writes_that_can_change_a_cached_answer_bump_the_epoch() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let epoch = img.symbols["cl_epoch"];
    let mut r = Repl::boot().unwrap();
    r.load_program("class C:\n    n = 0\ndef f(self, o):\n    return o\ndef g(self):\n    return 1\n").unwrap();
    r.exec("run()", 600).unwrap();
    let mut last = peek32(&mut r, epoch) & 0xFFFF;
    for (stmt, bumps) in [
        ("C.n += 1", false),
        ("C.n = 'x'", false),
        ("C.m = f", false),
        ("del C.m", false),
        ("setattr(C, 'k', 3)", false),
        ("C.__add__ = f", true),
        ("C.__add__ = f", true),
        ("setattr(C, '__radd__', f)", true),
        ("del C.__add__", true),
        ("C.p = property(g)", true),
        ("C.p = 5", true),
        ("C.p = property(g)", true),
        ("del C.p", true),
        ("C.s = staticmethod(f)", true),
        ("delattr(C, 's')", true),
    ] {
        let out = r.exec(stmt, 300).unwrap();
        assert_eq!(out.text, "", "{stmt}");
        let now = peek32(&mut r, epoch) & 0xFFFF;
        assert_eq!(now != last, bumps, "{stmt}: epoch {last} -> {now}");
        last = now;
    }
}

/// T4 U7 (mailbox #1, the Verification row): a dunder costs one Python
/// frame and no native stack, as a call does, so a 500-deep chain of
/// `__add__` (each one's `+` pushing the next's frame) leaves the native
/// stack as low as a 5-deep one.
#[test]
fn a_500_deep_add_chain_leaves_the_native_stack_flat() {
    let lowest = |n: u32| {
        let mut r = Repl::boot().unwrap();
        r.load_program(&format!("class N:\n    def __init__(self, k):\n        self.k = k\n    def __add__(self, o):\n        if self.k == 0:\n            return o\n        return N(self.k - 1) + (o + 1)\nprint(N({n}) + 1)\n")).unwrap();
        r.sync();
        for c in b"run()\r" {
            r.press(*c);
        }
        // (S at every instruction, not once a frame: a longer run would
        // catch more of the native stack's passing dips.)
        let mut low = 0xFFFFu16;
        for _ in 0..3000 {
            r.m.sys.frame_done = false;
            while !r.m.sys.frame_done {
                r.m.cpu.step(&mut r.m.sys);
                if !r.m.cpu.e && r.m.cpu.s >= 0x0900 {
                    low = low.min(r.m.cpu.s);
                }
            }
            if String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with(&format!("{}\n>>> ", n + 1)) {
                break;
            }
        }
        let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
        assert!(tx.ends_with(&format!("{}\n>>> ", n + 1)), "{n} deep: {tx:?}");
        low
    };
    let (five, deep) = (lowest(5), lowest(500));
    assert!(deep + 16 >= five, "lowest S: {five:04X} 5 deep, {deep:04X} 500 deep");
}

/// A SyntaxError's text is compared by type only in the corpus, so the
/// ones whose words matter (mailbox #40) are pinned here, word for word,
/// as CPython 3.13 prints them.
#[test]
fn some_syntax_errors_word_for_word() {
    for (src, line) in [
        ("def f(a):\n    def g(a):\n        nonlocal a\n", "SyntaxError: name 'a' is parameter and nonlocal"),
        ("def f(a, *, b):\n    nonlocal b\n", "SyntaxError: name 'b' is parameter and nonlocal"),
        ("def f(*a, **k):\n    nonlocal k\n", "SyntaxError: name 'k' is parameter and nonlocal"),
        ("def f():\n    y = 2\n    nonlocal y\n", "SyntaxError: name 'y' is assigned to before nonlocal declaration"),
        ("x = 1\nnonlocal x\n", "SyntaxError: name 'x' is assigned to before nonlocal declaration"),
        ("nonlocal x\n", "SyntaxError: nonlocal declaration not allowed at module level"),
        // mailbox #80: yield in a comprehension, by its kind; a genexp too
        ("def f():\n    return ((yield x) for x in range(3))\n", "SyntaxError: 'yield' inside generator expression"),
        ("def f():\n    return {(yield x) for x in range(3)}\n", "SyntaxError: 'yield' inside set comprehension"),
        ("def f():\n    return {x: (yield x) for x in range(3)}\n", "SyntaxError: 'yield' inside dict comprehension"),
        ("def f():\n    return [x for x in range(3) if (yield x)]\n", "SyntaxError: 'yield' inside list comprehension"),
        ("def f():\n    return ((yield) for x in range(3) for y in (yield))\n", "SyntaxError: 'yield' inside generator expression"),
        // T4 U2: a class body is no function
        ("class C:\npass\n", "IndentationError: expected an indented block after class definition on line 1"),
        ("class C:\n    return 1\n", "SyntaxError: 'return' outside function"),
        ("class C:\n    yield 1\n", "SyntaxError: 'yield' outside function"),
    ] {
        let (got, _, _) = iigs(src, None, 300, false, false).unwrap();
        assert_eq!(got, format!("{line}\n"), "{src:?}");
    }
}

/// T3 U1b: each code object carries a line table (CO_LINES: entries,
/// first line, then per entry the bytecode offset's step and the line's,
/// signed), so the line a frame stands at can be found: here, frames
/// stopped in monitor(), the running one at vm_ip, the rest at their
/// saved FR_IP (a return address: the call's last byte).
#[test]
fn every_frame_knows_its_line() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let sym = |s: &str| img.symbols[s];
    let dp = sym("ts_dp");
    let mut r = Repl::boot().unwrap();
    let prog = "def f(x):\n    y = x + 1\n    monitor()\n    return y\n\ndef g():\n    z = 0\n\n\n    return f(\n        z)\n\ng()\n";
    r.load_program(prog).unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(60);
    let rd16 = |r: &mut Repl, a: u32| -> u32 { r.m.sys.read(a) as u32 | (r.m.sys.read(a + 1) as u32) << 8 };
    let line_at = |r: &mut Repl, code: u32, off: u32| -> u32 {
        let t = code + rd16(r, code + sym("CO_LINES"));
        let (n, mut line) = (rd16(r, t), rd16(r, t + 2));
        let mut at = 0;
        for i in 0..n {
            let e = rd16(r, t + 4 + 2 * i);
            if at + (e & 0xFF) > off {
                break;
            }
            at += e & 0xFF;
            line = (line as i32 + (e >> 8) as u8 as i8 as i32) as u32;
        }
        line
    };
    let mut fp = peek32(&mut r, dp + sym("vm_fp"));
    let ip = peek32(&mut r, dp + sym("vm_ip"));
    let mut lines = Vec::new();
    let mut first = true;
    while fp != 0 {
        let code = peek32(&mut r, fp + sym("FR_CODE"));
        let off = if first { ip - code - rd16(&mut r, code + sym("CO_BC")) } else { rd16(&mut r, fp + sym("FR_IP")) - rd16(&mut r, code + sym("CO_BC")) - 1 };
        lines.push(line_at(&mut r, code, off));
        first = false;
        fp = peek32(&mut r, fp + sym("FR_PREV"));
    }
    // (U3: run() leaves the >>> line that called it first, by a silent
    // exit, so the program's frame is the base)
    assert_eq!(lines, [3, 10, 13], "f, g, <module>");
}

/// Mailbox #26: line numbers are per statement (a pinned deviation): a
/// call inside a display spanning lines reports the statement's first
/// line, where CPython reports the call's.
#[test]
fn a_frame_line_is_its_statements_first() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let sym = |s: &str| img.symbols[s];
    let mut r = Repl::boot().unwrap();
    r.load_program("x = 0\ny = [\n    1,\n    monitor(),\n]\n").unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(60);
    let rd16 = |r: &mut Repl, a: u32| -> u32 { r.m.sys.read(a) as u32 | (r.m.sys.read(a + 1) as u32) << 8 };
    let fp = peek32(&mut r, sym("ts_dp") + sym("vm_fp"));
    let code = peek32(&mut r, fp + sym("FR_CODE"));
    let off = peek32(&mut r, sym("ts_dp") + sym("vm_ip")) - code - rd16(&mut r, code + sym("CO_BC"));
    let t = code + rd16(&mut r, code + sym("CO_LINES"));
    let (n, mut line) = (rd16(&mut r, t), rd16(&mut r, t + 2));
    let mut at = 0;
    for i in 0..n {
        let e = rd16(&mut r, t + 4 + 2 * i);
        if at + (e & 0xFF) > off {
            break;
        }
        at += e & 0xFF;
        line = (line as i32 + (e >> 8) as u8 as i8 as i32) as u32;
    }
    assert_eq!(line, 2, "the statement's first line (CPython: 4)");
}

/// T3 U2: an uncaught error raised while another was handled (or with
/// `raise ... from`) prints its own line alone; CPython's chain of
/// "During handling..." is a pinned deviation (docs/threadsnake-
/// deviations.md), which the oracle can't see (it compares the last line).
#[test]
fn a_chained_error_prints_one_line() {
    for (src, line) in [
        ("try:\n    1 // 0\nexcept ZeroDivisionError:\n    raise ValueError('later')\n", "ValueError: later\n"),
        ("try:\n    [][1]\nexcept IndexError as e:\n    raise KeyError('k') from e\n", "KeyError: 'k'\n"),
        ("try:\n    1 // 0\nfinally:\n    print('ran')\n", "ran\nZeroDivisionError: integer division or modulo by zero\n"),
    ] {
        let (got, _, _) = iigs(src, None, 300, false, false).unwrap();
        assert_eq!(got, line, "{src:?}");
    }
}

/// Mailbox #20: an exception's traceback (EX_TB: (frame, line, rest),
/// the latest first) records each frame as the exception ARRIVES in it,
/// at the raise or at the call it went through; a re-raise (a finally's
/// end) adds nothing, so a frame a finally ran in keeps the raise's line.
#[test]
fn a_traceback_keeps_the_lines_where_the_exception_arrived() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let sym = |s: &str| img.symbols[s];
    let mut r = Repl::boot().unwrap();
    let prog = "def f():\n    try:\n        1 // 0\n    finally:\n        x = 1\n        y = 2\nerr = None\ntry:\n    f()\nexcept ZeroDivisionError as e:\n    err = e\nprint(id(err))\n";
    r.load_program(prog).unwrap();
    let out = r.exec("run()", 600).unwrap().text;
    let mut tb = peek32(&mut r, out.trim().parse::<u32>().unwrap_or_else(|_| panic!("{out}")) + sym("EX_TB"));
    let mut lines = Vec::new();
    while tb >> 16 >= 5 {
        lines.push(peek32(&mut r, tb + 12) >> 1);
        tb = peek32(&mut r, tb + 16);
    }
    assert_eq!(lines, [9, 3], "<module> at the call, f at the raise (not its finally's lines)");
}

/// Mailbox #20: an exception table entry's parent comes after it in the
/// table (an outer try's entries follow its inner ones'), so no entry is
/// its own ancestor, even where two regions have the same span (empty
/// bodies: `pass` compiles to nothing).
#[test]
fn exception_table_parents_come_later() {
    let mut r = Repl::boot().unwrap();
    let prog = "src = 'try:\\n    try:\\n        pass\\n    except KeyError:\\n        pass\\nexcept ValueError:\\n    pass\\n'\nprint(id(compile(src, 'x', 'exec')))\n";
    r.load_program(prog).unwrap();
    let out = r.exec("run()", 600).unwrap().text;
    let code = out.trim().parse::<u32>().unwrap_or_else(|_| panic!("{out}"));
    let rd16 = |r: &mut Repl, a: u32| r.m.sys.read(a) as u32 | (r.m.sys.read(a + 1) as u32) << 8;
    let t = code + rd16(&mut r, code + 26);
    let n = rd16(&mut r, t);
    assert!(n >= 4, "{n} entries");
    for i in 0..n {
        let parent = rd16(&mut r, t + 2 + 10 * i + 8);
        assert!(parent == 0xFFFF || parent > i, "entry {i}'s parent {parent}");
    }
}

/// Mailbox #29: prelude frames (<sort>, <via>, ...) are hidden from a
/// traceback, as from P6's frames: a raise in a sorted() key records the
/// key and the call to sorted(), CPython's [5, 2].
#[test]
fn a_traceback_skips_prelude_frames() {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let mut r = Repl::boot().unwrap();
    let prog = "def k(x):\n    return 1 // x\nerr = None\ntry:\n    sorted([1, 0], key=k)\nexcept ZeroDivisionError as e:\n    err = e\nprint(id(err))\n";
    r.load_program(prog).unwrap();
    let out = r.exec("run()", 600).unwrap().text;
    let mut tb = peek32(&mut r, out.trim().parse::<u32>().unwrap_or_else(|_| panic!("{out}")) + img.symbols["EX_TB"]);
    let mut lines = Vec::new();
    while tb >> 16 >= 5 {
        lines.push(peek32(&mut r, tb + 12) >> 1);
        tb = peek32(&mut r, tb + 16);
    }
    assert_eq!(lines, [5, 2]);
}

/// Mailbox #29: compiling stays linear with many try statements (the
/// region-bound check scans each unit's bytecode once, not per region):
/// 300 take about twice what 150 take.
#[test]
fn many_try_statements_compile_in_linear_time() {
    let frames = |n: usize| {
        let mut r = Repl::boot().unwrap();
        let body = "try:\n    x = f(1)\nexcept KeyError as e:\n    y = 2\nfinally:\n    z = 3\n";
        r.load_program(&format!("def f(a):\n    return a\n{}", body.repeat(n))).unwrap();
        r.exec("run()", 20000).unwrap().frames as f64
    };
    let (a, b) = (frames(150), frames(300));
    eprintln!("150 trys: {a} frames, 300: {b}");
    assert!(b / a < 2.2, "150 trys: {a} frames, 300: {b}");
}

/// T6a U5 (#5.2): a disk read never hangs and always ends with the motor
/// off. With no disk, open() is FileNotFoundError (nothing is there);
/// with every sector of track 0 (the volume directory) unreadable, it is
/// OSError: [Errno 5]; and after each, a loop runs as fast as on a
/// machine that never touched the drive (the motor-detect slowdown would
/// hold it at 1 MHz).
#[test]
fn a_failed_disk_read_ends_with_the_motor_off() {
    const LOOP: &str = "i = 0\nwhile i < 10000:\n    i = i + 1\nprint(i)\n";
    let base = {
        let mut r = Repl::boot().unwrap();
        r.load_program(LOOP).unwrap();
        r.exec("run()", 2000).unwrap().frames
    };
    // No disk.
    let mut r = Repl::boot().unwrap();
    let out = r.exec("open('data.txt')", 2000).unwrap();
    assert_eq!(out.text, "FileNotFoundError: [Errno 2] No such file or directory: 'data.txt'\n");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off after the failed read");
    r.load_program(LOOP).unwrap();
    let after = r.exec("run()", 2000).unwrap();
    assert_eq!(after.text, "10000\n");
    assert!(after.frames <= base + 1, "the loop after a failed read: {} frames, {base} before", after.frames);
    // Track 0's data fields corrupted: every checksum fails.
    let nodes = vec![honeycrisp::prodos::Node::File("data.txt".into(), b"hello\n".to_vec())];
    let img = honeycrisp::prodos::build(&nodes, "BAD", honeycrisp::prodos::BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let tr = &mut r.m.sys.iwm.disks[0].as_mut().unwrap().tracks[0];
    let mut hits = 0;
    for i in 0..tr.len() - 60 {
        if tr[i] == 0xD5 && tr[i + 1] == 0xAA && tr[i + 2] == 0xAD {
            tr[i + 3 + 40] = if tr[i + 3 + 40] == 0x96 { 0x97 } else { 0x96 };
            hits += 1;
        }
    }
    assert_eq!(hits, 16, "every sector of track 0");
    r.m.sys.write(0x00_6A10, 0); // (the head known, as on a warm start: the block's own cost)
    // (open()'s class compiled first, off the disk: open(5) is a TypeError
    // before any block is read. Its compile isn't the disk's cost: T7b U8
    // made the class longer, 269 frames with it in.)
    r.exec("open(5)", 400).unwrap();
    let out = r.exec("open('data.txt')", 4000).unwrap();
    assert_eq!(out.text, "OSError: [Errno 5] Input/output error\n");
    // U5b (#20.4), #23: a block gives up within its one budget
    // (PD_FIELDS address fields, PD_TRIES checksums: 246 frames, a good
    // disk's open() of two blocks 73; it was 32 tries a sector at U5).
    assert!(out.frames <= 260, "a block of bad checksums: open() {} frames", out.frames);
    assert_eq!(r.m.sys.iwm.nibbles_written, 0, "(its tracks are damaged on purpose: no image to compare)");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off after the failed read");
    r.load_program(LOOP).unwrap();
    let after = r.exec("run()", 2000).unwrap();
    assert!(after.frames <= base + 1, "the loop after a failed read: {} frames, {base} before", after.frames);
    // And a good read, the same.
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert_eq!(r.exec("print(open('data.txt').read())", 2000).unwrap().text, "hello\n\n");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off after the read");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    r.load_program(LOOP).unwrap();
    let after = r.exec("run()", 2000).unwrap();
    assert!(after.frames <= base + 1, "the loop after a read: {} frames, {base} before", after.frames);
}

/// T6a U3c: run() makes a new __main__, which may take the old one's
/// freed address; a name line found in the old one (name, dict, epoch)
/// must not answer for the new (md_new moves the epoch). And a global
/// the old program bound is gone.
#[test]
fn run_starts_with_no_old_globals() {
    let mut r = Repl::boot().unwrap();
    for _ in 0..3 {
        r.load_program("k = 1\ndef f():\n    return k\nprint(f(), k)\n").unwrap();
        assert_eq!(r.exec("run()", 600).unwrap().text, "1 1\n");
        r.load_program("def f():\n    return k\nprint(f())\n").unwrap();
        assert_eq!(r.exec("run()", 600).unwrap().text, "NameError: name 'k' is not defined\n");
    }
}

/// The volume's (or a folder's, by its key block) name map: its entry's
/// byte offset in that directory's key block.
fn map_entry(img: &[u8], dir: usize) -> usize {
    (1..13).map(|s| dir * 512 + 4 + 39 * s)
        .find(|&e| img[e] >> 4 != 0 && img[e + 1..e + 1 + (img[e] & 15) as usize] == *b"PYNAMES")
        .expect("a name map")
}

/// The volume's name map's text replaced (a seedling: 512 bytes at most).
fn set_map(img: &mut [u8], text: &[u8]) {
    let e = map_entry(img, 2);
    let key = img[e + 0x11] as usize | (img[e + 0x12] as usize) << 8;
    img[key * 512..key * 512 + 512].fill(0);
    img[key * 512..key * 512 + text.len()].copy_from_slice(text);
    img[e + 0x15..e + 0x18].copy_from_slice(&(text.len() as u32).to_le_bytes()[..3]);
}

/// What `open(path).read()` prints on a fresh machine with `img` in the
/// drive; the motor is off after it.
fn read_on(img: &[u8], path: &str, budget: u64) -> String {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(img).unwrap();
    let out = r.exec(&format!("print(open({path:?}).read(), end='')"), budget).unwrap().text;
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off after open({path:?}): {out}");
    assert_eq!(r.disks_unchanged(), Ok(()), "nothing written by open({path:?})");
    out
}

fn fnf(path: &str) -> String {
    format!("FileNotFoundError: [Errno 2] No such file or directory: '{path}'\n")
}

/// T6a U5b (#18.1, #19.1): the name map's first line is its version,
/// `THREADSNAKE NAMES 1` and a CR, exactly, and never a pair. A map with
/// another (a later version), or none, is no map: the directory is read
/// by the default spelling, as docs/threadsnake-disks.md promises. The
/// ROM and the host's reader (the oracle) agree.
#[test]
fn a_name_map_is_read_only_under_its_version_line() {
    use honeycrisp::prodos::{build, Node, Volume, BLOCKS_140K};
    let img = build(&[Node::File("x_y.txt".into(), b"hi\n".to_vec())], "VER", BLOCKS_140K).unwrap();
    assert!(Volume::new(&img).index(2).is_some());
    assert_eq!(read_on(&img, "x_y.txt", 3000), "hi\n");
    assert_eq!(read_on(&img, "X.Y.TXT", 3000), fnf("X.Y.TXT"), "the map alone decides");
    assert_eq!(read_on(&img, "THREADSNAKE", 3000), fnf("THREADSNAKE"), "the version line is no pair");
    for text in [&b"THREADSNAKE NAMES 2\rx_y.txt Q.TXT\r"[..], b"x_y.txt Q.TXT\r", b"THREADSNAKE NAMES 1", b"THREADSNAKE NAMES 10\rx_y.txt Q.TXT\r"] {
        let mut img = img.clone();
        set_map(&mut img, text);
        let shown = String::from_utf8_lossy(text);
        assert!(Volume::new(&img).index(2).is_none(), "the oracle: no map under {shown:?}");
        assert_eq!(read_on(&img, "x_y.txt", 3000), "hi\n", "{shown:?}");
        assert_eq!(read_on(&img, "X.Y.TXT", 3000), "hi\n", "{shown:?}: the default spelling");
    }
}

/// T6a U5b (#18.3, #20.3): a name map over the ROM's 8 KB is never "not
/// found": open() raises OSError naming the folder whose map it is.
#[test]
fn a_name_map_over_8_kb_is_an_oserror_naming_its_folder() {
    use honeycrisp::prodos::{build, Node, Volume, BLOCKS_140K};
    let nodes = vec![Node::Dir("sub".into(), vec![Node::File("a.txt".into(), b"a\n".to_vec())])];
    let img = build(&nodes, "BIG", BLOCKS_140K).unwrap();
    let sub = Volume::new(&img).lookup("sub").unwrap().key;
    let big = |img: &mut Vec<u8>, dir: usize| {
        let e = map_entry(img, dir);
        img[e + 0x15..e + 0x18].copy_from_slice(&8193u32.to_le_bytes()[..3]);
    };
    let mut at_sub = img.clone();
    big(&mut at_sub, sub);
    assert_eq!(read_on(&at_sub, "sub/a.txt", 3000), "OSError: the name map of folder 'sub' is over 8 KB\n");
    assert_eq!(read_on(&at_sub, "/sub/a.txt", 3000), "OSError: the name map of folder '/sub' is over 8 KB\n");
    let mut at_root = img.clone();
    big(&mut at_root, 2);
    assert_eq!(read_on(&at_root, "sub/a.txt", 3000), "OSError: the name map of folder '/' is over 8 KB\n");
    // 8 KB itself is a map (of zeros: no pairs, so not found).
    let mut at_max = img.clone();
    let e = map_entry(&at_max, sub);
    at_max[e + 0x15..e + 0x18].copy_from_slice(&8192u32.to_le_bytes()[..3]);
    assert_ne!(read_on(&at_max, "sub/a.txt", 3000), "OSError: the name map of folder 'sub' is over 8 KB\n");
}

/// T6a U5b (#19v, reviewer #19): a disk's own pointers are input. A
/// directory whose chain of blocks loops, walked whole (no map, or a map
/// line for a file that isn't there), ends in OSError [Errno 5] after
/// PD_DIRMAX blocks, the motor off; and the rest of the volume header's
/// and an entry's fields can't make a read hang or overrun: a key block of
/// 0 or past the volume, or a seedling's eof past its one block, is EIO.
#[test]
fn a_corrupt_directory_or_entry_ends_in_eio() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    const EIO: &str = "OSError: [Errno 5] Input/output error\n";
    let img = build(&[Node::File("x_y.txt".into(), b"hi\n".to_vec())], "CYC", BLOCKS_140K).unwrap();
    let cycle = |img: &mut Vec<u8>| img[5 * 512 + 2] = 2; // block 5's next: block 2
    // No map: the walk reads the whole chain.
    let mut hand = img.clone();
    let e = map_entry(&hand, 2);
    hand[e] = 0;
    cycle(&mut hand);
    assert_eq!(read_on(&hand, "nope.txt", 3000), EIO);
    assert_eq!(read_on(&hand, "x_y.txt", 3000), EIO, "the walk for a map meets the loop first");
    // A map line for a file that isn't there.
    let mut ghost = img.clone();
    set_map(&mut ghost, b"THREADSNAKE NAMES 1\rx_y.txt X.Y.TXT\rghost.txt GHOST.TXT\r");
    cycle(&mut ghost);
    assert_eq!(read_on(&ghost, "ghost.txt", 3000), EIO);
    // The header's counts aren't trusted (the ROM walks 13 entries of 39
    // bytes a block, as ProDOS 8 does): entry length, entries per block,
    // file count.
    for (off, v) in [(0x1F, 0u8), (0x1F, 0xFF), (0x20, 0), (0x20, 0xFF), (0x21, 0xFF), (0x22, 0xFF)] {
        let mut f = img.clone();
        f[2 * 512 + 4 + off] = v;
        assert_eq!(read_on(&f, "x_y.txt", 3000), "hi\n", "header byte {off:#x} = {v:#x}");
    }
    // The file's entry: its key block 0 or past the volume, its eof past
    // its one block.
    let file = (1..13).map(|s| 2 * 512 + 4 + 39 * s).find(|&e| img[e + 1..e + 8] == *b"X.Y.TXT").unwrap();
    for (off, bytes) in [(0x11, &[0u8, 0][..]), (0x11, &[0x00, 0x02][..]), (0x15, &[0x01, 0x02, 0][..])] {
        let mut f = img.clone();
        f[file + off..file + off + bytes.len()].copy_from_slice(bytes);
        assert_eq!(read_on(&f, "x_y.txt", 3000), EIO, "entry byte {off:#x} = {bytes:?}");
    }
}

/// The frames, counted from when `line` has been typed, in which the
/// drive (`on`) first and last runs before the prompt comes back: where
/// a read's disk work is (trackread: since a track a turn, a read is
/// much shorter than its statement, so a stop meant for mid-read aims at
/// the middle of this).
fn motor_window(r: &mut Repl, line: &str, on: impl Fn(&Repl) -> bool) -> (u64, u64) {
    let at = r.m.sys.scc.b.tx.len();
    r.type_line(line);
    let (mut first, mut last) = (None, 0);
    for f in 0..6000u64 {
        if on(r) {
            first.get_or_insert(f);
            last = f;
        }
        if r.m.sys.scc.b.tx.len() > at && r.m.sys.scc.b.tx.ends_with(honeycrisp::threadsnake::PROMPT) {
            break;
        }
        r.m.run_frame();
    }
    r.sync();
    (first.expect("the drive ran"), last)
}

/// T6a U5b (#21): a long read is breakable. Ctrl-C typed mid-read stops
/// it within a block (the read polls before each), KeyboardInterrupt,
/// with the motor off. (trackread: typed in the middle of the frames the
/// motor ran in when the same read ran whole.)
#[test]
fn ctrl_c_stops_a_long_read_within_a_block() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let text: Vec<u8> = (0..30_000).map(|i| if i % 50 == 49 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    let img = build(&[Node::File("big.txt".into(), text)], "LONG", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    r.exec("t = open('big.txt').read(); t = None", 3000).unwrap(); // (the cold start's recal)
    let (on, off) = motor_window(&mut r, "t = open('big.txt').read()", |r| r.m.sys.iwm.motor_on());
    assert!(off - on > 60, "a 59-block read: the motor on from {on} to {off}");
    r.exec("t = None", 100).unwrap();
    r.type_line("t = open('big.txt').read()");
    r.frames((on + off) / 2);
    assert!(r.m.sys.iwm.motor_on(), "mid-read");
    r.sync();
    let at = r.m.sys.scc.b.tx.len();
    r.press(3);
    let mut n = 0;
    while !(r.m.sys.scc.b.tx.len() > at && r.m.sys.scc.b.tx.ends_with(honeycrisp::threadsnake::PROMPT)) && n < 60 {
        r.frames(1);
        n += 1;
    }
    assert!(n <= 25, "stopped within a block: {n} frames");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    assert_eq!(r.exec("print(t)", 60).unwrap().text, "KeyboardInterrupt\n>>> None\n");
}

/// T6a U8b (reviewer #31, lead #33c): an import tries NAME/__init__.py
/// and then NAME.py in one disk session (<findsrc>): the motor stays on
/// between them and the folder's name map is read once. `import m` of a
/// one-line module took 207 frames at U9 (136 at U7, before the package
/// came first), 159 since; `import pk` 156 both.
#[test]
fn an_import_tries_both_names_in_one_disk_session() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let nodes = vec![Node::File("m.py".into(), b"X = 1\n".to_vec()),
        Node::Dir("pk".into(), vec![Node::File("__init__.py".into(), b"Y = 2\n".to_vec())])];
    let img = build(&nodes, "T", BLOCKS_140K).unwrap();
    let frames = |line: &str| {
        let mut r = Repl::boot().unwrap();
        r.insert_disk(&img).unwrap();
        r.m.sys.write(0x00_6A10, 0); // (the head known, as on a warm start: a cold one adds a recal)
        let o = r.exec(line, 3000).unwrap();
        assert_eq!(o.text, "", "{line}");
        assert!(!r.m.sys.iwm.motor_on(), "the motor is off after {line}");
        assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
        o.frames
    };
    let (m, pk) = (frames("import m"), frames("import pk"));
    eprintln!("import m: {m} frames, import pk: {pk}");
    assert!(m <= 175, "import m: {m} frames");
    assert!(pk <= 172, "import pk: {pk} frames");
}

/// T6a U8c (lead #33a): a leading '/' is the root of the disk in slot 6,
/// and a volume's name is never part of a path, for import and open()
/// alike, so a folder may share the volume's name (the tool names the
/// volume after the folder it was made from).
#[test]
fn a_leading_slash_is_the_disks_root_and_never_its_volume() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let nodes = vec![Node::File("data.txt".into(), b"root\n".to_vec()),
        Node::Dir("pkg".into(), vec![Node::File("__init__.py".into(), b"".to_vec()),
            Node::File("mod.py".into(), b"X = 'pkg.mod'\n".to_vec()), Node::File("data.txt".into(), b"inner\n".to_vec())])];
    let img = build(&nodes, "PKG", BLOCKS_140K).unwrap();
    assert_eq!(read_on(&img, "/data.txt", 3000), "root\n");
    assert_eq!(read_on(&img, "data.txt", 3000), "root\n");
    assert_eq!(read_on(&img, "/pkg/data.txt", 3000), "inner\n");
    // T7a U4, lead #27.1: the root's own name reaches the root when it
    // has no folder of that name (here its folder is pkg, not PKG: the
    // name map compares byte for byte). This was FileNotFoundError in T6a.
    assert_eq!(read_on(&img, "/PKG/data.txt", 3000), "root\n", "the root's own name: the root");
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert_eq!(r.exec("import pkg.mod; print(pkg.mod.X, pkg.mod.__file__)", 3000).unwrap().text, "pkg.mod /pkg/mod.py\n");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
}

/// T6a U11b (reviewer #38, lead #39): the reader never writes to a
/// floppy. Its mode-register write is a data write while the motor runs,
/// so with the motor started by a program (`poke(0xC0E9, 0)`) open() must
/// first stop it: not one nibble of the disk changes, and the read works.
#[test]
fn a_read_with_the_motor_already_running_writes_nothing() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let img = build(&[Node::File("data.txt".into(), b"hello\n".to_vec())], "RO", BLOCKS_140K).unwrap();
    for setup in ["poke(0xC0E9, 0)", "poke(0xC0E9, 0); poke(0xC0EA, 0)"] {
        let mut r = Repl::boot().unwrap();
        r.insert_disk(&img).unwrap();
        r.exec(setup, 100).unwrap();
        assert!(r.m.sys.iwm.motor_on(), "{setup}: the motor runs");
        let out = r.exec("print(open('data.txt').read(), end='')", 4000).unwrap();
        assert_eq!(out.text, "hello\n", "{setup}");
        assert_eq!(r.disks_unchanged(), Ok(()), "{setup}: nothing written");
        assert!(!r.m.sys.iwm.motor_on(), "{setup}: the motor is off after");
    }
}

/// T6a U11b (#38, #39): a reset in the middle of a read leaves no stale
/// disk state behind: ts_init forgets the motor (pd_on) and the head
/// (pd_ht), so the next open() starts the motor itself.
#[test]
fn a_reset_mid_read_leaves_the_next_open_working() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let text: Vec<u8> = (0..20_000).map(|i| if i % 50 == 49 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    let img = build(&[Node::File("big.txt".into(), text), Node::File("data.txt".into(), b"hello\n".to_vec())], "RST", BLOCKS_140K).unwrap();
    // (trackread: where the read's disk work is, from the same steps on a
    // machine of its own; the reset lands in the middle of it)
    let (on, off) = {
        let mut r0 = Repl::boot().unwrap();
        r0.insert_disk(&img).unwrap();
        r0.exec("open('data.txt')", 4000).unwrap();
        motor_window(&mut r0, "t = open('big.txt').read()", |r| r.m.sys.iwm.motor_on())
    };
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    r.exec("open('data.txt')", 4000).unwrap(); // (the cold start's recal done: U11c)
    r.type_line("t = open('big.txt').read()");
    r.frames((on + off) / 2);
    assert!(r.m.sys.iwm.motor_on(), "mid-read");
    r.m.reset();
    let mut back = false;
    for _ in 0..600 {
        r.m.run_frame();
        if honeycrisp::threadsnake::screen(&r.m).iter().any(|l| l.starts_with(">>>")) {
            back = true;
            break;
        }
    }
    assert!(back, "back at >>>");
    r.frames(2);
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    r.sync();
    r.exec("open(5)", 400).unwrap(); // (the class compiled, off the disk: T7b U8)
    let o = r.exec("print(open('data.txt').read(), end='')", 4000).unwrap();
    assert_eq!(o.text, "hello\n");
    // A warm start keeps pd_ht (U11c, #46): no recal (cold: one, ~190 frames).
    assert!(o.frames <= 140, "the first read after a warm reset: {} frames", o.frames);
    // A head position that is wrong (power-on garbage) finds the right
    // track again (the wrong-track recal), so ts_init needn't force one.
    for ht in [30u8, 0x50, 0xFE] {
        r.m.sys.write(0x00_6A10, ht);
        assert_eq!(r.exec("print(open('data.txt').read(), end='')", 4000).unwrap().text, "hello\n", "pd_ht {ht:#x}");
    }
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
}

/// T6a U11c (reviewer #42, lead #43): a head left on a half track (a
/// stale pd_ht across a reset or a power-on: a real Disk II can stop
/// there, and no address field decodes) gives "no disk" at once; the
/// first such miss in a block recalibrates and retries. And an empty
/// drive still ends in FileNotFoundError, the motor off.
#[test]
fn a_head_on_a_half_track_recalibrates_and_reads() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let img = build(&[Node::File("data.txt".into(), b"hello\n".to_vec())], "HALF", BLOCKS_140K).unwrap();
    for (head, pd_ht) in [(31, 0u8), (31, 31), (1, 0)] {
        let mut r = Repl::boot().unwrap();
        r.insert_disk(&img).unwrap();
        r.m.sys.iwm.silent_half_tracks = true; // (the test-only switch, #45)
        r.m.sys.iwm.half_track[0] = head;
        r.m.sys.write(0x00_6A10, pd_ht);
        assert_eq!(r.exec("print(open('data.txt').read(), end='')", 4000).unwrap().text, "hello\n", "head {head}, pd_ht {pd_ht}");
        assert!(!r.m.sys.iwm.motor_on());
        assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    }
    // No disk: the first open() after boot recals once (332 frames, 100
    // before U11c); once that has proven the head, no disk is quick again.
    let mut r = Repl::boot().unwrap();
    let o = r.exec("open('data.txt')", 4000).unwrap();
    assert_eq!(o.text, fnf("data.txt"));
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off with no disk");
    assert!(o.frames <= 360, "no disk, first: {} frames", o.frames);
    let o = r.exec("open('data.txt')", 4000).unwrap();
    assert_eq!(o.text, fnf("data.txt"));
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off with no disk");
    assert!(o.frames <= 110, "no disk, again: {} frames", o.frames);
}

/// T6a U11c (#46): a cold start doesn't know where the head is, so its
/// first read recalibrates once (about 190 frames); the next doesn't.
/// A pd_ht that can't be a place to seek from ($FE, the verifier's case;
/// an odd one) is taken as unknown: one recal, not a seek from nowhere.
#[test]
fn a_cold_start_recalibrates_once() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let img = build(&[Node::File("data.txt".into(), b"hello\n".to_vec())], "COLD", BLOCKS_140K).unwrap();
    let read = "print(open('data.txt').read(), end='')";
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let cold = r.exec(read, 4000).unwrap();
    let warm = r.exec(read, 4000).unwrap();
    assert_eq!((cold.text.as_str(), warm.text.as_str()), ("hello\n", "hello\n"));
    eprintln!("cold {} frames, then {}", cold.frames, warm.frames);
    assert!(cold.frames >= warm.frames + 120 && cold.frames <= warm.frames + 260, "cold {}, then {}", cold.frames, warm.frames);
    for ht in [0xFEu8, 33] {
        r.m.sys.write(0x00_6A10, ht);
        let o = r.exec(read, 4000).unwrap();
        assert_eq!(o.text, "hello\n", "pd_ht {ht:#x}");
        assert!(o.frames <= cold.frames + 20, "pd_ht {ht:#x}: {} frames (cold {})", o.frames, cold.frames);
    }
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
}

/// T6a U11d (lead #47): Ctrl-C during a cold start's recalibration stops
/// it within about 0.2 s with the motor off, and the next read finds
/// track 0 afresh.
#[test]
fn ctrl_c_stops_a_cold_recalibration() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let img = build(&[Node::File("data.txt".into(), b"hello\n".to_vec())], "COLD", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    r.type_line("t = open('data.txt').read()");
    r.frames(80);
    assert!(r.m.sys.iwm.motor_on(), "mid-recal");
    r.sync();
    let at = r.m.sys.scc.b.tx.len();
    r.press(3);
    let mut n = 0;
    while !(r.m.sys.scc.b.tx.len() > at && r.m.sys.scc.b.tx.ends_with(honeycrisp::threadsnake::PROMPT)) && n < 300 {
        r.frames(1);
        n += 1;
    }
    assert!(n <= 12, "stopped within 0.2 s: {n} frames");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off");
    assert_eq!(r.exec("print(open('data.txt').read(), end='')", 4000).unwrap().text, "KeyboardInterrupt\n>>> hello\n");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
}

// ---- T7a U4: volumes ----------------------------------------------------------

fn vol(nodes: &[honeycrisp::prodos::Node], name: &str, big: bool) -> Vec<u8> {
    use honeycrisp::prodos::{build, BLOCKS_140K, BLOCKS_800K};
    build(nodes, name, if big { BLOCKS_800K } else { BLOCKS_140K }).unwrap()
}

fn file(name: &str, text: &str) -> honeycrisp::prodos::Node {
    honeycrisp::prodos::Node::File(name.into(), text.as_bytes().to_vec())
}

fn dir(name: &str, nodes: Vec<honeycrisp::prodos::Node>) -> honeycrisp::prodos::Node {
    honeycrisp::prodos::Node::Dir(name.into(), nodes)
}

/// A machine with `disks` (drive, image) in, and the disk log on.
fn with_disks(disks: &[(usize, &[u8])]) -> Repl {
    let mut r = Repl::boot().unwrap();
    for &(d, img) in disks {
        r.insert_disk_at(d, img).unwrap();
    }
    r.m.sys.iwm.disk_log = Some(Vec::new());
    r
}

fn say(r: &mut Repl, line: &str, budget: u64) -> (String, u64) {
    let o = r.exec(line, budget).unwrap();
    (o.text, o.frames)
}

fn motor_ons(r: &Repl) -> usize {
    use honeycrisp::iwm::DiskEvent;
    r.m.sys.iwm.disk_log.as_deref().unwrap().iter().filter(|e| matches!(e, DiskEvent::Strobe { ca: 0b010, sel: false, .. })).count()
}

/// #5: with no 5.25" disk, '/' is the first online 3.5" volume: relative
/// paths, '/x' and a module at its root; the empty Disk II's give-up is
/// paid once a reset.
#[test]
fn the_root_falls_back_to_a_3_5_volume() {
    let three = vol(&[file("data.txt", "three\n"), file("m.py", "X = 'm on three'\n")], "THREE", true);
    let mut r = with_disks(&[(0, &three)]);
    let (t, first) = say(&mut r, "print(open('data.txt').read(), end='')", 4000);
    assert_eq!(t, "three\n");
    let (t, again) = say(&mut r, "print(open('/data.txt').read(), end='')", 4000);
    assert_eq!(t, "three\n");
    eprintln!("no 5.25\" disk: first open {first} frames, then {again}");
    assert!(again + 200 < first, "the empty Disk II is paid once: {first}, then {again}");
    assert_eq!(say(&mut r, "import m; print(m.X, m.__file__)", 4000).0, "m on three /m.py\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// #5: '/VOL/...' reaches another volume by name (any case); sys.path
/// gains '/VOL' when the table is read, so an import finds a module
/// there; the root keeps first place.
#[test]
fn a_volume_is_reached_by_name_and_joins_sys_path() {
    let five = vol(&[file("data.txt", "five\n"), file("both.py", "W = 'root'\n")], "LIBS", false);
    let three = vol(&[file("data.txt", "three\n"), file("both.py", "W = 'vol2'\n"), file("only.py", "W = 'only on vol2'\n")], "VOL2", true);
    let mut r = with_disks(&[(0, &five), (0, &three)]);
    assert_eq!(say(&mut r, "print(open('/VOL2/data.txt').read(), end='')", 4000).0, "three\n");
    assert_eq!(say(&mut r, "print(open('/vol2/data.txt').read(), end='')", 4000).0, "three\n", "any case");
    assert_eq!(say(&mut r, "print(open('data.txt').read(), end='')", 4000).0, "five\n");
    assert_eq!(say(&mut r, "import both, only; print(both.W, only.W, only.__file__)", 6000).0, "root only on vol2 /VOL2/only.py\n");
    assert_eq!(say(&mut r, "import sys; print(sys.path)", 600).0, "['/', '/VOL2']\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// #8: once the table is read, a T6a-shaped open('/sub/x') with a 3.5"
/// disk in costs within 3 frames of the same open with none, and never
/// turns the 3.5" motor on. The table's one-time cost is measured.
#[test]
fn a_t6a_path_costs_the_same_with_a_3_5_disk_in() {
    let five = vol(&[dir("sub", vec![file("x.txt", "x\n")]), file("a.txt", "a\n")], "LIBS", false);
    let three = vol(&[file("y.txt", "y\n")], "OTHER", true);
    let cost = |disks: &[(usize, &[u8])]| {
        let mut r = with_disks(disks);
        let (t, table) = say(&mut r, "print(open('a.txt').read(), end='')", 4000);
        assert_eq!(t, "a\n");
        let ons = motor_ons(&r);
        let (t, f) = say(&mut r, "print(open('/sub/x.txt').read(), end='')", 4000);
        assert_eq!(t, "x\n");
        assert_eq!(motor_ons(&r), ons, "no 3.5\" motor for '/sub/x.txt'");
        assert_eq!(r.disks_unchanged(), Ok(()));
        (table, f)
    };
    let (t0, none) = cost(&[(0, &five)]);
    let (t1, with) = cost(&[(0, &five), (0, &three)]);
    eprintln!("the table: {t0} frames with no 3.5\", {t1} with one; open('/sub/x.txt'): {none}, {with}");
    assert!(with <= none + 3, "{with} against {none}");
}

/// Lead #27.1: '/ROOTNAME/...' is folder ROOTNAME in the root if it has
/// one (T6a's meaning), else the root itself.
#[test]
fn the_roots_own_name_reaches_the_root() {
    let five = vol(&[file("x.txt", "root x\n"), dir("libs", vec![file("x.txt", "folder x\n")])], "LIBS", false);
    let mut r = with_disks(&[(0, &five)]);
    assert_eq!(say(&mut r, "print(open('/LIBS/x.txt').read(), end='')", 4000).0, "root x\n", "no folder LIBS (the map's is libs)");
    assert_eq!(say(&mut r, "print(open('/libs/x.txt').read(), end='')", 4000).0, "folder x\n", "folder libs");
}

/// #5: two volumes with one name: the first in slot order is reachable
/// by name, and sys.path lists it once.
#[test]
fn of_two_volumes_with_one_name_the_first_wins() {
    let five = vol(&[file("r.txt", "r\n"), file("z.py", "")], "ROOT", false);
    let a = vol(&[file("d.txt", "drive 1\n")], "SAME", true);
    let b = vol(&[file("d.txt", "drive 2\n")], "SAME", true);
    let mut r = with_disks(&[(0, &five), (0, &a), (1, &b)]);
    assert_eq!(say(&mut r, "print(open('/SAME/d.txt').read(), end='')", 6000).0, "drive 1\n");
    assert_eq!(say(&mut r, "import z, sys; print(sys.path)", 4000).0, "['/', '/SAME']\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// Deviation (lead #27.3): a root package whose name an online volume
/// shares. `import pkg` loads the root's ('/' is searched directly), but
/// pkg.__path__ is T6a's '/pkg', which the '/X' rule sends to the volume.
#[test]
fn a_root_package_named_like_a_volume_imports_its_submodule_from_the_volume() {
    let five = vol(&[dir("pkg", vec![file("__init__.py", "WHO = 'root pkg'\n"), file("mod.py", "WHO = 'root mod'\n")])], "BOOT", false);
    let three = vol(&[file("__init__.py", "WHO = 'vol init'\n"), file("mod.py", "WHO = 'vol mod'\n")], "PKG", true);
    let mut r = with_disks(&[(0, &five), (0, &three)]);
    assert_eq!(say(&mut r, "import pkg.mod; print(pkg.WHO, pkg.mod.WHO, pkg.__path__)", 8000).0, "root pkg vol mod ['/pkg']\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// T7a U5, the milestone: CPython 3.13.15's Lib/heapq.py, byte for byte,
/// imported from an 800K disk in the 3.5" drive, matches CPython, normal
/// and under torture; the disk is the 3.5"'s, the motor off after, and
/// nothing written.
#[test]
fn heapq_from_a_3_5_disk_matches_cpython() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let case = dir.join("tests/threadsnake/libs/heapq_35");
    let lib = std::fs::read(case.join("heapq.py")).unwrap();
    if let Some(py) = python() {
        let out = Command::new(py).args(["-c", "import heapq, sys; sys.stdout.write(heapq.__file__)"]).output().unwrap();
        let cpy = String::from_utf8(out.stdout).unwrap().replace(".pyc", ".py");
        let cpy = std::path::PathBuf::from(cpy.replace("__pycache__/", "").split(".cpython").next().unwrap().to_string() + if cpy.ends_with(".py") { "" } else { ".py" });
        if let Ok(orig) = std::fs::read(&cpy) {
            assert!(orig == lib, "heapq.py is CPython's, byte for byte");
        }
    }
    let deviations = std::fs::read_to_string(dir.join("docs/threadsnake-deviations.md")).unwrap_or_default();
    for torture in [false, true] {
        match check(&case.join("main.py"), &deviations, torture) {
            Ok(m) => eprintln!("{m} (torture {torture})"),
            Err(e) => panic!("{e}"),
        }
    }
    let src = std::fs::read_to_string(case.join("main.py")).unwrap();
    let nodes = honeycrisp::prodos::read_folder(&case).unwrap();
    let img = honeycrisp::prodos::build(&nodes, "LIBS", honeycrisp::prodos::BLOCKS_800K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert!(r.m.sys.iwm.drives35[0].disk.is_some() && r.m.sys.iwm.disks[0].is_none(), "the 3.5\" drive's, no 5.25\"");
    r.load_program(&src).unwrap();
    let out = r.exec("run()", 12000).unwrap();
    assert!(out.text.starts_with("[0, 1, 2, 4, 3"), "{}", out.text);
    assert!(!r.m.sys.iwm.drives35[0].motor_on() && !r.m.sys.iwm.motor_on(), "the motor off after");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// T7a U5: Ctrl-C mid-read on the 3.5" stops it within a block (the
/// read polls before each, and between a seek's yields and the spin-up's
/// waits), KeyboardInterrupt, the drive's motor and the IWM's enable off,
/// nothing written; the next read works. The sequential rate is measured
/// (frames a block) for the Open list (lead #39).
#[test]
fn ctrl_c_stops_a_long_3_5_read_within_a_block() {
    let text: String = (0..30_000).map(|i| if i % 50 == 49 { '\n' } else { (b'a' + (i % 26) as u8) as char }).collect();
    let img = vol(&[file("big.txt", &text), file("small.txt", "small\n")], "LONG", true);
    let mut r = with_disks(&[(0, &img)]);
    say(&mut r, "print(open('small.txt').read(), end='')", 4000); // (the table read)
    // (trackread: the read's disk work measured, and the Ctrl-C aimed at
    // its middle; it was whole / 2 when a read was its statement's bulk)
    let (on, off) = motor_window(&mut r, "t = open('big.txt').read()", |r| r.m.sys.iwm.drives35[0].motor_on());
    eprintln!("a 59-block read from the 3.5\": the motor on {} frames, {:.1} a block", off - on, (off - on) as f64 / 59.0);
    assert!(off - on > 40, "the motor on from {on} to {off}");
    r.exec("t = None", 100).unwrap();
    r.type_line("t = open('big.txt').read()");
    r.frames((on + off) / 2);
    assert!(r.m.sys.iwm.drives35[0].motor_on(), "mid-read");
    r.sync();
    let at = r.m.sys.scc.b.tx.len();
    r.press(3);
    let mut n = 0;
    while !(r.m.sys.scc.b.tx.len() > at && r.m.sys.scc.b.tx.ends_with(honeycrisp::threadsnake::PROMPT)) && n < 60 {
        r.frames(1);
        n += 1;
    }
    assert!(n <= 25, "stopped within a block: {n} frames");
    assert!(!r.m.sys.iwm.drives35[0].motor_on(), "the 3.5\" motor off");
    assert!(!r.m.sys.iwm.motor_on() && !r.m.sys.iwm.sel35, "the enable off, $C031 back to slot 6");
    assert_eq!(r.exec("print(t)", 60).unwrap().text, "KeyboardInterrupt\n>>> None\n");
    assert_eq!(say(&mut r, "print(open('small.txt').read(), end='')", 4000).0, "small\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// Lead #39: sys.path fills in lazily. It is ['/'] until the first disk
/// lookup reads the volume table, then gains '/VOL' for each other
/// online volume (a deviation: CPython's is set at startup).
#[test]
fn sys_path_gains_the_volumes_at_the_first_disk_lookup() {
    let five = vol(&[file("a.txt", "a\n")], "BOOT", false);
    let three = vol(&[file("b.txt", "b\n")], "VOL2", true);
    let mut r = with_disks(&[(0, &five), (0, &three)]);
    assert_eq!(say(&mut r, "import sys; print(sys.path)", 600).0, "['/']\n", "before: no drive spun for import sys");
    assert_eq!(motor_ons(&r), 0);
    assert_eq!(say(&mut r, "print(open('a.txt').read(), end=''); print(sys.path)", 4000).0, "a\n['/', '/VOL2']\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
}

/// T7a U5b (lead #54, the verifier's #53): sys.path's volume entries track
/// the drives. Re-inserting a disk gives one '/NAME', not another; a swap
/// replaces it; and an entry a program put there is never touched.
#[test]
fn sys_path_volume_entries_track_the_drives() {
    let five = vol(&[file("a.txt", "a\n")], "FIVE", false);
    let vervol = vol(&[file("d.txt", "v\n")], "VERVOL", true);
    let duo = vol(&[file("d.txt", "duo\n")], "DUO", true);
    let mut r = with_disks(&[(0, &five), (0, &vervol)]);
    let path = |r: &mut Repl| say(r, "print(open('a.txt').read(), end=''); print(sys.path)", 4000).0;
    say(&mut r, "import sys", 600);
    assert_eq!(path(&mut r), "a\n['/', '/VERVOL']\n");
    for _ in 0..2 {
        r.m.sys.iwm.drives35[0].command(0b110, true); // (eject: the host's hand)
        r.insert_disk_at(0, &vervol).unwrap();
        assert_eq!(path(&mut r), "a\n['/', '/VERVOL']\n", "re-inserted: one entry");
    }
    r.m.sys.iwm.drives35[0].command(0b110, true);
    r.insert_disk_at(0, &duo).unwrap();
    assert_eq!(path(&mut r), "a\n['/', '/DUO']\n", "swapped: VERVOL's out, DUO's in");
    // A program's own entry: kept through an eject, and not doubled.
    assert_eq!(say(&mut r, "sys.path.append('/VERVOL'); print(sys.path)", 600).0, "['/', '/DUO', '/VERVOL']\n");
    r.m.sys.iwm.drives35[0].command(0b110, true);
    assert_eq!(path(&mut r), "a\n['/', '/VERVOL']\n", "DUO's gone; the program's '/VERVOL' stays");
    r.insert_disk_at(0, &vervol).unwrap();
    assert_eq!(path(&mut r), "a\n['/', '/VERVOL']\n", "VERVOL back: the program's entry already names it");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0);
}

/// T7a U5c (the verifier's #56, lead #57): vt_own is a GC root. A program
/// that takes the ROM's '/VERVOL' out and puts its own in: under torture
/// its str lands where the ROM's was, and the ROM, not keeping its own
/// alive, took the program's out at the next eject. Now the same as a
/// normal run.
#[test]
fn a_programs_sys_path_entry_survives_a_collection() {
    let five = vol(&[file("a.txt", "a\n")], "FIVE", false);
    let vervol = vol(&[file("d.txt", "v\n")], "VERVOL", true);
    for torture in [false, true] {
        let mut r = with_disks(&[(0, &five), (0, &vervol)]);
        if torture { r.torture(); }
        let b = if torture { 60_000 } else { 4000 };
        assert_eq!(say(&mut r, "import sys; f = open('/a.txt'); f.close(); print(sys.path)", b).0, "['/', '/VERVOL']\n");
        assert_eq!(say(&mut r, "sys.path.remove('/VERVOL'); sys.path.append('/' + 'VERVOL'); print(sys.path)", b).0, "['/', '/VERVOL']\n");
        r.m.sys.iwm.drives35[0].command(0b110, true);
        assert_eq!(say(&mut r, "f = open('/a.txt'); f.close(); print(sys.path)", b).0, "['/', '/VERVOL']\n", "torture {torture}: the program's own");
    }
}


// ---- T7b U8: when an open writer is saved, and when it is abandoned (#26)

/// A 140K disk with `old.txt` ("the old text\n" a hundred times) and a
/// name map.
fn old_disk() -> Vec<u8> {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    build(&[Node::File("old.txt".into(), b"the old text\n".repeat(100))], "OLD", BLOCKS_140K).unwrap()
}

fn disk_now(r: &mut Repl) -> Vec<u8> {
    r.m.sys.iwm.disks[0].as_ref().unwrap().to_image()
}

fn file_on(img: &[u8], path: &str) -> Option<Vec<u8>> {
    let v = honeycrisp::prodos::Volume::new(img);
    v.lookup(path).map(|e| v.read(&e))
}

/// check() clean, leaks allowed (an abandoned writer's), or none.
fn checks(img: &[u8], leaks_ok: bool) {
    let rep = honeycrisp::prodos::check(img);
    assert!(rep.ok(), "{:?}", rep.errors);
    assert!(leaks_ok || rep.leaks.is_empty(), "leaks {:?}", rep.leaks);
}

/// Run until a new `>>> ` is printed (on the serial copy; after a reset,
/// which turns the copy off, on the screen's last line).
fn back_at_prompt(r: &mut Repl) {
    let tx0 = r.m.sys.scc.b.tx.len();
    for _ in 0..3000 {
        r.m.run_frame();
        let tx = &r.m.sys.scc.b.tx;
        if tx.len() > tx0 && tx.ends_with(b">>> ") {
            return;
        }
        let scr = honeycrisp::threadsnake::screen(&r.m);
        if let Some(last) = scr.iter().rev().find(|l| !l.trim().is_empty()) {
            // (a fresh prompt: ">>> " and the cursor, shown as '`')
            if last.starts_with(">>> ") && last[4..].trim_matches([' ', '`']).is_empty() {
                return;
            }
        }
    }
    panic!("not back at >>>:\n{}", honeycrisp::threadsnake::screen(&r.m).join("\n"));
}

#[test]
fn run_s_end_saves_a_file_left_open() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.load_program("f = open('new.txt', 'w')\nf.write('saved at the end\\n')\nprint('done')\n").unwrap();
    assert_eq!(r.exec("run()", 6000).unwrap().text, "done\n");
    let img = disk_now(&mut r);
    checks(&img, false);
    assert_eq!(file_on(&img, "new.txt").unwrap(), b"saved at the end\r");
    // f, from run()'s globals, is closed now: writing is the closed file's error.
    assert_eq!(r.exec("f.write('x')", 2000).unwrap().text, "ValueError: I/O operation on closed file.\n");
}

#[test]
fn a_file_opened_at_the_prompt_stays_open_across_statements() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.exec("f = open('p.txt', 'w')", 4000).unwrap();
    r.exec("f.write('one\\n')", 2000).unwrap();
    r.exec("f.write('two\\n')", 2000).unwrap();
    assert_eq!(r.exec("open('p.txt')", 4000).unwrap().text, "FileNotFoundError: [Errno 2] No such file or directory: 'p.txt'\n",
        "not there before its first commit (U8c, #55)");
    r.exec("f.close()", 4000).unwrap();
    assert_eq!(file_on(&disk_now(&mut r), "p.txt").unwrap(), b"one\rtwo\r");
    checks(&disk_now(&mut r), false);
}

#[test]
fn an_uncaught_ctrl_c_saves_and_one_inside_a_write_writes_nothing_more() {
    // #26: an uncaught Ctrl-C at the top commits, as CPython's exit does.
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.load_program("f = open('old.txt', 'w')\nf.write('new text\\n')\nwhile True:\n    pass\n").unwrap();
    r.type_line("run()");
    r.frames(600);
    r.press(3);
    back_at_prompt(&mut r);
    let img = disk_now(&mut r);
    checks(&img, false);
    assert_eq!(file_on(&img, "old.txt").unwrap(), b"new text\r", "committed");
    // #2.8: a Ctrl-C that lands inside a write's block writes poisons the
    // handle, and its commit writes nothing: the old file stays, whole.
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.load_program("f = open('old.txt', 'w')\nf.write('x' * 30000)\n").unwrap();
    r.type_line("run()");
    let w0 = r.m.sys.iwm.write_sessions;
    while r.m.sys.iwm.write_sessions < w0 + 6 {
        r.m.run_frame();
    }
    r.press(3);
    back_at_prompt(&mut r);
    let img = disk_now(&mut r);
    checks(&img, true);
    assert_eq!(file_on(&img, "old.txt").unwrap(), b"the old text\n".repeat(100), "the old file, whole");
}

#[test]
fn a_reset_mid_write_abandons_the_writer() {
    // #26: a reset never writes. The file on the disk is as it was before
    // it was opened (copy-on-write); the blocks the writer took leak.
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.load_program("f = open('old.txt', 'w')\nfor i in range(400):\n    f.write('line %d of the new file\\n' % i)\nf.close()\n").unwrap();
    r.type_line("run()");
    let w0 = r.m.sys.iwm.write_sessions;
    while r.m.sys.iwm.write_sessions < w0 + 8 {
        r.m.run_frame();
    }
    r.m.reset();
    back_at_prompt(&mut r);
    let img = disk_now(&mut r);
    checks(&img, true);
    assert!(!honeycrisp::prodos::check(&img).leaks.is_empty(), "the writer's blocks leaked");
    assert_eq!(file_on(&img, "old.txt").unwrap(), b"the old text\n".repeat(100), "the old file, whole");
    // A reset between calls (the handle open, not inside a write): still
    // nothing written, though run() had begun (no commit at the next >>>).
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.load_program("f = open('old.txt', 'w')\nf.write('new, not saved\\n')\nwhile True:\n    pass\n").unwrap();
    r.type_line("run()");
    r.frames(600);
    r.m.reset();
    back_at_prompt(&mut r);
    let img = disk_now(&mut r);
    checks(&img, true);
    assert_eq!(file_on(&img, "old.txt").unwrap(), b"the old text\n".repeat(100), "between calls: the old file, whole");
    // And the next writer opens: the reset left no handle behind.
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    r.sync();
    r.exec("open('again.txt', 'w').close()", 6000).unwrap();
    assert_eq!(file_on(&disk_now(&mut r), "again.txt").unwrap(), b"");
}

#[test]
fn write_errors_are_cpythons() {
    let mut r = Repl::boot().unwrap();
    let mut img = old_disk();
    r.insert_disk(&img).unwrap();
    let say = |r: &mut Repl, l: &str| r.exec(l, 6000).unwrap().text;
    assert_eq!(say(&mut r, "open('no_dir/x.txt', 'w')"), "FileNotFoundError: [Errno 2] No such file or directory: 'no_dir/x.txt'\n");
    assert_eq!(say(&mut r, "open('_odd.txt', 'w').close()"), "", "a mapped folder takes it");
    assert_eq!(say(&mut r, "a = open('a.txt', 'w')"), "");
    assert_eq!(say(&mut r, "b = open('b.txt', 'a')"), "OSError: only one file may be open for writing\n");
    assert_eq!(say(&mut r, "a.close()"), "");
    assert_eq!(say(&mut r, "open('w.txt', 'w+')"), "ValueError: Threadsnake's open() reads, writes and appends text: mode 'w+'\n");
    assert_eq!(say(&mut r, "open(5, 'w')"), "TypeError: expected str, bytes or os.PathLike object, not int\n");
    // A protected disk.
    img = disk_now(&mut r);
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    r.m.sys.iwm.disks[0].as_mut().unwrap().write_protect = true;
    assert_eq!(say(&mut r, "open('ro.txt', 'w')"), "OSError: [Errno 30] Read-only file system: 'ro.txt'\n");
    // #56: an append, which writes nothing at its open, is refused there too.
    assert_eq!(say(&mut r, "open('old.txt', 'a')"), "OSError: [Errno 30] Read-only file system: 'old.txt'\n");
    assert_eq!(say(&mut r, "open('old.txt', 'w')"), "OSError: [Errno 30] Read-only file system: 'old.txt'\n");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    // The same on the 3.5".
    let mut r = Repl::boot().unwrap();
    let mut big = honeycrisp::prodos::build(&[honeycrisp::prodos::Node::File("old.txt".into(), b"o\n".to_vec())], "RO", honeycrisp::prodos::BLOCKS_800K).unwrap();
    r.insert_disk(&big).unwrap();
    r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = true;
    assert_eq!(say(&mut r, "open('old.txt', 'a')"), "OSError: [Errno 30] Read-only file system: 'old.txt'\n");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    big.clear();
}

#[test]
fn an_append_s_close_after_a_swap_says_the_disk_changed() {
    // The verifier's #30, lead #31: after a 3.5" swap refuses a write, the
    // file's close says why (the disk changed), not FileNotFoundError, even
    // on a byte-identical copy; nothing is written to it.
    use honeycrisp::prodos::{build, Node, BLOCKS_800K};
    let a = build(&[Node::File("log.txt".into(), vec![b'l'; 3000]), Node::File("keep.txt".into(), vec![b'k'; 700])], "MINE", BLOCKS_800K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &a).unwrap();
    r.exec("f = open('log.txt', 'a')", 6000).unwrap();
    assert_eq!(r.exec("f.write('n' * 300)", 6000).unwrap().text, "300\n");
    let copy = r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image();
    r.m.insert_disk(0, &copy, "copy.po").unwrap();
    let changed = "OSError: the disk was changed while a file was open for writing\n";
    assert_eq!(r.exec("f.write('m' * 4000)", 9000).unwrap().text, changed);
    assert_eq!(r.exec("f.close()", 6000).unwrap().text, changed);
    assert!(r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image() == copy, "the copy unchanged");
}

// ---- T7b U9: save(name) -------------------------------------------------

const DEMO: &str = "def twice(x):\n    return x * 2\nprint('demo says', twice(21))\nfor i in range(3):\n    print(i, end=' ')\nprint()\n";

fn libs_like() -> Vec<u8> {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    build(&[Node::File("a.txt".into(), b"a\n".to_vec()), Node::Dir("sub".into(), vec![Node::File("k.txt".into(), b"k\n".to_vec())])], "LIBS", BLOCKS_140K).unwrap()
}

fn save_reset_import(torture: bool) {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs_like()).unwrap();
    if torture { r.torture(); }
    r.load_program(DEMO).unwrap();
    let ran = r.exec("run()", 3000).unwrap().text;
    assert_eq!(ran, "demo says 42\n0 1 2 \n");
    assert_eq!(r.exec("save('demo')", 20000).unwrap().text, "", "save prints nothing");
    assert_eq!(r.exec("save('/LIBS/sub/demo2.py')", 20000).unwrap().text, "", "a path, .py given");
    let img = disk_now(&mut r);
    checks(&img, false);
    assert_eq!(file_on(&img, "demo.py").unwrap(), DEMO.replace('\n', "\r").as_bytes());
    assert_eq!(file_on(&img, "sub/demo2.py").unwrap(), DEMO.replace('\n', "\r").as_bytes());
    r.m.reset();
    back_at_prompt(&mut r);
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    if torture { r.torture(); }
    r.sync();
    assert_eq!(r.exec("import demo", 20000).unwrap().text, ran, "imported, it says what run() said");
    // (sub has no __init__.py, and a namespace package isn't a package
    // here: T6a's deviation; its text runs the same)
    assert_eq!(r.exec("exec(open('sub/demo2.py').read())", 20000).unwrap().text, ran);
}

#[test]
fn save_then_a_reset_then_import_runs_it() {
    save_reset_import(false);
}

#[test]
fn save_then_a_reset_then_import_runs_it_under_torture() {
    save_reset_import(true);
}

#[test]
fn save_refuses_what_it_cant_save() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs_like()).unwrap();
    let say = |r: &mut Repl, l: &str| r.exec(l, 8000).unwrap().text;
    r.load_program("").unwrap();
    assert_eq!(say(&mut r, "save('demo')"), "ValueError: nothing to save\n");
    r.load_program(DEMO).unwrap();
    assert_eq!(say(&mut r, "save('1demo')"), "ValueError: save() takes a module name: '1demo'\n");
    assert_eq!(say(&mut r, "save('sub/my-mod')"), "ValueError: save() takes a module name: 'sub/my-mod'\n");
    assert_eq!(say(&mut r, "save(5)"), "TypeError: save() argument must be str, not int\n");
    assert_eq!(say(&mut r, "save('nodir/demo')"), "FileNotFoundError: [Errno 2] No such file or directory: 'nodir/demo.py'\n");
    assert_eq!(r.disks_unchanged(), Ok(()), "nothing written");
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs_like()).unwrap();
    r.m.sys.iwm.disks[0].as_mut().unwrap().write_protect = true;
    r.load_program(DEMO).unwrap();
    assert_eq!(say(&mut r, "save('demo')"), "OSError: [Errno 30] Read-only file system: 'demo.py'\n");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    assert_eq!(r.disks_unchanged(), Ok(()));
}

#[test]
fn save_over_a_program_swaps_it_whole_at_every_power_cut() {
    // #37: save() over DEMO.PY replaces it by swap. A cut before each block
    // write: check() clean, and DEMO.PY the old program or the new, whole.
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let old = "print('the old demo')\n".repeat(60);
    let img = build(&[Node::File("demo.py".into(), old.as_bytes().to_vec())], "LIBS", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let new = DEMO.repeat(20);
    r.load_program(&new).unwrap();
    r.type_line("save('demo')");
    let bp = r.m.cpu.clone();
    let _ = bp;
    let wblk = {
        let i = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        i.symbols["pd_wblk"]
    };
    let tx0 = r.m.sys.scc.b.tx.len();
    let mut cuts: Vec<Vec<u8>> = Vec::new();
    for _ in 0..400_000_000u64 {
        if ((r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32) == wblk {
            cuts.push(disk_now(&mut r));
        }
        r.m.cpu.step(&mut r.m.sys);
        let tx = &r.m.sys.scc.b.tx;
        if tx.len() > tx0 && tx.ends_with(b">>> ") { break; }
    }
    cuts.push(disk_now(&mut r));
    assert!(cuts.len() > 8, "every block write a cut: {}", cuts.len());
    let (o, n) = (old.replace('\n', "\r").into_bytes(), new.replace('\n', "\r").into_bytes());
    let mut seen = (false, false);
    for (k, cut) in cuts.iter().enumerate() {
        let rep = honeycrisp::prodos::check(cut);
        assert!(rep.ok(), "cut {k}: {:?}", rep.errors);
        let got = file_on(cut, "demo.py").unwrap();
        let old_b = old.as_bytes();
        assert!(got == o || got == n || got == old_b, "cut {k}: neither program whole ({} bytes)", got.len());
        if got == n { seen.1 = true } else { seen.0 = true }
    }
    assert_eq!(seen, (true, true));
    checks(cuts.last().unwrap(), false);
}

// ---- the agent's helpers: run(source), save(name, source) -----------------

/// No disk in any drive: a write says so (ENODEV), where it said "[Errno 5]
/// Input/output error"; a read is still FileNotFoundError, as a missing
/// file's (docs/threadsnake-deviations.md).
#[test]
fn a_write_with_no_disk_in_the_drive_says_so() {
    let mut r = Repl::boot().unwrap();
    let say = |r: &mut Repl, l: &str| r.exec(l, 6000).unwrap().text;
    assert_eq!(say(&mut r, "open('x.txt', 'w')"), "OSError: [Errno 19] no disk in drive: 'x.txt'\n");
    assert_eq!(say(&mut r, "open('/LIBS/x.txt', 'a')"), "OSError: [Errno 19] no disk in drive: '/LIBS/x.txt'\n");
    assert_eq!(say(&mut r, "save('demo', 'print(1)')"), "OSError: [Errno 19] no disk in drive: 'demo.py'\n");
    assert_eq!(say(&mut r, "open('x.txt')"), "FileNotFoundError: [Errno 2] No such file or directory: 'x.txt'\n");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0);
}

/// run(source) runs a str as the program: it goes into the buffer first,
/// so run() and save() after it run and save it; a source run() refuses
/// leaves the buffer as it was.
#[test]
fn run_with_a_source_runs_it_as_the_program() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs_like()).unwrap();
    r.load_program("print('the buffer')\n").unwrap();
    let say = |r: &mut Repl, l: &str| r.exec(l, 6000).unwrap().text;
    assert_eq!(say(&mut r, "run(5)"), "TypeError: run() argument must be str, not int\n");
    assert_eq!(say(&mut r, "run('a', 'b')"), "TypeError: run() takes from 0 to 1 positional arguments but 2 were given\n");
    assert_eq!(say(&mut r, "run('print(1)\\x00')"), "SyntaxError: source code string cannot contain null bytes\n");
    assert_eq!(say(&mut r, "run()"), "the buffer\n", "the buffer as it was");
    assert_eq!(say(&mut r, "x = 5"), "");
    assert_eq!(say(&mut r, "run('print(6 * 7, \"x\" in globals())')"), "42 False\n", "a fresh program");
    assert_eq!(say(&mut r, "run()"), "42 False\n", "it is the program now");
    assert_eq!(say(&mut r, "save('answer')"), "");
    assert_eq!(file_on(&disk_now(&mut r), "answer.py").unwrap(), b"print(6 * 7, \"x\" in globals())");
}

/// save(name, source) saves the str, not the buffer (an agent's program,
/// composed in Python): then a reset, and import runs it.
#[test]
fn save_with_a_source_then_a_reset_then_import_runs_it() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs_like()).unwrap();
    r.load_program("").unwrap();
    let say = |r: &mut Repl, l: &str| r.exec(l, 20000).unwrap().text;
    assert_eq!(say(&mut r, "save('demo', 5)"), "TypeError: save() argument 2 must be str, not int\n");
    assert_eq!(say(&mut r, "save('demo', '')"), "ValueError: nothing to save\n");
    assert_eq!(say(&mut r, "save('demo', None)"), "ValueError: nothing to save\n", "None: the buffer, empty");
    assert_eq!(r.disks_unchanged(), Ok(()), "nothing written");
    let src = "def twice(x):\n    return x * 2\nprint('demo says', twice(21))\n";
    assert_eq!(say(&mut r, &format!("s = {src:?}")), "");
    assert_eq!(say(&mut r, "save('demo', s)"), "", "save prints nothing");
    let img = disk_now(&mut r);
    checks(&img, false);
    assert_eq!(file_on(&img, "demo.py").unwrap(), src.replace('\n', "\r").as_bytes());
    r.m.reset();
    back_at_prompt(&mut r);
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    r.sync();
    assert_eq!(r.exec("import demo", 20000).unwrap().text, "demo says 42\n");
}

// ---- T7b U8b: a dropped writer is closed (#44) ---------------------------

#[test]
fn a_dropped_writer_is_closed_at_the_prompt_and_a_reachable_one_is_not() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    // Two statements at >>>: the first's file object is gone by the second.
    assert_eq!(r.exec("open('a.txt', 'w').write('x\\n')", 6000).unwrap().text, "2\n");
    assert_eq!(file_on(&disk_now(&mut r), "a.txt").unwrap(), b"x\r", "closed at the line's end");
    assert_eq!(r.exec("open('b.txt', 'w').write('y\\n')", 6000).unwrap().text, "2\n");
    assert_eq!(file_on(&disk_now(&mut r), "b.txt").unwrap(), b"y\r");
    // A reachable writer stays open, and a second open is still the error.
    r.exec("g = open('g.txt', 'w')", 6000).unwrap();
    assert_eq!(r.exec("open('h.txt', 'w')", 6000).unwrap().text, "OSError: only one file may be open for writing\n");
    r.exec("g.write('g\\n'); g.close()", 6000).unwrap();
    assert_eq!(file_on(&disk_now(&mut r), "g.txt").unwrap(), b"g\r");
    checks(&disk_now(&mut r), false);
}

#[test]
fn a_dropped_writer_is_closed_under_torture() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&old_disk()).unwrap();
    r.torture();
    r.load_program("open('a.txt', 'w').write('x' * 600 + '\\n')\nl = [str(i) for i in range(300)]\nopen('b.txt', 'w').write('y\\n')\nprint('ok')\n").unwrap();
    assert_eq!(r.exec("run()", 120_000).unwrap().text, "ok\n");
    let img = disk_now(&mut r);
    checks(&img, false);
    assert_eq!(file_on(&img, "a.txt").unwrap(), ("x".repeat(600) + "\r").as_bytes());
    assert_eq!(file_on(&img, "b.txt").unwrap(), b"y\r");
}

/// Track reads (mailbox #12, the deck's `import deck` at 57 s): a 12.8 KB
/// file read whole, on each drive, after a first small read (the volume
/// table, the cold recal). Each read is its own disk session (spin-up
/// included), as each import is. The frames of: `t = open(..).read()`,
/// the statement; `f = open(..)`, the read itself (open() reads the
/// file whole, as an import's <tryread> does; read()'s slice of it is
/// the runtime's, after the disk session); and a one-line file's open()
/// (its spin-up and lookups the same: the difference is the transfer).
struct Read12k8 { statement: u64, big: u64, small: u64 }

fn read_12k8(three: bool) -> Read12k8 {
    read_12k8_on(Repl::boot().unwrap(), three)
}

fn read_12k8_on(mut r: Repl, three: bool) -> Read12k8 {
    let text: String = (0..12_800).map(|i| if i % 64 == 63 { '\n' } else { (b'a' + (i % 26) as u8) as char }).collect();
    let img = vol(&[file("big.txt", &text), file("small.txt", "small\n")], "TRK", three);
    r.insert_disk_at(0, &img).unwrap();
    say(&mut r, "print(open('small.txt').read(), end='')", 4000);
    let statement = say(&mut r, "t = open('big.txt').read()", 6000).1;
    let check = "print(len(t), t == ''.join(chr(97 + i % 26) if i % 64 != 63 else chr(10) for i in range(12800)))";
    assert_eq!(say(&mut r, check, 6000).0, "12800 True\n");
    let big = say(&mut r, "f = open('big.txt')", 6000).1;
    assert_eq!(say(&mut r, &format!("t = f.read(); {check}"), 6000).0, "12800 True\n");
    let small = say(&mut r, "f = open('small.txt')", 6000).1;
    assert_eq!(say(&mut r, "print(f.read(), end='')", 600).0, "small\n");
    assert!(!r.m.sys.iwm.motor_on() && !r.m.sys.iwm.drives35[0].motor_on(), "the motors off");
    assert_eq!(r.disks_unchanged(), Ok(()));
    Read12k8 { statement, big, small }
}

/// The same 12.8 KB read's cycles by ROM routine (the nearest symbol
/// below the PC; bank 0's $D000-$FFFF as $FF's), on each drive: where a
/// read's time goes. A measuring aid, not a pin:
/// `cargo test --release --test threadsnake_oracle profile_a_12_8 -- --ignored --nocapture`.
#[test]
#[ignore]
fn profile_a_12_8_kb_read() {
    use honeycrisp::threadsnake::EVERY;
    for three in [false, true] {
        let text: String = (0..12_800).map(|i| if i % 64 == 63 { '\n' } else { (b'a' + (i % 26) as u8) as char }).collect();
        let img = vol(&[file("big.txt", &text), file("small.txt", "small\n")], "TRK", three);
        let mut r = with_disks(&[(0, &img)]);
        say(&mut r, "print(open('small.txt').read(), end='')", 4000);
        let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
        let mut syms: Vec<(u32, String)> = img.symbols.iter().filter(|&(ref k, &v)| v >= 0xFC_0000 && !k.contains('@') && k.chars().next().unwrap().is_lowercase()).map(|(k, &v)| (v, k.clone())).collect();
        syms.sort();
        let name = |pc: u32| -> String {
            let pc = if pc >> 16 == 0 && pc >= 0xD000 { 0xFF_0000 | pc } else { pc };
            match syms.binary_search_by_key(&pc, |s| s.0) { Ok(i) => syms[i].1.clone(), Err(0) => format!("{pc:06X}"), Err(i) => syms[i - 1].1.clone() }
        };
        let mut b: std::collections::HashMap<String, u64> = Default::default();
        let mut last = r.m.cpu.cycles;
        let mut prev = String::new();
        let o = r.exec_hook("t = open('big.txt').read()", 6000, EVERY, &mut |m| {
            let c = m.cpu.cycles;
            *b.entry(prev.clone()).or_default() += c - last;
            last = c;
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            prev = name(pc);
        }).unwrap();
        let mut v: Vec<_> = b.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!("three={three} frames={} {:?}", o.frames, &v[..25.min(v.len())]);
    }
}

/// The "before" of the pins below, measured on another build's ROM: its
/// `rom/` folder (TRACKREAD_ROM_DIR, exported from ff3ab62), assembled
/// in that build's file order. A measuring aid, not a pin:
/// `TRACKREAD_ROM_DIR=... cargo test --release --test threadsnake_oracle before_a_12_8 -- --ignored --nocapture`.
#[test]
#[ignore]
fn before_a_12_8_kb_read_on_a_rom_folder() {
    let dir = std::env::var("TRACKREAD_ROM_DIR").expect("TRACKREAD_ROM_DIR: a rom/ folder");
    let files = ["palimpsest.s", "threadsnake/defs.s", "threadsnake/bridge.s", "threadsnake/repl.s", "threadsnake/objects.s", "threadsnake/gc.s", "threadsnake/vm.s", "threadsnake/calls.s", "threadsnake/gens.s", "threadsnake/builtins.s", "threadsnake/containers.s", "threadsnake/slices.s", "threadsnake/hash.s", "threadsnake/methods.s", "threadsnake/dicts.s", "threadsnake/sets.s", "threadsnake/iters.s", "threadsnake/unwind.s", "threadsnake/modules.s", "threadsnake/seam.s", "threadsnake/strings.s", "threadsnake/pythia.s", "threadsnake/iters_fc.s", "threadsnake/exc.s", "threadsnake/pause.s", "threadsnake/classes.s", "threadsnake/dunders.s", "threadsnake/format.s", "threadsnake/messages_fc.s", "threadsnake/seam_fd.s", "threadsnake/lexer.s", "threadsnake/compiler.s", "threadsnake/comprehensions.s", "threadsnake/closures.s", "threadsnake/trys.s", "threadsnake/fstrings.s", "threadsnake/prelude.s", "threadsnake/helptext.s", "threadsnake/bytearray.s", "threadsnake/show3200.s", "threadsnake/text.s", "threadsnake/prodos.s", "threadsnake/iigs.s", "threadsnake/blit.s", "threadsnake/sprite.s", "threadsnake/sony.s", "threadsnake/pdwrite.s", "threadsnake/numfmt.s", "threadsnake/verify.s", "threadsnake/cache.s"];
    let src: String = files.iter().map(|f| std::fs::read_to_string(format!("{dir}/{f}")).unwrap()).collect();
    let rom = honeycrisp::asm::assemble(&src, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap().bytes;
    for three in [false, true] {
        let m = read_12k8_on(Repl::boot_rom(rom.clone()).unwrap(), three);
        eprintln!("BASE three={three}: open() {} one line {} transfer {} statement {}", m.big, m.small, m.big - m.small, m.statement);
    }
}

/// Track reads: the 12.8 KB transfer (its open() less a one-line file's)
/// at least 5 times faster than before, on the 5.25"; the whole open()
/// and the statement held near where they came out. Before (ff3ab62),
/// frames: open() 513, the one-line open() 112 (a transfer of 401); the
/// statement 538. As built: 140, 76 (64); 161.
#[test]
fn a_12_8_kb_read_transfers_five_times_faster_on_the_5_25() {
    let m = read_12k8(false);
    eprintln!("12.8 KB, 5.25\": open() {} frames, one line {}, transfer {}; statement {}", m.big, m.small, m.big - m.small, m.statement);
    assert!((m.big - m.small) * 5 <= 401, "the transfer: {} - {}", m.big, m.small);
    assert!(m.big <= 150 && m.statement <= 170, "open() {}, the statement {}", m.big, m.statement);
}

/// The same on the 3.5". Before: open() 320, one line 51 (269); the
/// statement 344. As built: 109, 62 (47); 124.
#[test]
fn a_12_8_kb_read_transfers_five_times_faster_on_the_3_5() {
    let m = read_12k8(true);
    eprintln!("12.8 KB, 3.5\": open() {} frames, one line {}, transfer {}; statement {}", m.big, m.small, m.big - m.small, m.statement);
    assert!((m.big - m.small) * 5 <= 269, "the transfer: {} - {}", m.big, m.small);
    assert!(m.big <= 120 && m.statement <= 135, "open() {}, the statement {}", m.big, m.statement);
}

/// Universal newlines through pd_newlines (trackread: it scans for the
/// first CR, then converts from there): CR LF and a lone CR become LF, an
/// LF alone stays, a CR as the last byte, a CR LF split across a block
/// boundary (511, 512), and a first CR deep in a file after a long run
/// with none; on each drive, and a file with no CR at all unchanged.
#[test]
fn universal_newlines_hold_across_blocks_and_from_the_first_cr() {
    let mut deep = vec![b'x'; 1500];
    deep[511] = b'\r';
    deep[512] = b'\n';
    deep[1200] = b'\r';
    deep[1300] = b'\r';
    deep[1301] = b'\r';
    deep[1302] = b'\n';
    deep[1499] = b'\r';
    let want = |b: &[u8]| -> String {
        let s = String::from_utf8(b.to_vec()).unwrap();
        s.replace("\r\n", "\n").replace('\r', "\n")
    };
    // (the text less its LFs, as Python: a literal, or 'x' * n for deep's)
    let rest = |w: &str| -> String {
        let r = w.replace('\n', "");
        if r.bytes().all(|b| b == b'x') { format!("'x' * {}", r.len()) } else { format!("{r:?}") }
    };
    let files: Vec<(&str, Vec<u8>)> = vec![("a.txt", b"a\r\nb\rc\n\rd\r".to_vec()), ("deep.txt", deep), ("lf.txt", b"one\ntwo\n".to_vec())];
    for three in [false, true] {
        let nodes: Vec<_> = files.iter().map(|(n, b)| honeycrisp::prodos::Node::File(n.to_string(), b.clone())).collect();
        let img = vol(&nodes, "NL", three);
        let mut r = with_disks(&[(0, &img)]);
        for (n, b) in &files {
            let w = want(b);
            let nl: Vec<usize> = w.char_indices().filter(|c| c.1 == '\n').map(|c| c.0).collect();
            let out = say(&mut r, &format!("t = open('{n}').read(); print(len(t), t.count(chr(13)), [i for i, c in enumerate(t) if c == chr(10)], t.replace(chr(10), '') == {})", rest(&w)), 6000).0;
            assert_eq!(out, format!("{} 0 {:?} True\n", w.len(), nl), "{n}, 3.5\": {three}");
        }
        assert_eq!(r.disks_unchanged(), Ok(()));
    }
}

/// Track reads: the track buffer is one disk session's. On each drive, a
/// file read, then a lookup that ends its session on the directory's
/// track (a name not there), then the disk swapped for another of the
/// same volume name and layout whose f.txt is shorter and of other bytes:
/// the next read is the new disk's (a buffer kept from the session before
/// would give the old directory entry's length). Then a reset in the
/// middle of a long read, the first disk back in: its bytes again.
#[test]
fn a_swapped_disk_is_read_fresh_after_a_track_read_and_a_reset() {
    let mk = |c: char, n: usize, three: bool| {
        let f: String = (0..n).map(|i| if i % 60 == 59 { '\n' } else { c }).collect();
        let long: String = (0..20_000).map(|i| if i % 50 == 49 { '\n' } else { c }).collect();
        vol(&[file("f.txt", &f), file("long.txt", &long)], "SAME", three)
    };
    for three in [false, true] {
        let (a, b) = (mk('a', 300, three), mk('b', 200, three));
        let mut r = with_disks(&[(0, &a)]);
        let read = "t = open('f.txt').read(); print(len(t), sorted(set(t)))";
        assert_eq!(say(&mut r, read, 4000).0, "300 ['\\n', 'a']\n", "3.5\": {three}");
        assert!(say(&mut r, "open('nope.txt')", 4000).0.starts_with("FileNotFoundError"));
        r.insert_disk_at(0, &b).unwrap();
        assert_eq!(say(&mut r, read, 4000).0, "200 ['\\n', 'b']\n", "swapped, 3.5\": {three}");
        r.type_line("t = open('long.txt').read()");
        let spinning = |r: &Repl| if three { r.m.sys.iwm.drives35[0].motor_on() } else { r.m.sys.iwm.motor_on() };
        let mut n = 0;
        while !spinning(&r) && n < 300 {
            r.m.run_frame();
            n += 1;
        }
        r.frames(30);
        assert!(spinning(&r), "mid-read, 3.5\": {three}");
        r.m.reset();
        back_at_prompt(&mut r);
        r.frames(2);
        r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
        r.sync();
        r.insert_disk_at(0, &a).unwrap();
        assert_eq!(say(&mut r, read, 4000).0, "300 ['\\n', 'a']\n", "after the reset, 3.5\": {three}");
        assert_eq!(r.m.sys.iwm.unchanged(&[(0, &a)]), Ok(()), "nothing written; the disk in is the first");
    }
}

//! T7b U11, the milestone (#99): a module written on the machine with
//! open('w'), a program saved with save(), a reset, then `import` from the
//! disk, matching CPython on the same two files. On each drive (the 5.25"
//! in slot 6 and the 3.5" in slot 5), plain and under torture. The disk
//! then goes to two checkers that aren't ours: prodos.rs's check(), and
//! ProDOS 8 itself (GS/OS 6.0.4's P8 and BASIC.SYSTEM), whose CAT and
//! VERIFY are read off the text screen. That part needs `roms/rom01.bin`
//! and `roms/gsos604_System.Disk.po` (skipped without them, failed under
//! TS_GATE=1).

use honeycrisp::cpu::Bus;
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::threadsnake::Repl;
use std::process::Command;

/// Written on the machine, a line at a time, by `f.write()` at the REPL.
const SHAPES: &str = "\
class Rect:
    def __init__(self, w, h):
        if w < 0 or h < 0:
            raise ValueError('negative side')
        self.w = w
        self.h = h
    def area(self):
        return self.w * self.h
    def kind(self):
        return 'rect'
    def __str__(self):
        return self.kind() + ' ' + str(self.w) + 'x' + str(self.h)
class Square(Rect):
    def __init__(self, s):
        super().__init__(s, s)
    def kind(self):
        return 'square'
def evens(n):
    for i in range(n):
        if i % 2 == 0:
            yield i
";

/// Put in the program buffer and saved with save('mine').
const MINE: &str = "\
import shapes
def tally(items):
    seen = {}
    for s in items:
        seen[s.kind()] = seen.get(s.kind(), 0) + s.area()
    return seen
items = [shapes.Rect(3, 4), shapes.Square(5), shapes.Rect(2, 7)]
for s in items:
    print(s, s.area())
t = tally(items)
for k in sorted(t):
    print(k, t[k])
print(list(shapes.evens(10)))
try:
    shapes.Square(-1)
except ValueError as e:
    print('refused:', e)
print('total', sum(s.area() for s in items))
";

/// The same two files under CPython, `import mine` in their folder.
fn cpython() -> String {
    let dir = std::env::temp_dir().join(format!("ts-milestone-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shapes.py"), SHAPES).unwrap();
    std::fs::write(dir.join("mine.py"), MINE).unwrap();
    let out = Command::new("sh").args(["-c", "ulimit -t 20; exec python3 -B -E -s -c 'import mine'"]).current_dir(&dir).output().expect("python3");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "CPython: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Run until a new `>>> ` (after a reset, which turns the serial copy
/// off, on the screen's last line). As tests/threadsnake_oracle.rs's.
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
            if last.starts_with(">>> ") && last[4..].trim_matches([' ', '`']).is_empty() {
                return;
            }
        }
    }
    panic!("no prompt after the reset");
}

fn disk_now(r: &mut Repl, big: bool) -> Vec<u8> {
    if big {
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image()
    } else {
        r.m.sys.iwm.disks[0].as_ref().unwrap().to_image()
    }
}

fn file_on(img: &[u8], path: &str) -> Option<Vec<u8>> {
    let v = honeycrisp::prodos::Volume::new(img);
    v.lookup(path).map(|e| v.read(&e))
}

/// The cycle on a fresh volume MINE; the disk afterwards.
fn milestone(big: bool, torture: bool) -> Vec<u8> {
    use honeycrisp::prodos::{build, BLOCKS_140K, BLOCKS_800K};
    let want = cpython();
    let blank = build(&[], "MINE", if big { BLOCKS_800K } else { BLOCKS_140K }).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &blank).unwrap();
    if big {
        assert!(r.m.sys.iwm.drives35[0].disk.is_some() && r.m.sys.iwm.disks[0].is_none(), "the 3.5\" drive's");
    } else {
        assert!(r.m.sys.iwm.disks[0].is_some() && r.m.sys.iwm.drives35[0].disk.is_none(), "the 5.25\" drive's");
    }
    if torture {
        r.torture();
    }
    let say = |r: &mut Repl, l: &str| r.exec(l, 20000).unwrap().text;
    // The module, written on the machine.
    assert_eq!(say(&mut r, "f = open('shapes.py', 'w')"), "");
    for line in SHAPES.lines() {
        assert_eq!(say(&mut r, &format!("n = f.write({:?})", format!("{line}\n"))), "", "{line}");
    }
    assert_eq!(say(&mut r, "f.close()"), "");
    // The program, run, then saved.
    r.load_program(MINE).unwrap();
    assert_eq!(r.exec("run()", if torture { 60000 } else { 3000 }).unwrap().text, want, "run() is CPython's");
    assert_eq!(say(&mut r, "save('mine')"), "", "save prints nothing");
    let img = disk_now(&mut r, big);
    let rep = honeycrisp::prodos::check(&img);
    assert!(rep.ok() && rep.leaks.is_empty(), "{:?} leaks {:?}", rep.errors, rep.leaks);
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap().replace('\r', "\n");
    assert_eq!(file_on(&img, "shapes.py").map(text).as_deref(), Some(SHAPES), "the module as written");
    assert_eq!(file_on(&img, "mine.py").map(text).as_deref(), Some(MINE), "the program as saved");
    // A reset, then the program from the disk.
    r.m.reset();
    back_at_prompt(&mut r);
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    if torture {
        r.torture();
    }
    r.sync();
    let got = r.exec("import mine", if torture { 60000 } else { 20000 }).unwrap();
    assert_eq!(got.text, want, "imported, it's CPython's");
    eprintln!("big {big} torture {torture}: import in {} frames", got.frames);
    let flags = r.m.sys.read(honeycrisp::rom::TS_FLAGS as u32);
    assert_eq!(flags & honeycrisp::rom::TS_TORTURE != 0, torture, "torture as asked, to the end");
    let after = disk_now(&mut r, big);
    assert!(after == img, "import wrote nothing");
    img
}

// ---- ProDOS 8, the independent checker ----

/// The ProDOS directory entries of the directory at `key`: (offset, name).
fn entries(img: &[u8], key: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let (mut blk, mut first) = (key, true);
    while blk != 0 {
        for s in 0..13 {
            if first && s == 0 {
                continue;
            }
            let o = blk * 512 + 4 + s * 39;
            if img[o] >> 4 != 0 {
                out.push((o, String::from_utf8_lossy(&img[o + 1..o + 1 + (img[o] & 15) as usize]).into_owned()));
            }
        }
        first = false;
        blk = img[blk * 512 + 2] as usize | (img[blk * 512 + 3] as usize) << 8;
    }
    out
}

/// A copy of System.Disk whose root PRODOS entry is SYSTEM/P8's (storage
/// type, key block, blocks used, eof), so its boot blocks load ProDOS 8,
/// which runs BASIC.SYSTEM (the verifier's method, mailbox #3.4).
fn p8_disk(sys: &[u8]) -> Vec<u8> {
    let mut img = sys.to_vec();
    let root = entries(&img, 2);
    let at = |n: &str| root.iter().find(|e| e.1 == n).unwrap_or_else(|| panic!("{n} on System.Disk")).0;
    let system = at("SYSTEM");
    let sysd = img[system + 0x11] as usize | (img[system + 0x12] as usize) << 8;
    let p8 = entries(&img, sysd).into_iter().find(|e| e.1 == "P8").expect("SYSTEM/P8").0;
    let d = at("PRODOS");
    let fields: Vec<u8> = img[p8 + 0x10..p8 + 0x18].to_vec();
    img[d + 0x10..d + 0x18].copy_from_slice(&fields);
    img[d] = (img[p8] & 0xF0) | (img[d] & 15);
    img
}

fn text_screen(m: &Machine) -> String {
    (0..24)
        .map(|r| {
            let base = honeycrisp::video::text_addr(false, r);
            // (BASIC.SYSTEM's 40 columns: main memory, E0)
            (0..40)
                .map(|c| {
                    let b = m.sys.mem.slow[base + c] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

fn type_keys(m: &mut Machine, s: &str) {
    for c in s.bytes() {
        while m.sys.adb.kbd & 0x80 != 0 {
            m.run_frame();
        }
        m.sys.adb.key_down(c);
        m.sys.adb.key_up();
        for _ in 0..20 {
            m.run_frame();
        }
    }
}

/// BASIC.SYSTEM's prompt: a line that is `]` and the cursor.
fn at_basic_prompt(m: &Machine) -> bool {
    text_screen(m).lines().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| l.trim_end().trim_end_matches(['_', '`', '\x7F']).trim() == "]")
}

/// Type `cmd` at BASIC.SYSTEM and return the screen once the prompt is back.
fn basic(m: &mut Machine, cmd: &str) -> String {
    type_keys(m, "HOME\r");
    for _ in 0..600 {
        if at_basic_prompt(m) { break; }
        m.run_frame();
    }
    type_keys(m, &format!("{cmd}\r"));
    for _ in 0..1200 {
        m.run_frame();
        if at_basic_prompt(m) {
            for _ in 0..10 { m.run_frame(); }
            return text_screen(m);
        }
    }
    panic!("no prompt after {cmd}:\n{}", text_screen(m))
}

/// ProDOS 8 reads the disk: CAT lists both files as TXT, VERIFY finds
/// each, and (the negative control) VERIFY says so of a file not there.
fn p8_reads(img: &[u8]) {
    let (Ok(rom), Ok(sys)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/gsos604_System.Disk.po")) else {
        honeycrisp::machine::gate_missing("roms/rom01.bin and roms/gsos604_System.Disk.po");
        return;
    };
    let mut m = Machine::new(normalize_rom(rom), 18);
    m.insert_disk(0, &p8_disk(&sys), "p8.po").unwrap();
    m.insert_disk(1, img, "mine.po").unwrap();
    for _ in 0..6000 {
        m.run_frame();
        if at_basic_prompt(&m) { break; }
    }
    assert!(at_basic_prompt(&m), "BASIC.SYSTEM's prompt:\n{}", text_screen(&m));
    let cat = basic(&mut m, "CAT /MINE");
    eprintln!("{cat}");
    for f in ["SHAPES.PY", "MINE.PY"] {
        assert!(cat.lines().any(|l| l.contains(f) && l.contains("TXT")), "CAT lists {f} as TXT:\n{cat}");
    }
    assert!(cat.contains("BLOCKS FREE"), "CAT's footer:\n{cat}");
    assert!(!cat.contains("ERROR"), "{cat}");
    for f in ["SHAPES.PY", "MINE.PY"] {
        let v = basic(&mut m, &format!("VERIFY /MINE/{f}"));
        assert!(!v.contains("ERROR") && !v.contains("NOT FOUND"), "VERIFY {f}:\n{v}");
    }
    let v = basic(&mut m, "VERIFY /MINE/NOPE.PY");
    assert!(v.contains("PATH NOT FOUND"), "the negative control:\n{v}");
}

#[test]
fn milestone_on_the_5_25() {
    let img = milestone(false, false);
    p8_reads(&img);
}

#[test]
fn milestone_on_the_5_25_under_torture() {
    let img = milestone(false, true);
    p8_reads(&img);
}

#[test]
fn milestone_on_the_3_5() {
    let img = milestone(true, false);
    p8_reads(&img);
}

#[test]
fn milestone_on_the_3_5_under_torture() {
    let img = milestone(true, true);
    p8_reads(&img);
}

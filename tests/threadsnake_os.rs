//! The `os` module (2026-10-18, Maddy's agent run): `os.listdir(path='/')`
//! lists a ProDOS directory by the names `open()` and `import` take, and
//! `os.sep`. A directory listing has no CPython oracle (the host's folder
//! isn't the disk), so these pin it against disks built here.

use honeycrisp::prodos::{build, Node, BLOCKS_140K, BLOCKS_800K};
use honeycrisp::threadsnake::Repl;

fn file(name: &str, text: &str) -> Node {
    Node::File(name.into(), text.as_bytes().to_vec())
}

/// LIBS: a.txt, my_lib.py (PYNAMES: MY.LIB.PY) and sub/ holding k.txt.
fn libs() -> Vec<u8> {
    build(&[file("a.txt", "a\n"), file("my_lib.py", "X = 1\n"),
            Node::Dir("sub".into(), vec![file("k.txt", "k\n")])], "LIBS", BLOCKS_140K).unwrap()
}

fn say(r: &mut Repl, line: &str) -> String {
    r.exec(line, 20_000).unwrap().text
}

/// The root's name map's text replaced (as tests/threadsnake_oracle.rs's
/// set_map: a seedling, 512 bytes at most).
fn set_root_map(img: &mut [u8], text: &[u8]) {
    let e = (1..13).map(|s| 2 * 512 + 4 + 39 * s)
        .find(|&e| img[e] >> 4 != 0 && img[e + 1..e + 1 + (img[e] & 15) as usize] == *b"PYNAMES")
        .expect("a name map");
    let key = img[e + 0x11] as usize | (img[e + 0x12] as usize) << 8;
    img[key * 512..key * 512 + 512].fill(0);
    img[key * 512..key * 512 + text.len()].copy_from_slice(text);
    img[e + 0x15..e + 0x18].copy_from_slice(&(text.len() as u32).to_le_bytes()[..3]);
}

/// The agent's case: a program saved by save() (PYNAMES keeps its case,
/// 'BOIDS.py') is listed by that name, beside the disk's own files and
/// folder, and each name listed is one open() and import take.
fn lists_a_disk(torture: bool) {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs()).unwrap();
    if torture { r.torture(); }
    assert_eq!(say(&mut r, "save('BOIDS', 'def main():\\n    print(\"boids\")\\n')"), "");
    assert_eq!(say(&mut r, "import os"), "");
    assert_eq!(say(&mut r, "print(sorted(os.listdir('/')))"), "['BOIDS.py', 'a.txt', 'my_lib.py', 'sub']\n");
    assert_eq!(say(&mut r, "print(sorted(os.listdir()))"), "['BOIDS.py', 'a.txt', 'my_lib.py', 'sub']\n", "path='/' by default");
    assert_eq!(say(&mut r, "print(len(os.listdir('/')), type(os.listdir('/')).__name__)"), "4 list\n");
    assert_eq!(say(&mut r, "print(os.listdir('sub'), os.listdir('/sub'), os.listdir('/LIBS/sub'), os.listdir('sub/'))"),
               "['k.txt'] ['k.txt'] ['k.txt'] ['k.txt']\n", "a folder, by any path to it");
    assert_eq!(say(&mut r, "print(sorted(os.listdir('/LIBS')) == sorted(os.listdir('/')))"), "True\n", "the root by its volume's name");
    assert_eq!(say(&mut r, "print([len(open(n).read()) for n in sorted(os.listdir('/')) if n != 'sub'])"), "[31, 2, 6]\n", "each opens by its listed name");
    assert_eq!(say(&mut r, "import BOIDS; BOIDS.main()"), "boids\n", "a saved program runs by import NAME");
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off");
}

#[test]
fn listdir_lists_a_disk_by_the_names_open_takes() {
    lists_a_disk(false);
}

#[test]
fn listdir_lists_a_disk_under_torture() {
    lists_a_disk(true);
}

/// CPython's errors: a missing path FileNotFoundError, a file OSError
/// [Errno 20] (CPython's NotADirectoryError; the deviations doc's mapping,
/// as a directory's [Errno 21]), no disk [Errno 19], as a write's; a non-str
/// path TypeError. Nothing written.
#[test]
fn listdir_raises_cpythons_errors() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs()).unwrap();
    assert_eq!(say(&mut r, "import os"), "");
    assert_eq!(say(&mut r, "os.listdir('nodir')"), "FileNotFoundError: [Errno 2] No such file or directory: 'nodir'\n");
    assert_eq!(say(&mut r, "os.listdir('sub/nodir')"), "FileNotFoundError: [Errno 2] No such file or directory: 'sub/nodir'\n");
    assert_eq!(say(&mut r, "os.listdir('a.txt')"), "OSError: [Errno 20] Not a directory: 'a.txt'\n");
    assert_eq!(say(&mut r, "os.listdir('a.txt/x')"), "FileNotFoundError: [Errno 2] No such file or directory: 'a.txt/x'\n");
    assert_eq!(say(&mut r, "os.listdir(5)"), "TypeError: expected str, bytes or os.PathLike object, not int\n");
    assert_eq!(say(&mut r, "os.listdir('/', 1)"), "TypeError: listdir expected at most 1 argument, got 2\n");
    r.load_program("import os\ntry:\n    os.listdir('nodir')\nexcept OSError as e:\n    print(type(e).__name__)\n").unwrap();
    assert_eq!(say(&mut r, "run()"), "FileNotFoundError\n");
    assert_eq!(r.disks_unchanged(), Ok(()));
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off after each error");
    let mut r = Repl::boot().unwrap();
    assert_eq!(say(&mut r, "import os"), "", "os needs no disk to import");
    assert_eq!(say(&mut r, "os.listdir()"), "OSError: [Errno 19] no disk in drive: '/'\n");
    assert_eq!(say(&mut r, "os.listdir('x')"), "OSError: [Errno 19] no disk in drive: 'x'\n");
}

/// '.' and None are the root, as CPython's current directory; os.sep is '/'.
#[test]
fn listdir_takes_dot_and_none_and_os_has_sep() {
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&libs()).unwrap();
    assert_eq!(say(&mut r, "import os; print(os.sep, sorted(os.listdir('.')) == sorted(os.listdir(None)) == sorted(os.listdir()))"), "/ True\n");
    assert_eq!(say(&mut r, "print(os.listdir, os.listdir.__name__)"), "<built-in function listdir> listdir\n");
    assert_eq!(say(&mut r, "help(os.listdir)"),
               "Help on built-in function listdir in module os:\nlistdir(path='/', /) -- the names in folder path, a list: each one open() and import take\n");
}

/// A folder without a name map (made by hand; here a map of another
/// version, which is none) lists its ProDOS names, which open() takes by
/// the default spelling; the map's own file is a file there.
#[test]
fn a_folder_without_a_map_lists_its_prodos_names() {
    let mut img = libs();
    set_root_map(&mut img, b"THREADSNAKE NAMES 2\r");
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert_eq!(say(&mut r, "import os; l = sorted(os.listdir('/')); print(l)"), "['A.TXT', 'MY.LIB.PY', 'PYNAMES', 'SUB']\n");
    assert_eq!(say(&mut r, "print(open('MY.LIB.PY').read(), end=''); print(os.listdir('SUB'))"), "X = 1\n['k.txt']\n");
}

/// Where a folder has a map, the map alone decides (docs/threadsnake-disks.md):
/// an entry it doesn't list has no name there, and isn't listed; its
/// ProDOS names match the entries' without regard to case.
#[test]
fn a_map_lists_only_the_names_it_gives() {
    let mut img = libs();
    set_root_map(&mut img, b"THREADSNAKE NAMES 1\rAlpha.txt a.txt\rsub SUB\r");
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert_eq!(say(&mut r, "import os; print(os.listdir('/'), open('Alpha.txt').read(), end='')"), "['Alpha.txt', 'sub'] a\n");
}

/// A 3.5" volume by '/NAME', with the 5.25" disk the root.
#[test]
fn listdir_reaches_another_volume_by_name() {
    let three = build(&[file("t.py", "T = 3\n"), Node::Dir("pics".into(), vec![])], "THREE", BLOCKS_800K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &libs()).unwrap();
    r.insert_disk_at(0, &three).unwrap();
    assert_eq!(say(&mut r, "import os; print(sorted(os.listdir('/THREE')), os.listdir('/three/pics'), len(os.listdir('/')))"), "['pics', 't.py'] [] 3\n");
}

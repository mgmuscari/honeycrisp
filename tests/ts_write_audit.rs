//! T7b U12: the write path's audit fixes (mailbox #101, #102;
//! docs/audits/threadsnake-t7b-write-path.md).
//! - A1: every directory walk the writer makes checks the chain (next
//!   inside the volume, not the bitmap or the other kind of directory
//!   block, prev the block it came from): $27, nothing written. Plain
//!   reads keep T7a's tolerance (#104).
//! - A5: a full disk doesn't stay full. save() refuses up front, and a
//!   close after ENOSPC frees what the handle took, behind the identity
//!   check.
//! - A3: a Disk II swapped mid-write says the disk changed, not Errno 5.

use honeycrisp::prodos::{build, check, Node, Volume, BLOCKS_140K, BLOCKS_800K};
use honeycrisp::threadsnake::Repl;

const EIO: &str = "OSError: [Errno 5] Input/output error";
const NOSPC: &str = "OSError: [Errno 28] No space left on device\n";
const SWAP: &str = "OSError: the disk was changed while a file was open for writing\n";

fn say(r: &mut Repl, l: &str) -> String {
    r.exec(l, 20000).unwrap().text
}

fn img_of(r: &mut Repl, big: bool) -> Vec<u8> {
    if big {
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image()
    } else {
        r.m.sys.iwm.disks[0].as_ref().unwrap().to_image()
    }
}

fn boot(img: &[u8]) -> Repl {
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, img).unwrap();
    r
}

fn word(img: &[u8], blk: usize, off: usize) -> usize {
    img[blk * 512 + off] as usize | (img[blk * 512 + off + 1] as usize) << 8
}

fn set_word(img: &mut [u8], blk: usize, off: usize, v: usize) {
    img[blk * 512 + off] = v as u8;
    img[blk * 512 + off + 1] = (v >> 8) as u8;
}

fn files(n: usize, len: usize) -> Vec<Node> {
    (0..n).map(|i| Node::File(format!("f{i}.txt"), vec![b'a' + (i % 26) as u8; len])).collect()
}

// ---- A1 ----

/// The auditor's h1: the root's block 2 full, its next pointer aimed at
/// the bitmap. Before U12 a create wrote its entry into the bitmap and a
/// later write overwrote eight files.
#[test]
fn a1_a_root_chain_into_the_bitmap_is_refused_with_nothing_written() {
    let mut img = build(&files(11, 3000), "THREE", BLOCKS_800K).unwrap();
    let bm = word(&img, 2, 4 + 0x23);
    assert!(Volume::new(&img).entries(2).len() >= 12, "block 2 full");
    set_word(&mut img, 2, 2, bm);
    let mut r = boot(&img);
    assert!(say(&mut r, "f = open('/THREE/new.txt', 'w')").starts_with(EIO));
    assert!(img_of(&mut r, true) == img, "nothing written");
    // #104: reads keep T7a's tolerance, to get files off damaged media
    for i in [0, 5, 10] {
        assert_eq!(say(&mut r, &format!("print(len(open('/THREE/f{i}.txt').read()))")), "3000\n", "f{i} reads");
    }
    // The auditor's second step: f0 is in block 2, found before the bad
    // link, so its 'w' is a write like any other, and the bitmap is the
    // disk's own, so no other file is touched.
    assert_eq!(say(&mut r, "g = open('/THREE/f0.txt', 'w')"), "");
    assert_eq!(say(&mut r, "n = g.write('Q' * 20000)"), "");
    assert_eq!(say(&mut r, "g.close()"), "");
    let after = img_of(&mut r, true);
    let v = Volume::new(&after);
    for i in 1..11 {
        let e = v.entries(2).into_iter().find(|e| e.name == format!("F{i}.TXT")).unwrap();
        assert_eq!(v.read(&e), vec![b'a' + i as u8; 3000], "f{i} intact");
    }
}

/// One bit: block 2's next pointer 3 becomes 7, a file's block.
#[test]
fn a1_a_one_bit_flip_in_a_next_pointer_is_refused_with_nothing_written() {
    let mut img = build(&files(20, 600), "FLIP", BLOCKS_140K).unwrap();
    assert_eq!(word(&img, 2, 2), 3);
    set_word(&mut img, 2, 2, 7);
    let mut r = boot(&img);
    assert!(say(&mut r, "f = open('new.txt', 'w')").starts_with(EIO));
    assert_eq!(say(&mut r, "print(open('f0.txt').read()[:3])"), "aaa\n", "a read keeps T7a's tolerance (#104)");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0, "nothing written");
}

/// #104: a broken prev link (block 3's, the chain otherwise whole) is
/// refused to the writer, and plain reads past it keep T7a's tolerance.
#[test]
fn a1_a_broken_prev_link_refuses_writes_and_still_reads() {
    let mut img = build(&files(20, 600), "PREV", BLOCKS_140K).unwrap();
    assert_eq!(word(&img, 2, 2), 3);
    let in3 = Volume::new(&img).entries(3).into_iter().find(|e| e.name.starts_with('F')).unwrap().name.to_ascii_lowercase();
    set_word(&mut img, 3, 0, 9);
    assert!(!check(&img).ok(), "check() sees it");
    let mut r = boot(&img);
    assert_eq!(say(&mut r, &format!("print(len(open('{in3}').read()))")), "600\n", "{in3}, in block 3, reads");
    assert!(say(&mut r, "f = open('new.txt', 'w')").starts_with(EIO), "a create walks the chain: refused");
    assert!(say(&mut r, &format!("f = open('{in3}', 'w')")).starts_with(EIO), "a 'w' found past the bad link: refused");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0, "nothing written");
}

/// A subfolder's chain into the volume directory, its prev link forged to
/// match: the reader's prev rule passes it, so pw_slot's own rule (a
/// folder's block is past the bitmap) is what refuses. Before U12 the new
/// file's entry went into the root's block 3.
#[test]
fn a1_a_folder_chain_into_the_volume_directory_is_refused() {
    let mut img = build(&[Node::Dir("sub".into(), files(11, 10))], "SUBV", BLOCKS_140K).unwrap();
    let sub = Volume::new(&img).lookup("sub").unwrap().key;
    assert_eq!(word(&img, sub, 2), 0, "one block");
    assert_eq!(Volume::new(&img).entries(sub).len(), 12, "full, with its PYNAMES");
    set_word(&mut img, sub, 2, 3);
    set_word(&mut img, 3, 0, sub);
    let mut r = boot(&img);
    assert_eq!(say(&mut r, "print(len(open('sub/f3.txt').read()))"), "10\n", "the folder still reads");
    let out = say(&mut r, "f = open('sub/new.txt', 'w')");
    assert!(out.starts_with(EIO), "{out}");
    assert_eq!(r.m.sys.iwm.nibbles_written, 0, "nothing written");
}

// ---- A5 ----

/// A 140K disk with exactly `free` blocks free: old.txt (3,000 bytes) and
/// a filler.
fn nearly_full(free: usize, blocks: usize) -> Vec<u8> {
    for n in (0..blocks * 512).step_by(512) {
        let img = build(&[Node::File("old.txt".into(), vec![b'o'; 3000]), Node::File("fill.dat".into(), vec![b'f'; n])], "FULL", blocks).unwrap();
        let f = Volume::new(&img).free_blocks();
        if f == free {
            return img;
        }
        if f < free {
            break;
        }
    }
    panic!("no filler leaves {free} free");
}

fn intact(img: &[u8]) {
    let v = Volume::new(img);
    assert_eq!(v.read(&v.lookup("old.txt").unwrap()), vec![b'o'; 3000], "old.txt intact");
    let fill = v.read(&v.lookup("fill.dat").unwrap());
    assert!(fill.iter().all(|&b| b == b'f'), "the filler intact");
}

fn clean(img: &[u8]) {
    let rep = check(img);
    assert!(rep.ok() && rep.leaks.is_empty(), "errors {:?} leaks {:?}", rep.errors, rep.leaks);
}

/// h5: a create, an append and a replace each run out of room, and the
/// close gives the space back: 10 free before, 10 after.
fn full_disk_gives_back(big: bool) {
    let blocks = if big { BLOCKS_800K } else { BLOCKS_140K };
    let img = nearly_full(10, blocks);
    for (how, open) in [("create", "f = open('new.txt', 'w')"), ("append", "f = open('old.txt', 'a')"), ("replace", "f = open('old.txt', 'w')")] {
        let mut r = boot(&img);
        assert_eq!(say(&mut r, open), "", "{how}");
        assert_eq!(say(&mut r, "f.write('y' * 8000)"), NOSPC, "{how}");
        assert_eq!(say(&mut r, "f.close()"), NOSPC, "{how}: the close still says why");
        let after = img_of(&mut r, big);
        assert_eq!(Volume::new(&after).free_blocks(), 10, "{how}: the space given back");
        clean(&after);
        intact(&after);
        assert!(Volume::new(&after).lookup("new.txt").is_none(), "{how}: no new file");
    }
}

#[test]
fn a5_a_full_5_25_disk_gets_its_space_back_at_the_close() {
    full_disk_gives_back(false);
}

#[test]
fn a5_a_full_3_5_disk_gets_its_space_back_at_the_close() {
    full_disk_gives_back(true);
}

/// The free behind the identity check: a disk swapped between the error
/// and the close gets nothing written.
#[test]
fn a5_the_close_frees_nothing_on_a_swapped_disk() {
    for big in [false, true] {
        let blocks = if big { BLOCKS_800K } else { BLOCKS_140K };
        let img = nearly_full(10, blocks);
        let other = build(&[Node::File("other.txt".into(), vec![b'x'; 2000])], "OTHER", blocks).unwrap();
        let mut r = boot(&img);
        say(&mut r, "f = open('new.txt', 'w')");
        assert_eq!(say(&mut r, "f.write('y' * 8000)"), NOSPC);
        r.m.insert_disk(0, &other, "other.po").unwrap();
        let n0 = r.m.sys.iwm.nibbles_written;
        let out = say(&mut r, "f.close()");
        assert!(out == NOSPC || out == SWAP, "big {big}: {out}");
        assert!(img_of(&mut r, big) == other, "big {big}: the other disk unchanged");
        if !big {
            assert_eq!(r.m.sys.iwm.nibbles_written, n0, "no nibble to the other disk");
        }
    }
}

/// #107.1: a copy that passes the identity check (same name and stamp,
/// made after the open, so the last block taken is used on it) but on
/// which one of the handle's listed blocks is already free isn't the
/// handle's disk: nothing is freed, nothing written.
#[test]
fn a5_the_close_frees_nothing_when_a_listed_block_is_already_free() {
    let img = nearly_full(10, BLOCKS_140K);
    let mut r = boot(&img);
    say(&mut r, "f = open('new.txt', 'w')");
    assert_eq!(say(&mut r, "f.write('y' * 8000)"), NOSPC);
    let mut copy = img_of(&mut r, false);
    let used = |i: &[u8], k: usize| {
        let map = word(i, 2, 4 + 0x23);
        i[map * 512 + k / 8] & (0x80 >> (k % 8)) == 0
    };
    let taken: Vec<usize> = (0..BLOCKS_140K).filter(|&k| !used(&img, k) && used(&copy, k)).collect();
    assert_eq!(taken.len(), 10, "the handle took the 10");
    let map = word(&copy, 2, 4 + 0x23);
    let k = taken[0];
    copy[map * 512 + k / 8] |= 0x80 >> (k % 8);
    r.m.insert_disk(0, &copy, "copy.po").unwrap();
    let n0 = r.m.sys.iwm.nibbles_written;
    assert_eq!(say(&mut r, "f.close()"), NOSPC);
    assert_eq!(r.m.sys.iwm.nibbles_written, n0, "nothing written");
    assert!(img_of(&mut r, false) == copy, "the copy unchanged");
}

/// A power cut before each block write of the close that frees (the
/// image as it stands there): check() clean, the files intact.
#[test]
fn a5_the_free_at_the_close_is_safe_at_every_power_cut() {
    let img = nearly_full(10, BLOCKS_140K);
    let wblk = {
        let i = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        i.symbols["pd_wblk"]
    };
    let mut r = boot(&img);
    say(&mut r, "f = open('new.txt', 'w')");
    assert_eq!(say(&mut r, "f.write('y' * 8000)"), NOSPC);
    r.type_line("f.close()");
    let tx0 = r.m.sys.scc.b.tx.len();
    let mut cuts = Vec::new();
    for i in 0..400_000_000u64 {
        if ((r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32) == wblk {
            cuts.push(img_of(&mut r, false));
        }
        r.m.cpu.step(&mut r.m.sys);
        if i % 4096 == 0 && r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") {
            break;
        }
    }
    assert!(!cuts.is_empty(), "the close wrote (its bitmap)");
    for (k, c) in cuts.iter().enumerate() {
        let rep = check(c);
        assert!(rep.ok(), "cut {k}: {:?}", rep.errors);
        intact(c);
    }
    let after = img_of(&mut r, false);
    assert_eq!(Volume::new(&after).free_blocks(), 10);
    clean(&after);
}

/// save() counts first: a program that can't fit is refused before
/// anything is allocated or written.
#[test]
fn a5_save_refuses_a_program_that_cannot_fit_before_writing() {
    let img = nearly_full(10, BLOCKS_140K);
    let mut r = boot(&img);
    r.load_program(&"print('a line of the program')\n".repeat(200)).unwrap();
    assert_eq!(say(&mut r, "save('big')"), NOSPC);
    assert_eq!(r.m.sys.iwm.nibbles_written, 0, "nothing written");
    // and one that fits still saves
    r.load_program("print('small')\n").unwrap();
    assert_eq!(say(&mut r, "save('small')"), "");
    let after = img_of(&mut r, false);
    clean(&after);
    intact(&after);
}

// ---- A3 ----

/// A Disk II swapped while a write is under way, at many moments, for a
/// ProDOS disk and a blank one: never Errno 5, always "the disk changed".
#[test]
fn a3_a_5_25_swapped_mid_write_says_the_disk_changed() {
    let a = build(&[Node::File("log.txt".into(), vec![b'l'; 3000])], "MINE", BLOCKS_140K).unwrap();
    let other = build(&[Node::File("other.txt".into(), vec![b'o'; 3000])], "OTHER", BLOCKS_140K).unwrap();
    let blank = vec![0u8; BLOCKS_140K * 512];
    let mut bad = Vec::new();
    for (tag, swap) in [("other", &other), ("blank", &blank)] {
        for k in (0..130).step_by(6) {
            let mut r = boot(&a);
            say(&mut r, "f = open('log.txt', 'a')");
            r.type_line("f.write('m' * 9000)");
            let mut n = 0;
            while !r.m.sys.iwm.motor_on() && n < 2000 {
                r.m.run_frame();
                n += 1;
            }
            for _ in 0..k {
                r.m.run_frame();
            }
            r.m.insert_disk(0, swap, "x.po").unwrap();
            let out = r.exec("", 9000).map(|o| o.text).unwrap_or_else(|e| e);
            if out != SWAP && out != "9000\n" {
                bad.push(format!("{tag} at {k}: {out:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---- hd-writer U2b: the bitmap fence (reviewer #13, verifier #14, lead #16)

/// The floppy twin of verifier #14's PoC: the root's SUB keyed at the
/// bitmap (block 6), a folder's header forged there. Before the fence a
/// create in it wrote its entry into the bitmap and later writes cost
/// files; now it's refused (EIO) with the image byte for byte as it was.
#[test]
fn a_folder_keyed_into_the_bitmap_is_refused_with_nothing_written() {
    let mut nodes = files(4, 3000);
    nodes.push(Node::Dir("sub".into(), vec![Node::File("s.txt".into(), b"s\n".to_vec())]));
    let mut img = build(&nodes, "THREE", BLOCKS_800K).unwrap();
    let bm = word(&img, 2, 4 + 0x23);
    let e = (1..13).map(|s| 2 * 512 + 4 + 39 * s).find(|&e| img[e] >> 4 == 0xD && &img[e + 1..e + 4] == b"SUB").expect("SUB");
    set_word(&mut img, e / 512, e % 512 + 0x11, bm);
    let b = bm * 512;
    img[b..b + 4].fill(0);
    img[b + 4] = 0xE3;
    img[b + 5..b + 8].copy_from_slice(b"SUB");
    img[b + 0x23] = 0x27;
    img[b + 0x24] = 0x0D;
    img[b + 0x2B] = 0;
    let mut r = boot(&img);
    let out = say(&mut r, "f = open('/THREE/sub/new.txt', 'w'); n = f.write('x' * 2000); f.close()");
    assert!(out.starts_with(EIO), "{out}");
    assert!(img_of(&mut r, true) == img, "nothing written");
}

//! Security-audit PoCs (T7b write path). Run: cargo run --release --example audit -- <case>
use honeycrisp::prodos::{build, check, Node, Volume, BLOCKS_140K, BLOCKS_800K};
use honeycrisp::threadsnake::Repl;

fn img_of(r: &mut Repl, drive35: bool) -> Vec<u8> {
    if drive35 { r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image() } else { r.m.sys.iwm.disks[0].as_ref().unwrap().to_image() }
}
fn say(r: &mut Repl, line: &str) -> String {
    let o = r.exec(line, 20000).map(|o| o.text).unwrap_or_else(|e| format!("EXEC-ERR {e}"));
    println!(">>> {line}\n{o}");
    o
}
fn rd(img: &[u8], path: &str) -> Option<Vec<u8>> { std::panic::catch_unwind(|| { let v = Volume::new(img); v.lookup(path).map(|e| v.read(&e)) }).unwrap_or_else(|_| { println!("  (host reader panicked on {path})"); None }) }
fn report(tag: &str, img: &[u8]) { let r = check(img); println!("[{tag}] check: errors={:?} leaks={}", r.errors, r.leaks.len()); }

/// H2: 'w' over a file whose index reaches another folder's key block (a cross-link).
/// The writer frees it after the swap; the next allocation hands it out and overwrites it.
fn h2() {
    let mut img = build(&[
        Node::File("a.txt".into(), vec![b'A'; 600]),
        Node::Dir("sub".into(), vec![Node::File("keep.txt".into(), b"precious\n".to_vec())]),
    ], "FIVE", BLOCKS_140K).unwrap();
    let v = Volume::new(&img);
    let a = v.lookup("a.txt").unwrap();
    let sub = v.lookup("sub").unwrap();
    println!("a.txt storage {} key {}; sub key {}", a.storage, a.key, sub.key);
    assert_eq!(a.storage, 2);
    let ix = a.key * 512;
    img[ix + 1] = sub.key as u8; img[ix + 257] = (sub.key >> 8) as u8; // a.txt's 2nd data block := SUB's key block
    report("crafted", &img);
    println!("sub/keep.txt before: {:?}", rd(&img, "sub/keep.txt").map(|b| String::from_utf8_lossy(&b).into_owned()));
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    say(&mut r, "print(open('sub/keep.txt').read())");
    say(&mut r, "f = open('a.txt', 'w')");
    say(&mut r, "f.write('x')");
    say(&mut r, "f.close()");
    say(&mut r, "g = open('b.txt', 'w')");
    say(&mut r, "g.write('Z' * 3000)");
    say(&mut r, "g.close()");
    let after = img_of(&mut r, false);
    report("after", &after);
    println!("sub/keep.txt after (host reader): {:?}", rd(&after, "sub/keep.txt").map(|b| String::from_utf8_lossy(&b).into_owned()));
    say(&mut r, "print(open('sub/keep.txt').read())");
    let k = sub.key * 512;
    println!("SUB key block now starts {:02X?} (was a $E folder header)", &after[k..k + 8]);
    let damaged = after[k + 4] >> 4 != 0xE;
    println!("RESULT h2: {}", if damaged { "SUCCESS - folder SUB's key block overwritten by b.txt's data" } else { "not reproduced" });
}

/// H1: the root's block 2 full, its next pointer aimed at the bitmap block (6).
/// pw_slot follows it unchecked and writes the new entry into the bitmap.
fn h1() {
    let mut nodes = vec![];
    for i in 0..11 { nodes.push(Node::File(format!("f{i}.txt"), vec![b'a' + i as u8; 3000])); }
    let mut img = build(&nodes, "THREE", BLOCKS_800K).unwrap();
    let names: Vec<_> = Volume::new(&img).entries(2).iter().map(|e| e.name.clone()).collect();
    println!("root entries: {} {:?}; block 2 next = {}", names.len(), names, img[2 * 512 + 2] as usize | (img[2 * 512 + 3] as usize) << 8);
    let bm = img[2 * 512 + 4 + 0x23] as usize | (img[2 * 512 + 4 + 0x24] as usize) << 8;
    println!("bitmap block {bm}; bitmap bytes 0..12 {:02X?}", &img[bm * 512..bm * 512 + 12]);
    img[2 * 512 + 2] = bm as u8; img[2 * 512 + 3] = (bm >> 8) as u8;
    report("crafted", &img);
    let before = img.clone();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &img).unwrap();
    say(&mut r, "f = open('/THREE/new.txt', 'w')");
    say(&mut r, "f.write('hello')");
    say(&mut r, "f.close()");
    let after = img_of(&mut r, true);
    println!("bitmap bytes 0..48 before {:02X?}\n                     after  {:02X?}", &before[bm * 512..bm * 512 + 48], &after[bm * 512..bm * 512 + 48]);
    report("after", &after);
    // now a second write: does it get handed blocks that f0..f10 own?
    say(&mut r, "g = open('/THREE/f0.txt', 'w')");
    say(&mut r, "g.write('Q' * 20000)");
    say(&mut r, "g.close()");
    let after2 = img_of(&mut r, true);
    report("after2", &after2);
    let mut lost = vec![];
    for i in 1..11 { let want = vec![b'a' + i as u8; 3000]; if rd(&after2, &format!("f{i}.txt")).as_deref() != Some(&want[..]) { lost.push(i); } }
    println!("files f1..f10 whose bytes changed: {lost:?}");
    let bmchanged = before[bm * 512..bm * 512 + 512] != after[bm * 512..bm * 512 + 512];
    println!("RESULT h1: bitmap written by entry = {bmchanged}; other files clobbered = {}", !lost.is_empty());
}

fn main() {
    let c = std::env::args().nth(1).unwrap_or_default();
    match c.as_str() { "h1" => h1(), "h2" => h2(), _ => eprintln!("cases: h1 h2") }
}

//! Debug aid: find where GS/OS keeps the pointer position by moving the
//! mouse in known steps and diffing RAM.
use honeycrisp::machine::{normalize_rom, Machine};

fn snap(m: &Machine) -> Vec<u8> {
    let mut v = m.sys.mem.fast[..0x2_0000].to_vec();
    v.extend_from_slice(&m.sys.mem.slow);
    v
}
fn word(v: &[u8], i: usize) -> i32 { (v[i] as i32) | (v[i + 1] as i32) << 8 }
fn name(i: usize) -> String {
    if i < 0x2_0000 { format!("{:02X}:{:04X}", i >> 16, i & 0xFFFF) } else { format!("{:02X}:{:04X}", 0xE0 + ((i - 0x2_0000) >> 16), i & 0xFFFF) }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    for _ in 0..8000 { m.run_frame(); }
    // Three snapshots: before, after +x steps, after +y steps.
    let s0 = snap(&m);
    for _ in 0..20 { m.sys.adb.mouse_move(1, 0, false); m.run_frame(); }
    for _ in 0..10 { m.run_frame(); }
    let s1 = snap(&m);
    for _ in 0..20 { m.sys.adb.mouse_move(0, 1, false); m.run_frame(); }
    for _ in 0..10 { m.run_frame(); }
    let s2 = snap(&m);
    for i in 0..s0.len() - 1 {
        let (dx1, dy1) = (word(&s1, i) - word(&s0, i), word(&s2, i) - word(&s1, i));
        if dx1 > 0 && dx1 < 100 && dy1 == 0 {
            // candidate X: grew with x moves, unchanged with y moves
            print!("X? {} {:04X}->{:04X}  ", name(i), word(&s0, i), word(&s1, i));
        }
        if dx1 == 0 && dy1 > 0 && dy1 < 100 && word(&s0, i) < 200 {
            print!("Y? {} {:04X}->{:04X}  ", name(i), word(&s1, i), word(&s2, i));
        }
    }
    println!();
}

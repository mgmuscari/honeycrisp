//! Debug aid: log every change of a fast-RAM byte with the PC that made it.
//! KEYS typed from frame 1800. cargo run --release --example watch -- ROM DISK ADDR_HEX FRAMES
use honeycrisp::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    let w = usize::from_str_radix(&a[3], 16).unwrap();
    let frames: u64 = a[4].parse().unwrap();
    let mut keys: Vec<u8> = std::env::var("KEYS").unwrap_or_default().replace("\\n", "\r").bytes().rev().collect();
    let mut log: Vec<String> = vec![];
    let mut last_frame = u64::MAX;
    while m.sys.frame < frames {
        if m.sys.frame != last_frame {
            last_frame = m.sys.frame;
            if last_frame >= 1800 && last_frame % 20 == 0 && m.sys.adb.kbd & 0x80 == 0 {
                if let Some(k) = keys.pop() { m.sys.adb.key_down(k); m.sys.adb.key_up(); }
            }
        }
        let (pb, pc, before) = (m.cpu.pbr, m.cpu.pc, m.sys.mem.fast[w]);
        let regs = format!("A={:04X} X={:04X} Y={:04X} B={:02X}", m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.dbr);
        m.cpu.step(&mut m.sys);
        let after = m.sys.mem.fast[w];
        if after != before {
            log.push(format!("f{last_frame} {pb:02X}:{pc:04X} {before:02X}->{after:02X} {regs}"));
        }
    }
    let n = log.len();
    println!("{n} changes");
    for l in log.iter().skip(n.saturating_sub(25)) { println!("{l}"); }
}

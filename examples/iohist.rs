//! Debug aid: boot, type keys after a delay, and histogram I/O accesses per
//! window of frames.
//! cargo run --release --example iohist -- ROM DISK FRAMES WINDOW DELAY KEYS
use std::collections::BTreeMap;
use honeycrisp::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    let frames: u64 = a[3].parse().unwrap();
    let window: u64 = a[4].parse().unwrap();
    let delay: u64 = a[5].parse().unwrap();
    let mut keys: Vec<u8> = a[6].replace("\\n", "\r").replace("\\w", "\0").bytes().collect();
    let mut hold = 0u64;
    keys.reverse();
    m.sys.io_log = Some(Vec::new());
    let mut hist: BTreeMap<String, u32> = BTreeMap::new();
    let tr: Option<(u64, u64)> = std::env::var("TRACEIO").ok().map(|v| {
        let (x, y) = v.split_once("..").unwrap();
        (x.parse().unwrap(), y.parse().unwrap())
    });
    for f in 0..frames {
        if let Some((x, y)) = tr {
            if f >= x && f < y {
                m.sys.io_log.as_mut().unwrap().clear();
                m.sys.frame_done = false;
                while !m.sys.frame_done {
                    let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
                    m.cpu.step(&mut m.sys);
                    for (ad, w, r) in m.sys.io_log.as_mut().unwrap().drain(..) {
                        if ad == 0xC000 || ad == 0xC010 { continue; }
                        match w {
                            Some(v) => println!("f{f} {pb:02X}:{pc:04X} {ad:04X}<-{v:02X} A={:04X} X={:04X} Y={:04X}", m.cpu.a, m.cpu.x, m.cpu.y),
                            None => println!("f{f} {pb:02X}:{pc:04X} {ad:04X}->{r:02X} A={:04X} X={:04X} Y={:04X}", m.cpu.a, m.cpu.x, m.cpu.y),
                        }
                    }
                }
                continue;
            }
        }
        if f >= delay && f >= hold && f % 20 == 0 && m.sys.adb.kbd & 0x80 == 0 {
            match keys.pop() {
                Some(0) => hold = f + 600,
                Some(k) => { m.sys.adb.key_down(k); m.sys.adb.key_up(); }
                None => {}
            }
        }
        m.run_frame();
        for (ad, w, _) in m.sys.io_log.as_mut().unwrap().drain(..) {
            *hist.entry(format!("{ad:04X}{}", if w.is_some() { "w" } else { "r" })).or_default() += 1;
        }
        if (f + 1) % window == 0 {
            let mut v: Vec<_> = hist.iter().collect();
            v.sort_by(|x, y| y.1.cmp(x.1));
            let s: Vec<String> = v.iter().take(18).map(|(k, n)| format!("{k}:{n}")).collect();
            println!("[{:>6}] PC={:02X}:{:04X} {}", f + 1, m.cpu.pbr, m.cpu.pc, s.join(" "));
            hist.clear();
        }
    }
    if let Ok(v) = std::env::var("DUMP") {
        let (x, y) = v.split_once("..").unwrap();
        let (x, y) = (u32::from_str_radix(x, 16).unwrap(), u32::from_str_radix(y, 16).unwrap());
        for row in (x..y).step_by(16) {
            let bytes: Vec<String> = (row..row + 16).map(|a| match m.sys.mem.decode(a, false) {
                honeycrisp::mem::Target::Fast(o) => format!("{:02X}", m.sys.mem.fast[o as usize]),
                honeycrisp::mem::Target::Slow(o) => format!("{:02X}", m.sys.mem.slow[o as usize]),
                honeycrisp::mem::Target::Rom(o) => format!("{:02X}", m.sys.mem.rom[o as usize]),
                _ => "..".into(),
            }).collect();
            println!("{row:06X}: {}", bytes.join(" "));
        }
    }
}

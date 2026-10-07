//! Debug aid: run N frames, then histogram PCs and I/O over the next M frames.
//! cargo run --release --example hot -- ROM DISK N M [DISK2]
use std::collections::HashMap;
use honeycrisp::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    if let Some(d) = a.get(5) { m.insert_disk(1, &std::fs::read(d).unwrap(), d).unwrap(); }
    let n: u64 = a[3].parse().unwrap();
    let k: u64 = a[4].parse().unwrap();
    let mut keys: Vec<u8> = std::env::var("KEYS").unwrap_or_default().replace("\\n", "\r").bytes().rev().collect();
    for f in 0..n {
        if f >= 1800 && f % 20 == 0 && m.sys.adb.kbd & 0x80 == 0 {
            if let Some(k) = keys.pop() { m.sys.adb.key_down(k); m.sys.adb.key_up(); }
        }
        m.run_frame();
    }
    let mut pcs: HashMap<u32, u64> = HashMap::new();
    let mut io: HashMap<String, u64> = HashMap::new();
    m.sys.io_log = Some(Vec::new());
    let end = m.sys.frame + k;
    while m.sys.frame < end {
        *pcs.entry((m.cpu.pbr as u32) << 16 | m.cpu.pc as u32).or_default() += 1;
        m.cpu.step(&mut m.sys);
        for (ad, w, r) in m.sys.io_log.as_mut().unwrap().drain(..) {
            let key = match w { Some(v) => format!("{ad:04X}<-{v:02X}"), None => format!("{ad:04X}->{r:02X}") };
            *io.entry(key).or_default() += 1;
        }
    }
    let mut v: Vec<_> = pcs.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    println!("PCs: {}", v.iter().take(40).map(|(p, c)| format!("{:02X}:{:04X}x{c}", p >> 16, p & 0xFFFF)).collect::<Vec<_>>().join(" "));
    let mut w: Vec<_> = io.into_iter().collect();
    w.sort_by(|a, b| b.1.cmp(&a.1));
    println!("IO: {}", w.iter().take(30).map(|(p, c)| format!("{p}x{c}")).collect::<Vec<_>>().join(" "));
    println!("CYA={:02X} SHADOW={:02X} cycles/frame={}", m.sys.cyareg, m.sys.mem.map.shadow, m.cpu.cycles / m.sys.frame.max(1));
    println!("CPU: A={:04X} X={:04X} Y={:04X} S={:04X} D={:04X} B={:02X} P={:02X} E={}", m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.s, m.cpu.d, m.cpu.dbr, m.cpu.p, m.cpu.e);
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
    if std::env::var("TEXT").is_ok() {
        for page2 in [false, true] {
            for r in 0..24 {
                let base = honeycrisp::video::text_addr(page2, r);
                let row: String = (0..40).map(|c| {
                    let b = m.sys.mem.slow[base + c] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                }).collect();
                let aux: String = (0..40).map(|c| {
                    let b = m.sys.mem.slow[0x1_0000 + base + c] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                }).collect();
                println!("{}|{row}|{aux}|", if page2 { 2 } else { 1 });
            }
        }
    }
    let t: usize = std::env::var("TRACE").ok().map_or(0, |v| v.parse().unwrap());
    for _ in 0..t {
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        let op = match m.sys.mem.decode((pb as u32) << 16 | pc as u32, false) {
            honeycrisp::mem::Target::Fast(o) => m.sys.mem.fast[o as usize],
            honeycrisp::mem::Target::Rom(o) => m.sys.mem.rom[o as usize],
            honeycrisp::mem::Target::Slow(o) => m.sys.mem.slow[o as usize],
            _ => 0xEE,
        };
        let line = format!("{pb:02X}:{pc:04X} {op:02X} A={:04X} X={:04X} Y={:04X} S={:04X} D={:04X} B={:02X} P={:02X}",
            m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.s, m.cpu.d, m.cpu.dbr, m.cpu.p);
        m.cpu.step(&mut m.sys);
        let io: Vec<String> = m.sys.io_log.as_mut().unwrap().drain(..).map(|(ad, w, r)| match w {
            Some(v) => format!("{ad:04X}<-{v:02X}"),
            None => format!("{ad:04X}->{r:02X}"),
        }).collect();
        println!("{line} {}", io.join(" "));
    }
}

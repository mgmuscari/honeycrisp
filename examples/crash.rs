//! Debug aid: run until PC reaches a target (default $00:0000), then print
//! the last N instructions with registers and I/O.
//! cargo run --release --example crash -- ROM DISK [N] [TARGET_HEX] [DISK2]
use std::collections::VecDeque;
use iigs::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    if let Some(d) = a.get(5) { m.insert_disk(1, &std::fs::read(d).unwrap(), d).unwrap(); }
    let n: usize = a.get(3).map_or(200, |s| s.parse().unwrap());
    let target = a.get(4).map_or(0, |s| u32::from_str_radix(s, 16).unwrap());
    let mut ring: VecDeque<String> = VecDeque::with_capacity(n);
    m.sys.io_log = Some(Vec::new());
    for i in 0..400_000_000u64 {
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        if ((pb as u32) << 16 | pc as u32) == target && i > 0 {
            println!("hit {target:06X} after {i} instructions, frame {}", m.sys.frame);
            break;
        }
        let op = match m.sys.mem.decode((pb as u32) << 16 | pc as u32, false) {
            iigs::mem::Target::Fast(o) => m.sys.mem.fast[o as usize],
            iigs::mem::Target::Rom(o) => m.sys.mem.rom[o as usize],
            iigs::mem::Target::Slow(o) => m.sys.mem.slow[o as usize],
            _ => 0xEE,
        };
        if op == 0 && pb < 0xFE && std::env::var("BRKSTOP").is_ok() {
            println!("BRK at {pb:02X}:{pc:04X} after {i} instructions, frame {}", m.sys.frame);
            for l in &ring { println!("{l}"); }
            return;
        }
        let line = format!("{pb:02X}:{pc:04X} {op:02X} A={:04X} X={:04X} Y={:04X} S={:04X} D={:04X} B={:02X} P={:02X} E={}",
            m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.s, m.cpu.d, m.cpu.dbr, m.cpu.p, m.cpu.e as u8);
        m.cpu.step(&mut m.sys);
        let io: Vec<String> = m.sys.io_log.as_mut().unwrap().drain(..).map(|(ad, w, r)| match w {
            Some(v) => format!("{ad:04X}<-{v:02X}"),
            None => format!("{ad:04X}->{r:02X}"),
        }).collect();
        if (op == 0x54 || op == 0x44) && ring.back().is_some_and(|l| l.starts_with(&line[..10])) {
            continue; // one entry per block move
        }
        if ring.len() == n { ring.pop_front(); }
        ring.push_back(format!("{line} {}", io.join(" ")));
    }
    for l in ring { println!("{l}"); }
}

//! Debug aid: run until PC reaches a target (default $00:0000), then print
//! the last N instructions with registers and I/O.
//! cargo run --release --example crash -- ROM DISK [N] [TARGET_HEX] [DISK2]
use std::collections::VecDeque;
use honeycrisp::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    if let Some(d) = a.get(5) { m.insert_disk(1, &std::fs::read(d).unwrap(), d).unwrap(); }
    let n: usize = a.get(3).map_or(200, |s| s.parse().unwrap());
    let target = a.get(4).map_or(0, |s| u32::from_str_radix(s, 16).unwrap());
    let mut ring: VecDeque<String> = VecDeque::with_capacity(n);
    m.sys.io_log = Some(Vec::new());
    let mut keys: Vec<u8> = std::env::var("KEYS").unwrap_or_default().replace("\\n", "\r").bytes().rev().collect();
    let watch: Option<usize> = std::env::var("WATCH").ok().map(|v| usize::from_str_radix(&v, 16).unwrap());
    let mut last_frame = 0;
    for i in 0..4_000_000_000u64 {
        if m.sys.frame != last_frame {
            last_frame = m.sys.frame;
            if last_frame >= 1800 && last_frame % 20 == 0 && m.sys.adb.kbd & 0x80 == 0 {
                if let Some(k) = keys.pop() { m.sys.adb.key_down(k); m.sys.adb.key_up(); }
            }
        }
        if m.sys.frame > 32000 { println!("no hit by frame 32000"); return; }
        let before = watch.map(|w| m.sys.mem.fast[w]);
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        if ((pb as u32) << 16 | pc as u32) == target && i > 0 {
            println!("hit {target:06X} after {i} instructions, frame {}", m.sys.frame);
            break;
        }
        let op = match m.sys.mem.decode((pb as u32) << 16 | pc as u32, false) {
            honeycrisp::mem::Target::Fast(o) => m.sys.mem.fast[o as usize],
            honeycrisp::mem::Target::Rom(o) => m.sys.mem.rom[o as usize],
            honeycrisp::mem::Target::Slow(o) => m.sys.mem.slow[o as usize],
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
        if let (Some(w), Some(b)) = (watch, before) {
            if m.sys.mem.fast[w] != b && keys.is_empty() && last_frame > 1900 {
                ring.push_back(format!("{line} {}", io.join(" ")));
                println!("WATCH {w:06X}: {b:02X} -> {:02X} at frame {last_frame}", m.sys.mem.fast[w]);
                for l in ring.iter().rev().take(n).collect::<Vec<_>>().into_iter().rev() { println!("{l}"); }
                return;
            }
        }
        if (op == 0x54 || op == 0x44) && ring.back().is_some_and(|l| l.starts_with(&line[..10])) {
            continue; // one entry per block move
        }
        if ring.len() == n { ring.pop_front(); }
        ring.push_back(format!("{line} {}", io.join(" ")));
    }
    for l in ring { println!("{l}"); }
}

use iigs::adb::modkey::*;
use iigs::machine::{normalize_rom, Machine};
use std::collections::BTreeMap;
fn main() {
    let mut m = Machine::new(normalize_rom(std::fs::read("roms/rom01.bin").unwrap()), 18);
    for _ in 0..120 { m.run_frame(); }
    m.sys.adb.modifiers = CONTROL | COMMAND | OPTION;
    m.reset();
    for _ in 0..30 { m.run_frame(); }
    m.sys.adb.modifiers = 0;
    m.sys.io_log = Some(Vec::new());
    for sec in 0..45u64 {
        let mut io: BTreeMap<(u16, bool), u32> = BTreeMap::new();
        let mut pcs: BTreeMap<u32, u32> = BTreeMap::new();
        for _ in 0..60 {
            m.sys.frame_done = false;
            while !m.sys.frame_done {
                let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                m.cpu.step(&mut m.sys);
                *pcs.entry(pc & 0xFFFF00).or_default() += 1;
                for (a, w, r) in m.sys.io_log.as_mut().unwrap().drain(..) {
                    *io.entry((a, w.is_some())).or_default() += 1;
                    if sec == 43 && a != 0xC030 { match w { Some(v) => print!("{a:04X}<{v:02X} "), None => print!("{a:04X}>{r:02X}@{pc:06X} ") } }
                }
            }
        }
        if sec >= 40 {
            let mut p: Vec<_> = pcs.into_iter().collect(); p.sort_by_key(|x| std::cmp::Reverse(x.1));
            let io: Vec<String> = io.iter().filter(|(_, n)| **n > 0).map(|((a, w), n)| format!("{a:04X}{}{n}", if *w { "w" } else { "r" })).collect();
            println!("t={sec}: pages {:?}\n   io {}", &p[..p.len().min(4)].iter().map(|(a, n)| format!("{a:06X}:{n}")).collect::<Vec<_>>(), io.join(" "));
        }
    }
}

//! Debug aid: does CTRL-C on the latch break a running Applesoft program?
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::pythia_host::*;
fn main() {
    let mut m = Machine::new(normalize_rom(std::fs::read("roms/rom01.bin").unwrap()), 18);
    boot_rom01_to_applesoft(&mut m);
    for k in b"10 GOTO 10\rRUN\r" { enqueue_key(&mut m, *k); for _ in 0..3 { m.run_frame(); } }
    for _ in 0..30 { m.run_frame(); }
    println!("running: PC={:02X}:{:04X}", m.cpu.pbr, m.cpu.pc);
    m.sys.io_log = Some(Vec::new());
    m.sys.adb.key_down(0x03);
    m.sys.adb.key_up();
    for f in 0..20 {
        m.run_frame();
        let reads: Vec<String> = m.sys.io_log.as_mut().unwrap().drain(..).filter(|e| e.0 == 0xC000 || e.0 == 0xC010)
            .take(4).map(|(a, w, r)| format!("{a:04X}{}", w.map_or(format!("->{r:02X}"), |v| format!("<-{v:02X}")))).collect();
        if f < 4 || !reads.is_empty() { println!("frame {f}: kbd={:02X} PC={:02X}:{:04X} {reads:?}", m.sys.adb.kbd, m.cpu.pbr, m.cpu.pc); }
    }
}

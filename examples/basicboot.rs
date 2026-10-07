//! Debug aid: boot ROM 01 to Applesoft via pythia_host, then watch whether it stays there.
use honeycrisp::machine::{normalize_rom, Machine};
fn line(m: &Machine, r: usize) -> String {
    let b = honeycrisp::video::text_addr(false, r);
    (0..40).map(|c| { let x = m.sys.mem.slow[b + c] & 0x7F; if x < 0x20 { (x + 0x40) as char } else { x as char } }).collect()
}
fn main() {
    let rom = normalize_rom(std::fs::read("roms/rom01.bin").unwrap());
    let mut m = Machine::new(rom, 18);
    honeycrisp::pythia_host::boot_rom01_to_applesoft(&mut m);
    for f in [0, 60, 300, 1200, 3000] {
        while m.sys.frame < 1930 + f { m.run_frame(); }
        let rows: Vec<String> = (0..24).map(|r| line(&m, r)).filter(|l| l.trim().len() > 0).collect();
        println!("+{f} frames PC={:02X}:{:04X} | {}", m.cpu.pbr, m.cpu.pc, rows.join(" / "));
    }
}

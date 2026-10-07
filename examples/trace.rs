//! Debug aid: boot a ROM, run N frames, then trace the next instructions
//! and the I/O they touch.  cargo run --release --example trace -- ROM FRAMES [INSNS] [DISK]
use honeycrisp::machine::{normalize_rom, Machine};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rom = normalize_rom(std::fs::read(&a[1]).unwrap());
    let frames: u64 = a[2].parse().unwrap();
    let insns: usize = a.get(3).map_or(40, |s| s.parse().unwrap());
    let mut m = Machine::new(rom, 18);
    if let Some(d) = a.get(4) { m.insert_disk(0, &std::fs::read(d).unwrap(), d).unwrap(); }
    for _ in 0..frames { m.run_frame(); }
    m.sys.io_log = Some(Vec::new());
    for _ in 0..insns {
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        let op = m.sys.mem.decode((pb as u32) << 16 | pc as u32, false);
        m.cpu.step(&mut m.sys);
        let io: Vec<String> = m.sys.io_log.as_mut().unwrap().drain(..).map(|(ad, w, r)| match w {
            Some(v) => format!("{ad:04X}<-{v:02X}"),
            None => format!("{ad:04X}->{r:02X}"),
        }).collect();
        println!("{pb:02X}:{pc:04X} {op:?} A={:04X} X={:04X} Y={:04X} P={:02X} E={} {}",
            m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.p, m.cpu.e as u8, io.join(" "));
    }
}

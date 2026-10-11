//! Debug aid: boot Palimpsest to Threadsnake's `>>>`, run a program with
//! `run()`, print its serial output and the frames it took.
//!   cargo run --release --example tsrun -- FILE.py [FRAMES]
//!   cargo run --release --example tsrun -- -e 'LINE' [FRAMES]   (type a line)
//! TS_TORTURE=1 collects at every allocation (Repl::torture).
//! TS_TRACE=N traces the first N instructions after the line is queued.
//! TS_BOOT=1 prints the frames from power-on to the >>> prompt.
use honeycrisp::cpu::Bus;
use honeycrisp::threadsnake::{screen, Repl};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (line, src) = if a[1] == "-e" { (a[2].clone(), None) } else { ("run()".to_string(), Some(std::fs::read_to_string(&a[1]).unwrap())) };
    let fi = if a[1] == "-e" { 3 } else { 2 };
    let frames: u64 = a.get(fi).map_or(3000, |s| s.parse().unwrap());
    if std::env::var("TS_BOOT").is_ok() {
        let mut m = honeycrisp::machine::Machine::new(honeycrisp::rom::image().unwrap(), 18);
        for f in 1..=600 {
            m.run_frame();
            if screen(&m).iter().any(|l| l.starts_with(">>>")) {
                println!("[boot: {f} frames]");
                return;
            }
        }
    }
    if let Ok(n) = std::env::var("TS_BOOT_TRACE") {
        boot_trace(n.parse().unwrap());
        return;
    }
    let mut r = match Repl::boot() {
        Ok(r) => r,
        Err(e) => { eprintln!("{e}"); std::process::exit(1) }
    };
    if let Some(s) = src { r.load_program(&s).unwrap(); }
    if std::env::var("TS_TORTURE").is_ok() { r.torture(); }
    if let Ok(n) = std::env::var("TS_TRACE") {
        trace(&mut r, &line, n.parse().unwrap());
        return;
    }
    match r.exec(&line, frames) {
        Ok(o) => { print!("{}", o.text); eprintln!("[{} frames]", o.frames); }
        Err(e) => { eprintln!("{e}"); std::process::exit(1) }
    }
}

fn trace(r: &mut Repl, line: &str, n: usize) {
    let m = &mut r.m;
    for (i, c) in line.bytes().chain([b'\r']).enumerate() {
        m.sys.write(0x03B2 + i as u32, c);
    }
    m.sys.write(0x03B1, (line.len() + 1) as u8);
    for _ in 0..n {
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        let op = m.sys.mem.decode((pb as u32) << 16 | pc as u32, false);
        m.cpu.step(&mut m.sys);
        if pb == 0xFE || std::env::var("TS_TRACE_ALL").is_ok() {
            println!("{pb:02X}:{pc:04X} {op:?} A={:04X} X={:04X} Y={:04X} S={:04X} D={:04X} B={:02X} P={:02X} E={}",
                m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.s, m.cpu.d, m.cpu.dbr, m.cpu.p, m.cpu.e as u8);
        }
    }
    println!("{}", screen(m).join("\n"));
}

/// Boot to the monitor, type Y, trace N instructions (all banks).
fn boot_trace(n: usize) {
    let mut m = honeycrisp::machine::Machine::new(honeycrisp::rom::image().unwrap(), 18);
    for _ in 0..150 { m.run_frame(); }
    m.sys.write(0x03B2, b'Y');
    m.sys.write(0x03B3, b'\r');
    m.sys.write(0x03B1, 2);
    let mut on = false;
    for _ in 0..n * 100 {
        let (pb, pc) = (m.cpu.pbr, m.cpu.pc);
        let op = m.sys.mem.decode((pb as u32) << 16 | pc as u32, false);
        m.cpu.step(&mut m.sys);
        on |= pb == 0xFE;
        if on {
            println!("{pb:02X}:{pc:04X} {op:?} A={:04X} X={:04X} Y={:04X} S={:04X} D={:04X} B={:02X} P={:02X} E={}",
                m.cpu.a, m.cpu.x, m.cpu.y, m.cpu.s, m.cpu.d, m.cpu.dbr, m.cpu.p, m.cpu.e as u8);
        }
    }
    println!("{}", screen(&m).join("\n"));
}

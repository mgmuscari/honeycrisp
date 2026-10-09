//! Debug aid: boot GS/OS, put the pointer on the System.Disk icon, click once,
//! and print every mouse-register access ($C024 data, $C027 status) by frame.
//! cargo run --release --example clicktrace -- ROM DISK [HOLD_FRAMES]
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::video::{BORDER_X, BORDER_Y};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let hold: u32 = a.get(3).and_then(|h| h.parse().ok()).unwrap_or(6);
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    for _ in 0..8000 { m.run_frame(); }
    for _ in 0..60 { m.mouse_to(BORDER_X as i32 + 568, BORDER_Y as i32 + 30, false); m.run_frame(); }
    eprintln!("pointer {:?}", m.guest_pointer());
    m.sys.io_log = Some(Vec::new());
    let log = |m: &mut Machine, f: u32| {
        for (addr, w, v) in m.sys.io_log.as_mut().unwrap().drain(..) {
            if matches!(addr, 0xC024 | 0xC027) {
                println!("f{f:3} {} {addr:04X} {v:02X}{}", if w.is_some() { "W" } else { "R" }, if addr == 0xC024 { if v & 0x80 == 0 { "  button DOWN" } else { "" } } else { "" });
            }
        }
    };
    m.sys.adb.mouse_move(0, 0, true);
    for f in 0..hold { m.run_frame(); log(&mut m, f); }
    println!("-- release");
    m.sys.adb.mouse_move(0, 0, false);
    for f in hold..hold + 90 { m.run_frame(); log(&mut m, f); }
}

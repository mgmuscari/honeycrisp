//! Milestones against Apple's own firmware and software. These need files
//! that can't live in the repo (see README): `roms/rom01.bin`, `roms/rom03.bin`,
//! `roms/diag30.po`, `roms/gsos604_System.Disk.po`. Each test skips with a
//! note when its files are missing.
//!
//! Every machine here has an idle Pythia card in slot 4: an installed card
//! that nobody talks to must change nothing (docs/inquiry/ai-card.md).

use honeycrisp::machine::{normalize_rom, Machine};

fn load(rom: &str, disk: &str) -> Option<Machine> {
    let (Ok(r), Ok(d)) = (std::fs::read(rom), std::fs::read(disk)) else {
        honeycrisp::machine::gate_missing(&format!("{rom} and {disk}"));
        return None;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.sys.insert_card(4, Box::new(honeycrisp::slot::pythia::Pythia::new(4))).unwrap();
    m.insert_disk(0, &d, disk).unwrap();
    Some(m)
}

/// As `load`, but with Control Panel slot 4 = "Your Card" in battery RAM
/// (valid checksum), so the ROM itself selects the Pythia card: $C02D=$90.
/// The first boot lets the ROM write its own defaults, which differ by ROM.
fn load_card_selected(rom: &str, disk: &str) -> Option<Machine> {
    let mut m = load(rom, disk)?;
    for _ in 0..60 { m.run_frame(); }
    m.sys.rtc.bram[0x24] = 1;
    m.sys.rtc.fix_checksum();
    m.reset();
    Some(m)
}

fn text_screen(m: &Machine) -> String {
    (0..24)
        .map(|r| {
            let base = honeycrisp::video::text_addr(false, r);
            (0..80)
                .map(|c| {
                    // 80 columns: even columns from aux (E1), odd from main (E0).
                    let b = m.sys.mem.slow[(c & 1 == 0) as usize * 0x1_0000 + base + c / 2] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

fn type_keys(m: &mut Machine, s: &str) {
    for c in s.bytes() {
        while m.sys.adb.kbd & 0x80 != 0 { m.run_frame(); }
        m.sys.adb.key_down(c);
        m.sys.adb.key_up();
        for _ in 0..20 { m.run_frame(); }
    }
}

fn diagnostic_passes(rom: &str) {
    let Some(m) = load(rom, "roms/diag30.po") else { return };
    diagnostic_passes_on(m);
}

fn diagnostic_passes_on(mut m: Machine) -> Machine {
    for _ in 0..1800 { m.run_frame(); }
    assert!(text_screen(&m).contains("Main Menu"), "{}", text_screen(&m));
    type_keys(&mut m, "a\r");
    // RAM, speed/interrupts, clock RAM, serial internal and crystal tests
    // run unattended, then the loopback-cable prompt appears.
    let mut seen = false;
    // ROM 03 picks a per-byte walking-bit RAM test: ~24000 frames.
    for _ in 0..32000 {
        m.run_frame();
        let t = text_screen(&m);
        assert!(!t.contains("Failed"), "{t}");
        if t.contains("LooPback") || t.contains("Loopback") {
            seen = true;
            break;
        }
    }
    assert!(seen, "{}", text_screen(&m));
    m
}

#[test]
fn rom01_boots_diagnostic_and_passes_automatic_tests() {
    diagnostic_passes("roms/rom01.bin");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow; run with --release")]
fn rom03_boots_diagnostic_and_passes_automatic_tests() {
    diagnostic_passes("roms/rom03.bin");
}

/// Mailbox #92: idle at the Finder, no drive is busy within a few
/// seconds (the 3.5" drive's own motor flag stays up once GS/OS has used
/// it, so it can't be the signal).
#[test]
fn gsos_idle_at_the_finder_is_not_drive_busy() {
    let Some(m) = load("roms/rom01.bin", "roms/gsos604_System.Disk.po") else { return };
    let mut m = reaches_finder(m);
    let mut idle = false;
    for _ in 0..300 {
        m.run_frame();
        if !m.sys.drive_busy() { idle = true; break; }
    }
    assert!(idle, "still busy 5 s after the Finder came up");
}

/// ...and while the diagnostic boots from the 3.5" drive, it is busy.
#[test]
fn a_3_5_boot_is_drive_busy() {
    let Some(mut m) = load("roms/rom01.bin", "roms/diag30.po") else { return };
    let busy = (0..1800).any(|_| { m.run_frame(); m.sys.drive_busy() });
    assert!(busy, "never busy while booting");
}

#[test]
fn rom01_boots_gsos_to_finder() {
    gsos_reaches_finder("roms/rom01.bin");
}

#[test]
fn rom03_boots_gsos_to_finder() {
    gsos_reaches_finder("roms/rom03.bin");
}

fn gsos_reaches_finder(rom: &str) {
    let Some(m) = load(rom, "roms/gsos604_System.Disk.po") else { return };
    reaches_finder(m);
}

fn reaches_finder(mut m: Machine) -> Machine {
    for _ in 0..9000 { m.run_frame(); }
    assert_eq!(m.sys.video.newvideo & 0x80, 0x80, "super hi-res on");
    // The Finder's menu bar: a mostly white strip near the top of the screen.
    let y = honeycrisp::video::BORDER_Y + 4;
    let row = &m.sys.fb[y * honeycrisp::video::FB_W..(y + 1) * honeycrisp::video::FB_W];
    let white = row.iter().filter(|&&p| p == 0xFFFFFF).count();
    assert!(white > 400, "menu bar not drawn ({white} white pixels)");
    m
}

#[test]
fn rom01_diagnostic_passes_with_card_selected() {
    let Some(m) = load_card_selected("roms/rom01.bin", "roms/diag30.po") else { return };
    let m = diagnostic_passes_on(m);
    assert_eq!(m.sys.mem.slotromsel & 0x10, 0x10, "slot 4 card not selected: test is vacuous");
}

#[test]
fn rom01_boots_gsos_to_finder_with_card_selected() {
    let Some(m) = load_card_selected("roms/rom01.bin", "roms/gsos604_System.Disk.po") else { return };
    let m = reaches_finder(m);
    assert_eq!(m.sys.mem.slotromsel, 0x90, "slot 4 card not selected: test is vacuous");
    assert!(!m.sys.irq_line());
}

#[test]
fn rom03_boots_gsos_to_finder_with_card_selected() {
    let Some(m) = load_card_selected("roms/rom03.bin", "roms/gsos604_System.Disk.po") else { return };
    let m = reaches_finder(m);
    assert_eq!(m.sys.mem.slotromsel & 0x10, 0x10, "slot 4 card not selected: test is vacuous");
    assert!(!m.sys.irq_line());
}

#[test]
fn gsos_pointer_follows_absolute_host_position() {
    let Some(mut m) = load("roms/rom01.bin", "roms/gsos604_System.Disk.po") else { return };
    for _ in 0..8000 { m.run_frame(); }
    let bx = honeycrisp::video::BORDER_X as i32;
    let by = honeycrisp::video::BORDER_Y as i32;
    // Framebuffer coordinates of super hi-res 640-mode pixels.
    for (x, y) in [(400, 120), (5, 190), (639, 0), (320, 100)] {
        for _ in 0..30 {
            m.mouse_to(bx + x, by + y, false);
            m.run_frame();
        }
        assert_eq!(m.guest_pointer(), Some((x as u16, y as u16)));
    }
}

/// The host cursor as CoreGraphics behaves (measured 2026-10-24): read
/// back fractional, warped to whole points truncated toward zero.
struct CgLike { at: (f64, f64) }
impl honeycrisp::frontend::HostCursor for CgLike {
    fn cursor(&mut self) -> (f64, f64) { self.at }
    fn warp(&mut self, p: (f64, f64)) { self.at = (p.0.trunc(), p.1.trunc()); }
}

#[test]
fn gsos_pointer_follows_captured_relative_motion_without_drift() {
    // Maddy, 2026-10-25: captured, the pointer drifted right on its own.
    let Some(mut m) = load("roms/rom01.bin", "roms/gsos604_System.Disk.po") else { return };
    for _ in 0..8000 { m.run_frame(); }
    let bx = honeycrisp::video::BORDER_X as i32;
    let by = honeycrisp::video::BORDER_Y as i32;
    for _ in 0..30 { m.mouse_to(bx + 320, by + 100, false); m.run_frame(); }
    let home = m.guest_pointer().unwrap();
    assert_eq!(home, (320, 100));
    // Her window sat on a display left of the main one: negative points.
    let mut host = CgLike { at: (-1709.207, -909.398) };
    let mut rel = honeycrisp::frontend::RelMouse::default();
    rel.begin(&mut host);
    let mut run = |m: &mut Machine, host: &mut CgLike, moves: &[(f64, f64)]| {
        for &(dx, dy) in moves.iter().chain(std::iter::repeat_n(&(0.0, 0.0), 60)) {
            host.at = (host.at.0 + dx, host.at.1 + dy);
            rel.frame(host, 1.0, 0.5, &mut m.sys.adb, false);
            m.run_frame();
        }
        m.guest_pointer().unwrap()
    };
    assert_eq!(run(&mut m, &mut host, &vec![(0.0, 0.0); 600]), home, "ten seconds still");
    // 200 right in quarter points, then back; in bursts, then back.
    let right = run(&mut m, &mut host, &vec![(0.25, 0.0); 800]);
    assert!(right.0 > home.0 && right.1 == home.1, "right: {right:?}");
    assert_eq!(run(&mut m, &mut host, &vec![(-0.25, 0.0); 800]), home, "and back left");
    let burst = run(&mut m, &mut host, &vec![(100.0, 0.0); 2]);
    assert_eq!(burst, right, "bursts go as far as small steps");
    assert_eq!(run(&mut m, &mut host, &vec![(-100.0, 0.0); 2]), home);
    // Down 120 points = 60 lines, and up.
    let down = run(&mut m, &mut host, &vec![(0.0, 0.5); 240]);
    assert!(down.1 > home.1 && down.0 == home.0, "down: {down:?}");
    assert_eq!(run(&mut m, &mut host, &vec![(0.0, -0.5); 240]), home, "and back up");
}

/// The Finder area left of the icons, where System.Disk's window opens.
fn window_area(m: &Machine) -> Vec<u32> {
    let (bx, by) = (honeycrisp::video::BORDER_X, honeycrisp::video::BORDER_Y);
    (by + 20..by + 150).flat_map(|y| m.sys.fb[y * honeycrisp::video::FB_W + bx..][..400].to_vec()).collect()
}

/// Press and release at SHR (x, y), held `frames` frames.
fn click(m: &mut Machine, x: i32, y: i32, frames: u32) {
    let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
    for b in [true, false] {
        for _ in 0..frames { m.mouse_to(bx + x, by + y, b); m.run_frame(); }
    }
}

#[test]
fn gsos_finder_single_click_selects_and_double_click_opens() {
    let Some(mut m) = load("roms/rom01.bin", "roms/gsos604_System.Disk.po") else { return };
    for _ in 0..8000 { m.run_frame(); }
    let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
    for _ in 0..60 { m.mouse_to(bx + 568, by + 30, false); m.run_frame(); }
    let desk = window_area(&m);
    click(&mut m, 568, 30, 6);
    for _ in 0..120 { m.run_frame(); }
    assert_eq!(window_area(&m), desk, "one click selects; it must not open the disk");
    click(&mut m, 568, 30, 3);
    click(&mut m, 568, 30, 3);
    for _ in 0..300 { m.run_frame(); }
    assert_ne!(window_area(&m), desk, "a double click opens it");
}

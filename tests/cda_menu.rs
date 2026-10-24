//! Control-Command-Escape brings up the Classic Desk Accessory menu on
//! Apple's own ROMs. The keyboard micro sees the chord and sends the GLU a
//! status byte with bit 5 set; the ROM's ADB interrupt handler reads it from
//! $C026 and calls the desk-accessory vector ($E1/0048). Needs `roms/rom01.bin` (and
//! `roms/rom03.bin` for that ROM); skips with a note without them.

use honeycrisp::adb::modkey::*;
use honeycrisp::machine::{normalize_rom, Machine};

fn boot(rom: &str, adb_rom: bool) -> Option<Machine> {
    let Ok(r) = std::fs::read(rom) else {
        honeycrisp::machine::gate_missing(rom);
        return None;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    if adb_rom {
        if let Ok(adb) = std::fs::read("roms/adb.bin") { m.sys.adb.load_rom(&adb).unwrap(); }
    }
    for _ in 0..180 { m.run_frame(); }
    // No disk: the slot 6 boot code spins with interrupts off, as on a real
    // machine. Control-Reset into BASIC, where the ROM takes interrupts.
    m.sys.adb.modifiers = CONTROL;
    m.reset();
    for _ in 0..10 { m.run_frame(); }
    m.sys.adb.modifiers = 0;
    for _ in 0..60 { m.run_frame(); }
    assert!(screen(&m).lines().any(|l| l.starts_with("] ")), "at the BASIC prompt:\n{}", screen(&m));
    Some(m)
}

/// The text screen, both 40- and 80-column readings, one string.
fn screen(m: &Machine) -> String {
    let mut s = String::new();
    for r in 0..24 {
        let base = honeycrisp::video::text_addr(false, r);
        let ch = |b: u8| { let b = b & 0x7F; (if b < 0x20 { b + 0x40 } else { b }) as char };
        for c in 0..40 { s.push(ch(m.sys.mem.slow[base + c])); }
        s.push('|');
        for c in 0..80 { s.push(ch(m.sys.mem.slow[(c & 1 == 0) as usize * 0x1_0000 + base + c / 2])); }
        s.push('\n');
    }
    s
}

/// Hold `mods`, press and release `key`, let go, and give the ROM a second.
fn chord(m: &mut Machine, mods: u8, key: u8) {
    m.sys.adb.modifiers = mods;
    m.sys.adb.key_down(key);
    for _ in 0..6 { m.run_frame(); }
    m.sys.adb.key_up();
    for _ in 0..6 { m.run_frame(); }
    m.sys.adb.modifiers = 0;
    for _ in 0..60 { m.run_frame(); }
}

fn shows_cda_menu(m: &Machine) -> bool {
    let s = screen(m);
    s.contains("Desk Accessories") && s.contains("Control Panel")
}

fn cda_menu_on(rom: &str, adb_rom: bool) {
    let Some(mut m) = boot(rom, adb_rom) else { return };
    assert!(!shows_cda_menu(&m), "not before the chord:\n{}", screen(&m));
    chord(&mut m, CONTROL | COMMAND, 0x1B);
    assert!(shows_cda_menu(&m), "{rom} (adb rom: {adb_rom}):\n{}", screen(&m));
}

#[test]
fn control_command_escape_opens_the_cda_menu_on_rom01_with_the_micro_rom() {
    cda_menu_on("roms/rom01.bin", true);
}

#[test]
fn control_command_escape_opens_the_cda_menu_on_rom01_without_the_micro_rom() {
    cda_menu_on("roms/rom01.bin", false);
}

#[test]
fn control_command_escape_opens_the_cda_menu_on_rom03() {
    cda_menu_on("roms/rom03.bin", true);
}

#[test]
fn escape_alone_and_other_control_command_keys_do_not() {
    for (mods, key) in [(0, 0x1B), (CONTROL, 0x1B), (COMMAND, 0x1B), (CONTROL | COMMAND, b'A'), (CONTROL | COMMAND, b'1')] {
        let Some(mut m) = boot("roms/rom01.bin", true) else { return };
        chord(&mut m, mods, key);
        assert!(!shows_cda_menu(&m), "mods {mods:02X} key {key:02X}:\n{}", screen(&m));
    }
}

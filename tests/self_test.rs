//! The symptom index (docs/board-profiles.md), held to the real ROM 01: run
//! its self-test (Control-Command-Option-Reset) on a broken board and read
//! what it reports. Needs `roms/rom01.bin`; skips with a note without it.
//! With `roms/adb.bin` (the ADB micro's ROM) test 09 can pass too.

use honeycrisp::adb::modkey::*;
use honeycrisp::board::Profile;
use honeycrisp::machine::{normalize_rom, Machine};

/// The text screen after `secs` of self-test on a board with `faults`
/// (a JSON fault list), one string per non-blank row.
fn self_test(faults: &str, secs: u64) -> Option<Vec<String>> {
    let Ok(rom) = std::fs::read("roms/rom01.bin") else {
        honeycrisp::machine::gate_missing("roms/rom01.bin");
        return None;
    };
    let mut m = Machine::new(normalize_rom(rom), 18);
    if let Ok(adb) = std::fs::read("roms/adb.bin") { m.sys.adb.load_rom(&adb).unwrap(); }
    m.sys.set_board(&Profile::from_json(&format!(r#"{{"version":1,"faults":[{faults}]}}"#)).unwrap());
    for _ in 0..120 { m.run_frame(); }
    m.sys.adb.modifiers = CONTROL | COMMAND | OPTION;
    m.reset();
    for _ in 0..30 { m.run_frame(); }
    m.sys.adb.modifiers = 0;
    for _ in 0..secs * 60 { m.run_frame(); }
    Some((0..24).map(|r| {
        let b = honeycrisp::video::text_addr(false, r);
        m.sys.mem.slow[b..b + 40].iter().map(|&c| { let c = c & 0x7F; (if c < 0x20 { c + 0x40 } else { c }) as char }).collect::<String>().trim().to_string()
    }).filter(|l| !l.is_empty()).collect())
}

#[test]
fn a_healthy_board_passes_the_self_test_given_the_adb_micro_rom() {
    // Test 09 checksums the ADB micro's ROM. Without a dump of it the
    // emulator can't pass; with one (roms/adb.bin) it must get further.
    let Some(screen) = self_test("", 50) else { return };
    if std::path::Path::new("roms/adb.bin").exists() {
        let Some(screen) = self_test("", 120) else { return };
        assert_eq!(screen.last().unwrap(), "System Good", "{screen:?}");
    } else {
        assert_eq!(screen.last().unwrap(), "System Bad:  09000000", "no ROM, so it sums to nothing: {screen:?}");
    }
}

#[test]
fn delphi_a_resistive_mega2_d4_shows_02e01000() {
    let Some(screen) = self_test(r#"{"part":"mega2_data","bit":4,"strength":1,"contact":"resistive"}"#, 25) else { return };
    assert_eq!(screen[0], "02E01000");
    assert_eq!(screen.last().unwrap(), "System Bad:  02E01000", "and the screen stays clean: {screen:?}");
}

#[test]
fn ram_faults_name_their_bank_and_bits() {
    let cases = [
        (r#"{"part":"slow_chip","bank":1,"nibble":0,"strength":1,"contact":"open"}"#, "02E10F00"),
        (r#"{"part":"fast_data","bank":1,"bit":6,"strength":1,"contact":"open"}"#, "02014000"),
        (r#"{"part":"slow_ra","line":5,"strength":1,"contact":"open"}"#, "02E0FF00"),
    ];
    for (fault, code) in cases {
        let Some(screen) = self_test(fault, 50) else { return };
        assert!(screen[0].starts_with(code), "{fault}: {screen:?}");
    }
}

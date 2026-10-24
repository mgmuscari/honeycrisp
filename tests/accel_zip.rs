//! Accelerators U5 (docs/design/accelerators.md, Verification 5): the
//! ZipGS against Apple's own ROM 01 self-test. The Zip's Instruction Manual
//! v1.04: "Unless the ZipGS is disabled, it will, at times, fail the Apple
//! IIGS internal test 0BXXXXXX (as this test depends on 2.8 MHz speed). The
//! ZipGS will also fail internal test 0CXXXXXX. THIS IS NOT AN ERROR."
//! (p. 2), and the counter delay "allows the Apple IIGS internal test
//! 05XXXXXX to pass" (p. 4). The self-test halts at its first failure (#8).
//! Needs `roms/rom01.bin` and `roms/adb.bin` (test 09 checksums the ADB
//! micro's ROM, and 0B/0C come after it); skips with a note without them.

use honeycrisp::accel::zip::{Dips, Zip, ZipConfig};
use honeycrisp::adb::modkey::*;
use honeycrisp::machine::{normalize_rom, Machine};

/// The text screen after `secs` of self-test with a Zip of `dips`.
fn self_test(dips: Dips, secs: u64) -> Option<Vec<String>> {
    let (Ok(rom), Ok(adb)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/adb.bin")) else {
        honeycrisp::machine::gate_missing("roms/rom01.bin and roms/adb.bin");
        return None;
    };
    let mut m = Machine::new(normalize_rom(rom), 18);
    m.sys.adb.load_rom(&adb).unwrap();
    m.sys.accel = Some(Box::new(Zip::new(ZipConfig { dips, ..ZipConfig::new(8_000_000, 8) })));
    m.reset();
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

fn verdict(dips: Dips) -> Option<String> {
    let screen = self_test(dips, 120)?;
    Some(screen.last().cloned().unwrap_or_default())
}

#[test]
fn without_the_counter_delay_the_self_test_fails_05() {
    let Some(v) = verdict(Dips { counter: false, ..Dips::default() }) else { return };
    assert!(v.starts_with("System Bad:  05"), "{v}");
}

#[test]
fn with_the_counter_delay_it_passes_05_and_fails_0b_or_0c() {
    let Some(v) = verdict(Dips::default()) else { return };
    assert!(v.starts_with("System Bad:  0B") || v.starts_with("System Bad:  0C"), "{v}");
}

/// The control: the same machine with the Zip fitted but disabled (SW1/6)
/// passes, so the failures above are the card's speed, not the fitting.
#[test]
fn a_disabled_zip_passes_the_self_test() {
    let Some(v) = verdict(Dips { disabled: true, ..Dips::default() }) else { return };
    assert_eq!(v, "System Good");
}

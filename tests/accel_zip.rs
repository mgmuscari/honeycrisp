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

/// The text screen after `secs` of self-test with a Zip of `dips` at
/// `mhz` with a `kb` cache.
fn self_test(mhz: u64, kb: u32, dips: Dips, secs: u64) -> Option<Vec<String>> {
    let (Ok(rom), Ok(adb)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/adb.bin")) else {
        honeycrisp::machine::gate_missing("roms/rom01.bin and roms/adb.bin");
        return None;
    };
    let mut m = Machine::new(normalize_rom(rom), 18);
    m.sys.adb.load_rom(&adb).unwrap();
    m.sys.accel = Some(Box::new(Zip::new(ZipConfig { dips, ..ZipConfig::new(mhz * 1_000_000, kb) })));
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

fn verdict(mhz: u64, kb: u32, dips: Dips) -> Option<String> {
    let screen = self_test(mhz, kb, dips, 120)?;
    Some(screen.last().cloned().unwrap_or_default())
}

/// At one sold speed (#32: 7-16 MHz, so a speed-dependent regression can't
/// hide behind one case): without the counter delay the run halts on 05;
/// with it, it gets past 05 and halts on 0B ("at times") or 0C.
fn the_manual_holds_at(mhz: u64, kb: u32) {
    let Some(off) = verdict(mhz, kb, Dips { counter: false, ..Dips::default() }) else { return };
    assert!(off.starts_with("System Bad:  05"), "{mhz} MHz {kb}K, counter delay off: {off}");
    let Some(on) = verdict(mhz, kb, Dips::default()) else { return };
    assert!(on.starts_with("System Bad:  0B") || on.starts_with("System Bad:  0C"), "{mhz} MHz {kb}K, counter delay on: {on}");
}

#[test]
fn the_self_test_at_7mhz_16k() { the_manual_holds_at(7, 16); }

#[test]
fn the_self_test_at_8mhz_8k() { the_manual_holds_at(8, 8); }

#[test]
fn the_self_test_at_10mhz_32k() { the_manual_holds_at(10, 32); }

#[test]
fn the_self_test_at_16mhz_64k() { the_manual_holds_at(16, 64); }

/// The control: the same machine with the Zip fitted but disabled (SW1/6)
/// passes, so the failures above are the card's speed, not the fitting.
#[test]
fn a_disabled_zip_passes_the_self_test() {
    let Some(v) = verdict(8, 8, Dips { disabled: true, ..Dips::default() }) else { return };
    assert_eq!(v, "System Good");
}

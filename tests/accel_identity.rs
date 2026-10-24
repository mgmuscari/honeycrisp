//! Accelerators U1 (docs/design/accelerators.md, Consequences: "Stock is
//! untouched"): with no card, every cycle count and frame is bit-identical
//! to `main` before the seam. The pins below were taken on main (bd9c578)
//! before `src/accel.rs` existed. Needs `roms/rom03.bin` (and `roms/rom01.bin`
//! + `roms/diag30.po` for the disk run); skips with a note without them.

use honeycrisp::machine::{normalize_rom, Machine};

/// FNV-1a over the framebuffer: stable across Rust versions, unlike
/// std's hasher.
fn fb_hash(fb: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in fb {
        for b in p.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// (ticks, mega2_cycles, cpu.cycles, framebuffer hash) after `frames`.
fn pins(m: &mut Machine, frames: u32) -> (u64, u64, u64, u64) {
    for _ in 0..frames { m.run_frame(); }
    (m.sys.ticks, m.sys.mega2_cycles(), m.cpu.cycles, fb_hash(&m.sys.fb))
}

#[test]
fn rom03_boot_without_a_card_is_bit_identical_to_main() {
    let Ok(r) = std::fs::read("roms/rom03.bin") else {
        honeycrisp::machine::gate_missing("roms/rom03.bin");
        return;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    let got = pins(&mut m, 600);
    eprintln!("rom03 pins: {got:?}");
    assert_eq!(got, ROM03_PINS);
}

/// The disk run: Diagnostic 3.0 on ROM 01 spins a 3.5" drive and switches
/// speeds, so slow mode and refresh both get exercised.
#[test]
fn rom01_diagnostic_boot_without_a_card_is_bit_identical_to_main() {
    let (Ok(r), Ok(d)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/diag30.po")) else {
        honeycrisp::machine::gate_missing("roms/rom01.bin and roms/diag30.po");
        return;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.insert_disk(0, &d, "roms/diag30.po").unwrap();
    let got = pins(&mut m, 600);
    eprintln!("rom01+diag30 pins: {got:?}");
    assert_eq!(got, DIAG_PINS);
}

const ROM03_PINS: (u64, u64, u64, u64) = (143366400, 10218000, 15485237, 9005361040287148089);
const DIAG_PINS: (u64, u64, u64, u64) = (143366414, 10218001, 16224326, 4181033603958562437);

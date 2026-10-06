//! Pythia, the inference + agent slot card (docs/inquiry/ai-card.md).
//! Each test is one Grounding criterion of the inquiry.

use iigs::machine::{normalize_rom, Machine};
use iigs::slot::pythia::Pythia;

fn gsos(rom: &str, card: Pythia) -> Option<Machine> {
    let disk = "roms/gsos604_System.Disk.po";
    let (Ok(r), Ok(d)) = (std::fs::read(rom), std::fs::read(disk)) else {
        eprintln!("skipped: needs {rom} and {disk}");
        return None;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.sys.insert_card(4, Box::new(card));
    m.insert_disk(0, &d, disk).unwrap();
    Some(m)
}

fn finder_menu_bar(m: &Machine) -> usize {
    let y = iigs::video::BORDER_Y + 4;
    let row = &m.sys.fb[y * iigs::video::FB_W..(y + 1) * iigs::video::FB_W];
    row.iter().filter(|&&p| p == 0xFFFFFF).count()
}

/// Criterion 3: a card with an event pending from power-on must not pull
/// /IRQ before a driver enables it, or the ROM's IRQ handler (which can't
/// clear it) hangs the boot.
#[test]
fn c3_rom01_boots_gsos_to_finder_with_busy_card_in_slot4() {
    let Some(mut m) = gsos("roms/rom01.bin", Pythia::new(4)) else { return };
    for _ in 0..9000 { m.run_frame(); }
    assert_eq!(m.sys.video.newvideo & 0x80, 0x80, "super hi-res on");
    let white = finder_menu_bar(&m);
    assert!(white > 400, "menu bar not drawn ({white} white pixels)");
}

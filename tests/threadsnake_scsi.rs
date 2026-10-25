//! U8: Threadsnake reads the Apple II SCSI Card's hard disks
//! (docs/design/scsi-hard-disk.md; mailbox #2, #7: through the card's own
//! SmartPort entry, every partition a unit). Palimpsest, the built-in ROM;
//! the card's ROM from `roms/341-0437-A.bin` (skips without it).

use honeycrisp::prodos::{build, Node};
use honeycrisp::threadsnake::Repl;

const CARD_ROM: &str = "roms/341-0437-A.bin";

fn file(name: &str, text: &str) -> Node {
    Node::File(name.into(), text.as_bytes().to_vec())
}

/// A two-partition hard disk: HD1 (a module, a data file, a folder), HD2
/// (a module).
fn hda() -> Vec<u8> {
    let hd1 = build(&[file("hdmod.py", "def f():\n    return 41\n"), file("data.txt", "on the hard disk\n"),
                      Node::Dir("sub".into(), vec![file("deep.txt", "deep\n")])], "HD1", 4096).unwrap();
    let hd2 = build(&[file("second.py", "X = 'two'\n")], "HD2", 2048).unwrap();
    honeycrisp::scsi::apm::from_volumes(&[hd1, hd2]).unwrap()
}

/// Palimpsest with the card in slot 7 holding `disks`.
fn repl(disks: Vec<(u8, Vec<u8>)>) -> Option<Repl> {
    let Ok(rom) = std::fs::read(CARD_ROM) else {
        honeycrisp::machine::gate_missing(CARD_ROM);
        return None;
    };
    let mut r = Repl::boot().unwrap();
    r.m.fit_scsi(7, rom, disks).unwrap();
    Some(r)
}

fn say(r: &mut Repl, line: &str) -> String {
    r.exec(line, 6000).unwrap().text
}

#[test]
fn a_hard_disk_alone_is_the_root_and_its_other_volume_is_on_sys_path() {
    let Some(mut r) = repl(vec![(0, hda())]) else { return };
    assert_eq!(say(&mut r, "import os; print(sorted(os.listdir('/')))"), "['data.txt', 'hdmod.py', 'sub']\n", "HD1 is the root");
    assert_eq!(say(&mut r, "print(os.listdir('/HD2'))"), "['second.py']\n");
    assert_eq!(say(&mut r, "print(open('/sub/deep.txt').read(), end='')"), "deep\n");
    assert_eq!(say(&mut r, "import hdmod; print(hdmod.f())"), "41\n");
    assert_eq!(say(&mut r, "import sys; print(sys.path)"), "['/', '/HD2']\n");
    assert_eq!(say(&mut r, "import second; print(second.X)"), "two\n", "imported from /HD2 (reviewer #2)");
}

#[test]
fn with_a_floppy_as_the_root_both_hard_disk_volumes_join_sys_path() {
    let Some(mut r) = repl(vec![(0, hda())]) else { return };
    let floppy = build(&[file("on_floppy.py", "Y = 1\n")], "FLOP", 280).unwrap();
    r.insert_disk(&floppy).unwrap();
    assert_eq!(say(&mut r, "import os; print(os.listdir('/'))"), "['on_floppy.py']\n");
    assert_eq!(say(&mut r, "import sys; print(sys.path)"), "['/', '/HD1', '/HD2']\n");
    assert_eq!(say(&mut r, "print(sorted(os.listdir('/HD1')))"), "['data.txt', 'hdmod.py', 'sub']\n");
    assert_eq!(say(&mut r, "print(open('/HD1/data.txt').read(), end='')"), "on the hard disk\n");
    assert_eq!(say(&mut r, "import second; print(second.X)"), "two\n");
}

#[test]
fn no_card_no_hard_disk_volumes() {
    let mut r = Repl::boot().unwrap();
    let floppy = build(&[file("a.py", "")], "FLOP", 280).unwrap();
    r.insert_disk(&floppy).unwrap();
    assert_eq!(say(&mut r, "import os, sys; x = os.listdir('/'); print(sys.path)"), "['/']\n");
}

/// The lead's rule (U8): the card's footprint in bank 0 (zero page
/// $19-$1C, $46-$47, $F6-$FD and $07F8: verifier #10) is the same on the
/// way out of every SmartPort call (sc_leave) as on the way in (sc_enter),
/// whatever the card did there.
#[test]
fn the_cards_footprint_is_restored_around_every_call() {
    let Some(mut r) = repl(vec![(0, hda())]) else { return };
    let syms = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap().symbols;
    let (enter, leave) = (syms["sc_enter"], syms["sc_leave"]);
    let spots: Vec<usize> = (0x19..=0x1C).chain(0x46..=0x47).chain(0xF6..=0xFD).chain([0x07F8]).collect();
    let (mut calls, mut entry, mut wrong) = (0, Vec::new(), Vec::new());
    let out = r.exec_hook("import os; print(sorted(os.listdir('/HD2')), len(os.listdir('/')))", 6000, honeycrisp::threadsnake::EVERY, &mut |m| {
        // (The bridge runs in emulation mode through bank 0's view of
        // $FF:F000: PBR 0, the same 16-bit address.)
        if m.cpu.pbr != 0 && m.cpu.pbr != 0xFF { return; }
        let pc = m.cpu.pc as u32;
        let now: Vec<u8> = spots.iter().map(|&a| m.sys.mem.fast[a]).collect();
        if pc == enter & 0xFFFF { entry = now; } else if pc == leave & 0xFFFF {
            calls += 1;
            if now != entry { wrong.push((entry.clone(), now)); }
        }
    });
    assert_eq!(out.unwrap().text, "['second.py'] 3\n");
    assert!(calls > 0, "the card was called");
    assert!(wrong.is_empty(), "{} of {calls} calls left the footprint changed: {:02X?}", wrong.len(), wrong.first());
}

/// Lead #49: hard disks are read-only to Threadsnake in v1 (the writer
/// knows one-block bitmaps; a partition's has up to 16). A write is
/// OSError Errno 30, never "damaged" ($5A), and the image is unchanged.
#[test]
fn a_write_to_a_hard_disk_is_refused_cleanly_and_changes_nothing() {
    let img = hda();
    let Some(mut r) = repl(vec![(0, img.clone())]) else { return };
    let out = say(&mut r, "f = open('/new.txt', 'w')");
    assert!(out.starts_with("OSError: [Errno 30] Read-only file system"), "{out}");
    let out = say(&mut r, "f = open('/HD2/second.py', 'a')");
    assert!(out.starts_with("OSError: [Errno 30] Read-only file system"), "{out}");
    let card = r.m.scsi_mut().unwrap();
    assert!(!card.dirty(0), "nothing written");
    assert_eq!(card.save(0).unwrap().unwrap(), img, "the image as it was");
}

/// Reviewer #54 residual, lead #55: the SCSI helpers sit in the gaps
/// between the monitor's entries, but the bytes Apple software reads to
/// tell what machine it's on (the ID bytes $FBB3, $FBBF, $FBC0) and the
/// IIgs's IDROUTINE ($FE1F) stay as they were on main: the gaps' $FF
/// filler, never the helpers' code.
#[test]
fn the_apple_id_bytes_stay_out_of_the_scsi_helpers() {
    let img = honeycrisp::rom::image().unwrap();
    let at = |a: usize| img[a - honeycrisp::rom::ROM_BASE as usize];
    for a in [0xFF_FBB3, 0xFF_FBBF, 0xFF_FBC0, 0xFF_FE1F] {
        assert_eq!(at(a), 0xFF, "${:04X} as main has it", a & 0xFFFF);
    }
}

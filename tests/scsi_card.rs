//! The Apple II SCSI Card under the real firmware: ROM 01 or 03 and the
//! card's own ROM, 341-0437-A (Verification 4). Needs `roms/rom01.bin`,
//! `roms/rom03.bin`, `roms/341-0437-A.bin`, GS/OS 6.0.4 (System.Disk,
//! SystemTools1) and the SCSI Card Utilities 2.0 disk in `roms/scsi/`;
//! skips without them.
//!
//! GS/OS won't use its generated driver for this card: it wants Apple's
//! SCSI.Manager and SCSIHD.Driver (mailbox #22), so the GS/OS tests run a
//! System.Disk with both copied into SYSTEM/DRIVERS.

use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::slot::scsi::{ScsiCard, DEFAULT_SLOT};

const CARD_ROM: &str = "roms/341-0437-A.bin";
const SYSTEM: &str = "roms/gsos604_System.Disk.po";
const DIAGNOSTICS: &str = "roms/scsi/SCSIDiagnostics.po";
const TESTER: &str = "roms/scsi/Apple II SCSI Hard Disk Test Program.dsk";
const UTILITIES_1: &str = "roms/scsi/Apple II SCSI Card Utilities 1.0.2mg";
const UTILITIES: &str = "roms/scsi/Apple II SCSI Card Utilities 2.0 (8-bit).2mg";

fn read(paths: &[&str]) -> Option<Vec<Vec<u8>>> {
    let v: Vec<_> = paths.iter().map(std::fs::read).collect();
    if v.iter().any(|r| r.is_err()) {
        honeycrisp::machine::gate_missing(&paths.join(" and "));
        return None;
    }
    Some(v.into_iter().map(Result::unwrap).collect())
}

/// A machine with the SCSI card in slot 7 and `disks` at IDs 0, 1, ...
fn machine(rom: &str, disks: Vec<Vec<u8>>) -> Option<Machine> {
    let f = read(&[rom, CARD_ROM])?;
    let mut card = ScsiCard::new(f[1].clone()).unwrap();
    for (id, d) in disks.into_iter().enumerate() {
        card.attach(id as u8, d).unwrap();
    }
    let mut m = Machine::new(normalize_rom(f[0].clone()), 18);
    m.sys.insert_card(DEFAULT_SLOT, Box::new(card)).unwrap();
    Some(m)
}

fn text_screen(m: &Machine) -> String {
    (0..24)
        .map(|r| {
            let base = honeycrisp::video::text_addr(false, r);
            (0..40)
                .map(|c| {
                    let b = m.sys.mem.slow[base + c] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

/// GS/OS, booted by the card's ROM from the hard disk, loads as far as
/// its driver check, which wants Apple's SCSI drivers for this card (it
/// won't use the generated driver; mailbox #22). The slot scan, the
/// card's ProDOS boot, and every block GS/OS's loader read got there
/// through the 5380 and the ROM's own PDMA loop.
#[test]
fn rom01_slot_scan_boots_gsos_from_the_hard_disk_to_its_driver_check() {
    let Some(sys) = read(&[SYSTEM]) else { return };
    let Some(mut m) = machine("roms/rom01.bin", vec![sys[0].clone()]) else { return };
    let seen = (0..3000).any(|_| {
        m.run_frame();
        text_screen(&m).contains("SCSI device requires a driver")
    });
    assert!(seen, "{}", text_screen(&m));
}

// ---- ProDOS 8 from the hard disk ----

/// The ProDOS directory entries of the directory at `key`: (offset, name).
fn entries(img: &[u8], key: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let (mut blk, mut first) = (key, true);
    while blk != 0 {
        for s in 0..13 {
            if first && s == 0 { continue; }
            let o = blk * 512 + 4 + s * 39;
            if img[o] >> 4 != 0 {
                out.push((o, String::from_utf8_lossy(&img[o + 1..o + 1 + (img[o] & 15) as usize]).into_owned()));
            }
        }
        first = false;
        blk = img[blk * 512 + 2] as usize | (img[blk * 512 + 3] as usize) << 8;
    }
    out
}

/// A copy of System.Disk whose root PRODOS entry is SYSTEM/P8's, so its
/// boot blocks load ProDOS 8, which runs BASIC.SYSTEM (ts_milestone.rs).
fn p8_disk(sys: &[u8]) -> Vec<u8> {
    let mut img = sys.to_vec();
    let root = entries(&img, 2);
    let at = |n: &str| root.iter().find(|e| e.1 == n).unwrap_or_else(|| panic!("{n} on System.Disk")).0;
    let system = at("SYSTEM");
    let sysd = img[system + 0x11] as usize | (img[system + 0x12] as usize) << 8;
    let p8 = entries(&img, sysd).into_iter().find(|e| e.1 == "P8").expect("SYSTEM/P8").0;
    let d = at("PRODOS");
    let fields: Vec<u8> = img[p8 + 0x10..p8 + 0x18].to_vec();
    img[d + 0x10..d + 0x18].copy_from_slice(&fields);
    img[d] = (img[p8] & 0xF0) | (img[d] & 15);
    img
}

fn type_keys(m: &mut Machine, s: &str) {
    for c in s.bytes() {
        while m.sys.adb.kbd & 0x80 != 0 { m.run_frame(); }
        m.sys.adb.key_down(c);
        m.sys.adb.key_up();
        for _ in 0..20 { m.run_frame(); }
    }
}

fn at_basic_prompt(m: &Machine) -> bool {
    text_screen(m).lines().rev().find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.trim_end().trim_end_matches(['_', '`', '\x7F']).trim() == "]")
}

fn basic(m: &mut Machine, cmd: &str) -> String {
    type_keys(m, "HOME\r");
    for _ in 0..600 {
        if at_basic_prompt(m) { break; }
        m.run_frame();
    }
    type_keys(m, &format!("{cmd}\r"));
    for _ in 0..1200 {
        m.run_frame();
        if at_basic_prompt(m) {
            for _ in 0..10 { m.run_frame(); }
            return text_screen(m);
        }
    }
    panic!("no prompt after {cmd}:\n{}", text_screen(m))
}

fn boot_p8(m: &mut Machine) {
    for _ in 0..6000 {
        m.run_frame();
        if at_basic_prompt(m) { break; }
    }
    assert!(at_basic_prompt(m), "BASIC.SYSTEM's prompt:\n{}", text_screen(m));
}

fn card(m: &mut Machine) -> &mut ScsiCard {
    let c = m.sys.slots[DEFAULT_SLOT].as_mut().unwrap().as_any_mut().unwrap();
    c.downcast_mut::<ScsiCard>().unwrap()
}

/// Verification 4: ROM 01's slot scan boots ProDOS 8 from the hard disk
/// (no floppy at all); BASIC.SYSTEM catalogs it, saves a file to it; the
/// image saved from the card is still the .hdv it was, plus that file,
/// and a fresh machine booted from the saved image reads the file back.
#[test]
fn rom01_boots_prodos8_from_the_hard_disk_and_a_saved_file_survives_reload() {
    let Some(sys) = read(&[SYSTEM]) else { return };
    let hdv = p8_disk(&sys[0]);
    let Some(mut m) = machine("roms/rom01.bin", vec![hdv.clone()]) else { return };
    boot_p8(&mut m);
    let cat = basic(&mut m, "CAT /SYSTEM.DISK");
    assert!(cat.contains("SYSTEM") && cat.contains("BLOCKS FREE") && !cat.contains("ERROR"), "{cat}");
    type_keys(&mut m, "NEW\r10 PRINT \"FROM THE HARD DISK\"\r");
    let saved = basic(&mut m, "SAVE /SYSTEM.DISK/HDTEST");
    assert!(!saved.contains("ERROR"), "{saved}");
    assert!(card(&mut m).dirty(0));
    let img = card(&mut m).save(0).unwrap().unwrap();
    assert_eq!(img.len(), hdv.len(), "an .hdv in is an .hdv out");
    // The fixture's PRODOS and SYSTEM/P8 share blocks by design; the
    // write added nothing else to complain about.
    let (before, after) = (honeycrisp::prodos::check(&hdv), honeycrisp::prodos::check(&img));
    assert_eq!(after.errors, before.errors);
    assert_eq!(after.leaks, before.leaks);
    let vol = honeycrisp::prodos::Volume::new(&img);
    assert!(vol.entries(2).iter().any(|e| e.name == "HDTEST"), "HDTEST in the saved image's root");

    let Some(mut m) = machine("roms/rom01.bin", vec![img]) else { return };
    boot_p8(&mut m);
    let cat = basic(&mut m, "CAT /SYSTEM.DISK");
    assert!(cat.contains("HDTEST"), "{cat}");
    let run = basic(&mut m, "RUN /SYSTEM.DISK/HDTEST");
    assert!(run.contains("FROM THE HARD DISK"), "{run}");
}

// ---- GS/OS with Apple's SCSI drivers ----

fn u16at(img: &[u8], o: usize) -> usize {
    img[o] as usize | (img[o + 1] as usize) << 8
}

/// Copy file `src` (a path on `from`, a ProDOS image) into the directory
/// `dir` of `to` (paths below the volume): blocks from `to`'s bitmap, the entry's types and dates
/// as they were. A test fixture's installer (two GS/OS drivers), not a
/// ProDOS writer: no tree files, no new directory blocks.
fn copy_file(to: &mut [u8], dir: &str, from: &[u8], src: &str) {
    use honeycrisp::prodos::Volume;
    let fv = Volume::new(from);
    let e = fv.lookup(src).unwrap_or_else(|| panic!("{src}"));
    let data = fv.read(&e);
    let (parent, name) = src.rsplit_once('/').unwrap();
    let pkey = fv.lookup(parent).unwrap_or_else(|| panic!("{parent}")).key;
    let entry_at = entries(from, pkey).into_iter().find(|x| x.1.eq_ignore_ascii_case(name)).unwrap().0;
    let entry: Vec<u8> = from[entry_at..entry_at + 39].to_vec();
    // Allocate.
    let bitmap = u16at(to, 2 * 512 + 4 + 0x23);
    let total = u16at(to, 2 * 512 + 4 + 0x25);
    let mut alloc = || {
        let k = (0..total).find(|&k| to[(bitmap + k / 4096) * 512 + (k % 4096) / 8] & (0x80 >> (k % 8)) != 0).expect("disk full");
        to[(bitmap + k / 4096) * 512 + (k % 4096) / 8] &= !(0x80 >> (k % 8));
        k
    };
    let nblocks = data.len().div_ceil(512).max(1);
    assert!(nblocks <= 256, "sapling only");
    let (storage, key, used) = if nblocks == 1 {
        let b = alloc();
        (1u8, b, 1)
    } else {
        let ix = alloc();
        (2u8, ix, nblocks + 1)
    };
    let blocks: Vec<usize> = if storage == 1 { vec![key] } else { (0..nblocks).map(|_| alloc()).collect() };
    for (i, &b) in blocks.iter().enumerate() {
        let chunk = &data[i * 512..data.len().min((i + 1) * 512)];
        to[b * 512..b * 512 + 512].fill(0);
        to[b * 512..b * 512 + chunk.len()].copy_from_slice(chunk);
        if storage == 2 {
            to[key * 512 + i] = b as u8;
            to[key * 512 + 256 + i] = (b >> 8) as u8;
        }
    }
    if storage == 2 {
        for i in nblocks..256 { to[key * 512 + i] = 0; to[key * 512 + 256 + i] = 0; }
    }
    // The entry, in the first free slot of `dir`.
    let tv = Volume::new(to);
    let dkey = tv.lookup(dir).unwrap_or_else(|| panic!("{dir}")).key;
    let mut blk = dkey;
    let mut first = true;
    let slot = loop {
        let free = (0..13).filter(|&s| !(first && s == 0)).map(|s| blk * 512 + 4 + s * 39).find(|&o| to[o] >> 4 == 0);
        if let Some(o) = free { break o; }
        first = false;
        blk = u16at(to, blk * 512 + 2);
        assert!(blk != 0, "{dir} is full");
    };
    to[slot..slot + 39].copy_from_slice(&entry);
    to[slot] = storage << 4 | (entry[0] & 15);
    to[slot + 0x11] = key as u8;
    to[slot + 0x12] = (key >> 8) as u8;
    to[slot + 0x13] = used as u8;
    to[slot + 0x14] = (used >> 8) as u8;
    to[slot + 0x15..slot + 0x18].copy_from_slice(&(data.len() as u32).to_le_bytes()[..3]);
    to[slot + 0x25] = dkey as u8;
    to[slot + 0x26] = (dkey >> 8) as u8;
    let count = dkey * 512 + 4 + 0x21;
    let n = u16at(to, count) + 1;
    to[count] = n as u8;
    to[count + 1] = (n >> 8) as u8;
}

/// System.Disk with Apple's SCSI drivers installed in SYSTEM/DRIVERS:
/// SCSI.MANAGER from SystemTools1 and SCSIHD.DRIVER from the SCSI Card
/// Utilities 2.0 disk (none of the 6.0.4 disks has it).
fn system_with_scsi_drivers() -> Option<Vec<u8>> {
    let f = read(&[SYSTEM, "roms/gsos604_SystemTools1.po", UTILITIES])?;
    let util = match honeycrisp::machine::two_img_data(&f[2]).unwrap() { Some((r, _)) => f[2][r].to_vec(), None => f[2].clone() };
    let mut sys = f[0].clone();
    copy_file(&mut sys, "SYSTEM/DRIVERS", &f[1], "SYSTEM/DRIVERS/SCSI.MANAGER");
    copy_file(&mut sys, "SYSTEM/DRIVERS", &util, "APPLEIIGS.FILES/DRIVERS/SCSIHD.DRIVER");
    let r = honeycrisp::prodos::check(&sys);
    assert!(r.ok() && r.leaks.is_empty(), "{:?} {:?}", r.errors, r.leaks);
    Some(sys)
}

#[test]
fn the_fixture_installs_both_drivers() {
    let Some(sys) = system_with_scsi_drivers() else { return };
    let v = honeycrisp::prodos::Volume::new(&sys);
    for f in ["SCSI.MANAGER", "SCSIHD.DRIVER", "APPLEDISK3.5"] {
        let e = v.lookup(&format!("SYSTEM/DRIVERS/{f}")).unwrap_or_else(|| panic!("{f}"));
        assert_eq!(e.file_type, 0xBB, "{f}");
    }
}

fn finder_is_up(m: &Machine) -> bool {
    if m.sys.video.newvideo & 0x80 == 0 { return false; }
    let y = honeycrisp::video::BORDER_Y + 4;
    let row = &m.sys.fb[y * honeycrisp::video::FB_W..(y + 1) * honeycrisp::video::FB_W];
    row.iter().filter(|&&p| p == 0xFFFFFF).count() > 400
}

/// Run until the Finder's menu bar is drawn; the frames it took.
fn reach_finder(m: &mut Machine, limit: u32) -> Option<u32> {
    (0..limit).find(|_| {
        m.run_frame();
        finder_is_up(m)
    })
}

/// Verification 4: with Apple's drivers installed, ROM 01 boots GS/OS
/// 6.0.4 from the hard disk to the Finder.
fn gsos_from_the_hard_disk(rom: &str) {
    let Some(sys) = system_with_scsi_drivers() else { return };
    let Some(mut m) = machine(rom, vec![sys]) else { return };
    let f = reach_finder(&mut m, 12000);
    assert!(f.is_some(), "no Finder:\n{}", text_screen(&m));
    eprintln!("{rom}: Finder from the hard disk in {} frames", f.unwrap());
    // #40.1: SCSIHD.Driver never touches $C0n8 with DRQ low (the real
    // card's RDY hold isn't modelled; a stale byte must never ship).
    assert_eq!(card(&mut m).stale_dacks(), 0, "{}", m.sys.slots[DEFAULT_SLOT].as_ref().unwrap().debug_state());
}

#[test]
fn rom01_boots_gsos_with_apples_drivers_from_the_hard_disk_to_the_finder() {
    gsos_from_the_hard_disk("roms/rom01.bin");
}

#[test]
fn rom03_boots_gsos_with_apples_drivers_from_the_hard_disk_to_the_finder() {
    gsos_from_the_hard_disk("roms/rom03.bin");
}

/// Control Panel startup slot 5 (the 3.5" drives) in battery RAM, so a
/// bootable hard disk on the card doesn't boot first. Call `reset` after.
fn startup_slot_5(m: &mut Machine) {
    for _ in 0..60 { m.run_frame(); }
    m.sys.rtc.bram[0x28] = 5;
    m.sys.rtc.fix_checksum();
}

fn write_png(path: &str, m: &Machine) {
    use honeycrisp::video::{FB_H, FB_W};
    // (#28: gate.sh's CARGO_TARGET_DIR is elsewhere, so ./target may not exist.)
    if let Some(d) = std::path::Path::new(path).parent() { std::fs::create_dir_all(d).unwrap(); }
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), FB_W as u32, FB_H as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let px: Vec<u8> = m.sys.fb[..FB_W * FB_H].iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect();
    e.write_header().unwrap().write_image_data(&px).unwrap();
}

/// GS/OS 6.0.4 (with Apple's drivers) from the 3.5" drive, and a blank
/// 80 MB hard disk at ID 0: the Finder after `extra` more frames.
fn finder_from_floppy(hd: Option<Vec<u8>>, extra: u32) -> Option<Machine> {
    let sys = system_with_scsi_drivers()?;
    let m = boot_floppy(sys, hd, extra)?;
    assert!(finder_is_up(&m), "no Finder:\n{}", text_screen(&m));
    Some(m)
}

/// `sys` from the 3.5" drive (startup slot 5), `hd` on the card: up to
/// the Finder (or 12,000 frames), then `extra` more.
fn boot_floppy(sys: Vec<u8>, hd: Option<Vec<u8>>, extra: u32) -> Option<Machine> {
    let mut m = machine("roms/rom01.bin", hd.into_iter().collect())?;
    startup_slot_5(&mut m);
    m.insert_disk(0, &sys, "System.Disk.po").unwrap();
    m.reset();
    reach_finder(&mut m, 12000);
    for _ in 0..extra { m.run_frame(); }
    Some(m)
}

/// The rows of the desktop's right quarter (the volume icons' column)
/// where `with` differs from `without`, grouped (gaps under 4 rows
/// joined): (first row, rows).
fn icon_groups(with: &Machine, without: &Machine) -> Vec<(usize, usize)> {
    use honeycrisp::video::{FB_H, FB_W};
    let rows: Vec<usize> = (0..FB_H).filter(|&y| (FB_W * 3 / 4..FB_W).any(|x| with.sys.fb[y * FB_W + x] != without.sys.fb[y * FB_W + x])).collect();
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for y in rows {
        match groups.last_mut() {
            Some((s, n)) if y < *s + *n + 4 => *n = y - *s + 1,
            _ => groups.push((y, 1)),
        }
    }
    groups
}

/// Three volume icons, each an icon over its label (10-40 rows): what
/// HD1-HD3 add to the Finder's column. A dialog is one tall block; a
/// GS/OS that mounted nothing adds nothing.
fn three_volume_icons(g: &[(usize, usize)]) -> bool {
    g.len() == 3 && g.iter().all(|&(_, h)| (10..=40).contains(&h))
}

/// Verification 4: GS/OS from a floppy mounts the hard disk's partitions:
/// the Finder's volume column gains exactly three icon-sized groups (HD1,
/// HD2, HD3) over a run with no disk on the card (lead: a dialog or an
/// unmounted disk must fail this). Screenshot: target/scsi_finder.png.
#[test]
fn gsos_from_floppy_shows_the_hard_disks_partitions_in_the_finder() {
    let hd = honeycrisp::scsi::apm::blank(80 * 2048, &["HD1", "HD2", "HD3"], [0; 4]).unwrap();
    let Some(with) = finder_from_floppy(Some(hd.clone()), 600) else { return };
    let Some(without) = finder_from_floppy(None, 600) else { return };
    write_png("target/scsi_finder.png", &with);
    write_png("target/scsi_finder_no_hd.png", &without);
    let g = icon_groups(&with, &without);
    eprintln!("icon groups: {g:?}");
    assert!(three_volume_icons(&g), "three volume icons: {g:?}");
    // The negative control: stock System.Disk, no SCSI drivers. GS/OS
    // stops at "SCSI device requires a driver"; the check must say no.
    let stock = read(&[SYSTEM]).unwrap().remove(0);
    let bare = boot_floppy(stock.clone(), Some(hd), 600).unwrap();
    let plain = boot_floppy(stock, None, 600).unwrap();
    write_png("target/scsi_finder_no_drivers.png", &bare);
    let g = icon_groups(&bare, &plain);
    assert!(!three_volume_icons(&g), "without the drivers the check must fail: {g:?}");
}

fn text80(m: &Machine) -> String {
    (0..24)
        .map(|r| {
            let base = honeycrisp::video::text_addr(false, r);
            (0..80)
                .map(|c| {
                    let b = m.sys.mem.slow[(c & 1 == 0) as usize * 0x1_0000 + base + c / 2] & 0x7F;
                    if b < 0x20 { (b + 0x40) as char } else { b as char }
                })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

// ---- U5: Apple's own SCSI software ----

/// Boot `disk` from the floppy with a card holding `rom` and a blank
/// (all-zero) disk of `blocks` at ID 0.
fn with_utility(disk: &str, rom: Option<Vec<u8>>, blocks: usize) -> Option<Machine> {
    let f = read(&[disk, CARD_ROM, "roms/rom01.bin"])?;
    let mut card = ScsiCard::new(rom.unwrap_or_else(|| f[1].clone())).unwrap();
    card.attach(0, vec![0; blocks * 512]).unwrap();
    let mut m = Machine::new(normalize_rom(f[2].clone()), 18);
    m.sys.insert_card(DEFAULT_SLOT, Box::new(card)).unwrap();
    m.insert_disk(0, &f[0], disk).unwrap();
    for _ in 0..1500 { m.run_frame(); }
    Some(m)
}

/// Type `keys` (CR and ESC by name), each followed by `frames` frames.
fn keys(m: &mut Machine, keys: &[&str], frames: u32) {
    for k in keys {
        let k = match *k { "CR" => "\r", "ESC" => "\x1b", x => x };
        type_keys(m, k);
        for _ in 0..frames { m.run_frame(); }
    }
}

/// SCSI Diagnostic V2.0's card tests that need no loopback plug (RAM, ROM,
/// SCSI ID Jumper): chosen, then run once. The screen at the end.
fn card_diagnostic(rom: Option<Vec<u8>>) -> Option<String> {
    let mut m = with_utility(DIAGNOSTICS, rom, 2048)?;
    keys(&mut m, &["a", "CR", "c", "CR", "a", "CR", "b", "CR", "f", "CR", "ESC", "b", "CR"], 600);
    Some(text80(&m))
}

#[test]
fn apples_scsi_card_diagnostic_passes_ram_rom_and_id_tests() {
    let Some(t) = card_diagnostic(None) else { return };
    assert!(t.contains("Testing finished"), "{t}");
    assert!(!t.contains("not detected") && !t.contains("rror") && !t.contains("ail"), "{t}");
    // The negative control: one byte of ROM bank 9 flipped, and the same
    // run stops.
    let mut rom = std::fs::read(CARD_ROM).unwrap();
    rom[0x2500] ^= 0xFF;
    let t = card_diagnostic(Some(rom)).unwrap();
    assert!(!t.contains("Testing finished"), "a bad ROM passed:\n{t}");
}

#[test]
fn apples_hard_disk_tester_passes_a_blank_disk() {
    let Some(mut m) = with_utility(TESTER, None, 2048) else { return };
    let t = text80(&m).replace('@', "");
    assert!(t.contains("No Name Found") && t.contains("1023.5K"), "the drive is listed:\n{t}");
    keys(&mut m, &["CR"], 0);
    let pass = (0..30000).any(|_| {
        m.run_frame();
        text80(&m).replace('@', "").contains("Pass")
    });
    assert!(pass, "{}", text80(&m));
}

/// What the design planned for U5 can't run here: SCSI Card Utilities 2.0
/// (HD SC Partition, SCSI Verify) are the High-Speed card's, and refuse
/// this one (mailbox #23). Pinned so a change in what they see shows up.
#[test]
fn scsi_card_utilities_2_0_want_the_high_speed_card() {
    let Some(mut m) = with_utility(UTILITIES, None, 2048) else { return };
    assert!(text80(&m).contains("HD SC Partition"), "{}", text80(&m));
    keys(&mut m, &["2", "CR"], 600);
    assert!(text80(&m).contains("Apple II High-Speed SCSI card"), "{}", text80(&m));
}


/// A volume renamed (ProDOS key block's header), for a second copy of a disk.
fn renamed(mut img: Vec<u8>, name: &str) -> Vec<u8> {
    let h = 2 * 512 + 4;
    img[h] = 0xF0 | name.len() as u8;
    img[h + 1..h + 16].fill(0);
    img[h + 1..h + 1 + name.len()].copy_from_slice(name.as_bytes());
    img
}

fn click_at(m: &mut Machine, x: i32, y: i32, frames: u32) {
    let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
    for b in [true, false] {
        for _ in 0..frames { m.mouse_to(bx + x, by + y, b); m.run_frame(); }
    }
}

fn move_to(m: &mut Machine, x: i32, y: i32) {
    let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
    for _ in 0..60 { m.mouse_to(bx + x, by + y, false); m.run_frame(); }
}

/// Run a GUI script: `c:x,y` click, `d:x,y` double-click, `w:n` wait n
/// frames, `k:text` keys, `g:x,y,x2,y2` drag, `p:name` screenshot to target/.
fn gui(m: &mut Machine, script: &str) {
    for step in script.split(';').filter(|s| !s.is_empty()) {
        let (op, arg) = step.split_once(':').unwrap();
        let n: Vec<i32> = arg.split(',').filter_map(|v| v.parse().ok()).collect();
        match op {
            "c" => { move_to(m, n[0], n[1]); click_at(m, n[0], n[1], 6); }
            "d" => { move_to(m, n[0], n[1]); click_at(m, n[0], n[1], 3); click_at(m, n[0], n[1], 3); }
            "w" => for _ in 0..n[0] { m.run_frame(); },
            "k" => type_keys(m, &arg.replace("\\r", "\r")),
            "g" => {
                let (bx, by) = (honeycrisp::video::BORDER_X as i32, honeycrisp::video::BORDER_Y as i32);
                move_to(m, n[0], n[1]);
                for _ in 0..6 { m.mouse_to(bx + n[0], by + n[1], true); m.run_frame(); }
                for i in 1..=20 { m.mouse_to(bx + n[0] + (n[2] - n[0]) * i / 20, by + n[1] + (n[3] - n[1]) * i / 20, true); m.run_frame(); }
                for _ in 0..6 { m.mouse_to(bx + n[2], by + n[3], false); m.run_frame(); }
            }
            "p" => write_png(&format!("target/{arg}.png"), m),
            _ => panic!("{step}"),
        }
    }
}

/// Verification 4c/5 (#24.1): Apple's own Installer, under GS/OS, runs
/// the SCSI Card Utilities' "SCSI HD Driver" script onto a hard disk that
/// holds a stock (driverless) System.Disk, writing through SCSIHD.Driver
/// itself. Every file it wrote reads back from the card's saved image
/// byte for byte as the utilities disk has it, and the volume is clean.
///
/// The script also installs its own 1990 GS.OS, START.GS.OS and
/// GS.OS.DEV over 6.0.4's (mailbox #26), and that mixed system stops at
/// "Welcome to the IIgs" when booted, so the reboot to the Finder is
/// shown by the 6.0.4 tests above instead.
#[test]
fn apples_installer_writes_the_scsi_drivers_onto_the_hard_disk_under_gsos() {
    let Some(sys) = system_with_scsi_drivers() else { return };
    let Some(f) = read(&[SYSTEM, UTILITIES]) else { return };
    let hd = renamed(f[0].clone(), "HARD.DISK");
    let Some(mut m) = machine("roms/rom01.bin", vec![hd.clone()]) else { return };
    startup_slot_5(&mut m);
    m.insert_disk(0, &sys, "System.Disk.po").unwrap();
    m.insert_disk(1, &f[1], "util.2mg").unwrap();
    m.reset();
    assert!(reach_finder(&mut m, 12000).is_some(), "{}", text_screen(&m));
    for _ in 0..600 { m.run_frame(); }
    // Finder: open SCSI.UTILITIES, scroll, open APPLEIIGS.FILES, run the
    // Installer. Installer: "SCSI HD Driver", Disk twice (to Hard.Disk),
    // Install. Coordinates read off screenshots of each step.
    gui(&mut m, "d:570,66;w:600;c:371,96;w:60;c:371,96;w:60;c:371,96;w:120;d:179,84;w:600;\
                 d:300,60;w:2400;c:71,84;w:60;c:449,149;w:300;c:449,149;w:300;c:325,64;w:1800");
    write_png("target/scsi_installer_done.png", &m);
    // "The Installation has been successfully completed": OK, Quit.
    gui(&mut m, "c:318,112;w:120;c:325,133;w:1200");
    assert!(finder_is_up(&m), "back at the Finder");

    assert_eq!(card(&mut m).stale_dacks(), 0, "#40.1: GS/OS's writes never touch $C0n8 with DRQ low");
    let img = card(&mut m).save(0).unwrap().unwrap();
    assert_eq!(img.len(), hd.len(), "an .hdv in is an .hdv out");
    let r = honeycrisp::prodos::check(&img);
    assert!(r.ok() && r.leaks.is_empty(), "{:?} {:?}", r.errors, r.leaks);
    let util = match honeycrisp::machine::two_img_data(&f[1]).unwrap() { Some((r, _)) => f[1][r].to_vec(), None => f[1].clone() };
    let (v, uv) = (honeycrisp::prodos::Volume::new(&img), honeycrisp::prodos::Volume::new(&util));
    for (mine, theirs) in [("SYSTEM/DRIVERS/SCSI.MANAGER", "APPLEIIGS.FILES/DRIVERS/SCSI.MANAGER"),
                           ("SYSTEM/DRIVERS/SCSIHD.DRIVER", "APPLEIIGS.FILES/DRIVERS/SCSIHD.DRIVER"),
                           ("SYSTEM/GS.OS", "APPLEIIGS.FILES/SYSTEM/GS.OS"),
                           ("SYSTEM/START.GS.OS", "APPLEIIGS.FILES/SYSTEM/START.GS.OS"),
                           ("SYSTEM/GS.OS.DEV", "APPLEIIGS.FILES/SYSTEM/GS.OS.DEV")] {
        let got = v.lookup(mine).unwrap_or_else(|| panic!("the Installer didn't write {mine}"));
        let want = uv.lookup(theirs).unwrap();
        assert_eq!(got.file_type, want.file_type, "{mine}");
        assert!(v.read(&got) == uv.read(&want), "{mine} reads back as written");
    }
}

/// HD SC Partition (SCSI Card Utilities 1.0, the rev C card's own, 1988)
/// on a blank 40 MB disk: its default two 20 MB partitions, written. The
/// card's saved image.
fn hd_sc_partition() -> Option<Vec<u8>> {
    let mut m = with_utility(UTILITIES_1, None, 82020)?;
    for (k, f) in [("2", 600), ("CR", 600), ("1", 600), ("CR", 600), ("1", 600), ("CR", 600), ("CR", 900), ("Y", 900), ("CR", 1500)] {
        keys(&mut m, &[k], f);
    }
    assert!(text80(&m).contains("The partitions were successfully written"), "{}", text80(&m));
    Some(card(&mut m).save(0).unwrap().unwrap())
}

#[test]
fn hd_sc_partition_writes_an_apple_partition_map_the_rom_reads() {
    let Some(img) = hd_sc_partition() else { return };
    let parts = honeycrisp::scsi::apm::partitions(&img);
    for p in &parts { eprintln!("{p:?}"); }
    let prodos: Vec<_> = parts.iter().filter(|p| honeycrisp::scsi::apm::rom_takes_as_prodos(&p.kind)).collect();
    assert_eq!(prodos.len(), 2, "{parts:?}");
}

/// Verification 5: HD SC Partition partitions a blank disk; GS/OS (from
/// the floppy, with Apple's drivers) asks to initialize each partition
/// (.APPLESCSI.HD01.00, .01) and does, as HD1 and HD2; the card's saved
/// image holds two clean ProDOS volumes by those names; and a fresh
/// machine with the saved image mounts both with no question asked, to
/// the same desktop (the GS/OS write of 4c, read back after save and
/// reload). Screenshot: target/scsi_hdsc_partitioned.png.
#[test]
fn hd_sc_partition_then_gsos_initializes_and_mounts_the_partitions() {
    let Some(img) = hd_sc_partition() else { return };
    let Some(mut m) = finder_from_floppy(Some(img), 900) else { return };
    // Each "GS/OS does not recognize this disk" alert: Initialize, a name,
    // Initialize. Coordinates read off screenshots.
    gui(&mut m, "c:507,119;w:300;k:HD1;c:401,165;w:1800;c:507,119;w:300;k:HD2;c:401,165;w:2400");
    write_png("target/scsi_hdsc_partitioned.png", &m);
    assert_eq!(card(&mut m).stale_dacks(), 0, "#40.1: GS/OS's Initialize never touches $C0n8 with DRQ low");
    let saved = card(&mut m).save(0).unwrap().unwrap();
    let parts: Vec<_> = honeycrisp::scsi::apm::partitions(&saved).into_iter()
        .filter(|p| honeycrisp::scsi::apm::rom_takes_as_prodos(&p.kind)).collect();
    for (p, name) in parts.iter().zip(["HD1", "HD2"]) {
        let vol = &saved[p.start as usize * 512..(p.start + p.size) as usize * 512];
        let r = honeycrisp::prodos::check(vol);
        assert!(r.ok() && r.leaks.is_empty(), "{name}: {:?} {:?}", r.errors, r.leaks);
        assert_eq!(honeycrisp::prodos::Volume::new(vol).name(), name);
    }
    use honeycrisp::video::{FB_H, FB_W};
    let desk = |m: &Machine| -> Vec<u32> { (0..FB_H).flat_map(|y| m.sys.fb[y * FB_W + FB_W * 3 / 4..(y + 1) * FB_W].to_vec()).collect() };
    let Some(again) = finder_from_floppy(Some(saved), 900) else { return };
    assert!(desk(&again) == desk(&m), "the reloaded disk mounts as it was left");
}

// ---- U6: the rate ----

/// Verification 6 (mailbox #33): ProDOS 8 from the hard disk; a harness
/// at $0300 calls the card's ProDOS block entry ($C75D) for blocks 0-1535
/// of the volume into $8000. The derived cost of a byte in the ROM's IIgs
/// PDMA loop is 158 ticks (154 + refresh and the line stretch); the
/// measured median interval between DACK reads must be within 15% of it.
/// The whole transfer's rate is reported.
#[test]
fn the_roms_pdma_loop_runs_at_the_derived_rate() {
    use honeycrisp::cpu::Bus;
    let Some(sys) = read(&[SYSTEM]) else { return };
    let Some(mut m) = machine("roms/rom01.bin", vec![p8_disk(&sys[0])]) else { return };
    boot_p8(&mut m);
    let harness: [u8; 46] = [
        0xA9, 0x00, 0x85, 0x06, 0x85, 0x07,             // block counter at $06/$07 = 0
        0xA9, 0x01, 0x85, 0x42, 0xA9, 0x70, 0x85, 0x43, // READ, unit $70 (slot 7, drive 1)
        0xA9, 0x00, 0x85, 0x44, 0xA9, 0x80, 0x85, 0x45, // buffer $8000
        0xA5, 0x06, 0x85, 0x46, 0xA5, 0x07, 0x85, 0x47, // block
        0x20, 0x5D, 0xC7,                               // jsr $C75D
        0xE6, 0x06, 0xD0, 0x02, 0xE6, 0x07,             // block += 1
        0xA5, 0x07, 0xC9, 0x06, 0xD0, 0xD9,             // until $0600
        0x60,
    ];
    for (i, b) in harness.iter().enumerate() { m.sys.write(0x0300 + i as u32, *b); }
    card(&mut m).log_dacks(true);
    let f0 = m.sys.ticks;
    type_keys(&mut m, "CALL 768\r");
    let mut frames = 0;
    while card(&mut m).dack_times().len() < 1536 * 512 {
        m.run_frame();
        frames += 1;
        assert!(frames < 60 * 60, "{} bytes after a minute:\n{}", card(&mut m).dack_times().len(), text_screen(&m));
    }
    let t = card(&mut m).dack_times().to_vec();
    let mut gaps: Vec<u64> = t.windows(2).map(|w| w[1] - w[0]).filter(|&g| g < 1000).collect();
    gaps.sort();
    let median = gaps[gaps.len() / 2];
    let total = t[t.len() - 1] - t[0];
    let kbs = (t.len() as f64 / 1024.0) / (total as f64 / honeycrisp::timing::TICKS_PER_SECOND as f64);
    let per_block = total as f64 / 1536.0;
    eprintln!("median {median} ticks/byte (derived 158): loop {:.1} KB/s; whole transfer {kbs:.1} KB/s; \
               {:.2} ms a block, of which {:.2} ms is the loop; {} frames from CALL", 
              honeycrisp::timing::TICKS_PER_SECOND as f64 / median as f64 / 1024.0,
              per_block * 1000.0 / honeycrisp::timing::TICKS_PER_SECOND as f64,
              512.0 * median as f64 * 1000.0 / honeycrisp::timing::TICKS_PER_SECOND as f64, frames);
    let _ = f0;
    assert!((median as f64 - 158.0).abs() <= 0.15 * 158.0, "median {median}");
}

// ---- U7: the front ends ----

/// The CLI end to end: the real binary, headless, ProDOS 8 from `--hd
/// FILE.hdv`; BASIC saves a file; `--writeback` puts the disk back in its
/// file as the same .hdv, now holding the file. Without --writeback the
/// file is untouched.
#[test]
fn the_cli_boots_a_hard_disk_and_writes_it_back_as_an_hdv() {
    let Some(sys) = read(&[SYSTEM, "roms/rom01.bin", CARD_ROM]) else { return };
    let hdv = p8_disk(&sys[0]);
    let dir = std::env::temp_dir().join(format!("honeycrisp-scsi-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |path: &std::path::Path, writeback: bool| {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_honeycrisp"));
        c.args(["--rom", "roms/rom01.bin", "--hd"]).arg(path)
            .args(["--frames", "2400", "--type-delay", "1200", "--type", "NEW\\n10 PRINT 1\\nSAVE /SYSTEM.DISK/CLITEST\\n"]);
        if writeback { c.arg("--writeback"); }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let path = dir.join("p8.hdv");
    std::fs::write(&path, &hdv).unwrap();
    run(&path, false);
    assert!(std::fs::read(&path).unwrap() == hdv, "no --writeback: the file is untouched");
    let log = run(&path, true);
    let after = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(log.contains("saved"), "{log}");
    assert_eq!(after.len(), hdv.len(), "an .hdv in is an .hdv out");
    let v = honeycrisp::prodos::Volume::new(&after);
    assert!(v.entries(2).iter().any(|e| e.name == "CLITEST"), "{log}");
}

// ---- U7b: the drive's sound in the output ----

/// The same boot from the hard disk with the drive's sound on and off: the
/// difference is the drive alone, mixed into the machine's own output in
/// machine time: the spindle at its idle level, and seek clicks well above
/// it; off, the output is the stock machine's. Heard bare (the level the
/// sound was tuned at); from the default place, under the desk, the hum
/// is its own pinned level, ~5 dB over (scsi::acoustic: the places are
/// matched on the clicks).
#[test]
fn the_drives_sound_reaches_the_output_and_can_be_turned_off() {
    use honeycrisp::scsi::room::Place;
    let Some(sys) = read(&[SYSTEM]) else { return };
    let run = |on: bool, place: Place| -> Option<Vec<f32>> {
        let mut m = machine("roms/rom01.bin", vec![p8_disk(&sys[0])])?;
        m.scsi_mut().unwrap().set_drive_sound(on);
        m.scsi_mut().unwrap().set_drive_place(place);
        let mut all = Vec::new();
        for _ in 0..600 {
            m.run_frame();
            all.append(&mut m.sys.sound.samples);
        }
        Some(all)
    };
    let drive = |on: &[f32], off: &[f32]| -> (f64, f64) {
        assert_eq!(on.len(), off.len());
        let diff: Vec<f64> = on.iter().zip(off).map(|(a, b)| (a - b) as f64).collect();
        let rms = (diff.iter().map(|d| d * d).sum::<f64>() / diff.len() as f64).sqrt();
        (rms, diff.iter().fold(0f64, |m, d| m.max(d.abs())))
    };
    let (Some(on), Some(off)) = (run(true, Place::Bare), run(false, Place::Bare)) else { return };
    let (rms, peak) = drive(&on, &off);
    let idle = honeycrisp::scsi::acoustic::IDLE_RMS;
    eprintln!("drive sound, bare: rms {rms:.4} (idle {idle}), peak {peak:.3}");
    assert!((rms - idle).abs() < 0.3 * idle, "the spindle, about its idle level: {rms}");
    assert!(peak > 3.0 * idle, "and seek clicks above it: {peak}");
    assert_eq!(Place::default(), Place::UnderDesk);
    let Some(under) = run(true, Place::default()) else { return };
    let (rms, _) = drive(&under, &off);
    eprintln!("drive sound, under the desk: rms {rms:.4}");
    assert!((rms - 0.0044).abs() < 0.3 * 0.0044, "under the desk, its own pinned hum (~0.0044): {rms}");
}

// ---- #54.1: a drive changes only with the power off ----

/// Reviewer #54.1: swap disk A for B at the same ID while the machine
/// runs, then have BASIC save a file without a restart. The card's
/// firmware still holds A's partition table (card RAM, kept across /RST,
/// #6), so a swap made then is written at A's offsets. A drive changes
/// only with the power off: the swap is refused, the save goes to A, and
/// a Ctrl-Reset changes nothing.
#[test]
fn a_disk_cant_be_swapped_while_the_machine_runs() {
    let Some(sys) = read(&[SYSTEM]) else { return };
    let a = honeycrisp::scsi::apm::from_volumes(&[p8_disk(&sys[0]), honeycrisp::prodos::build(&[], "SECOND", 280).unwrap()]).unwrap();
    let b = honeycrisp::scsi::apm::from_volumes(&[honeycrisp::prodos::build(&[], "OTHER", 4000).unwrap()]).unwrap();
    let Some(mut m) = machine("roms/rom01.bin", vec![a.clone()]) else { return };
    boot_p8(&mut m);
    assert!(card(&mut m).detach(0).unwrap_err().contains("power off"));
    assert!(card(&mut m).attach(1, b.clone()).unwrap_err().contains("power off"));
    m.reset();
    for _ in 0..120 { m.run_frame(); }
    assert!(card(&mut m).detach(0).is_err(), "a Ctrl-Reset isn't the power off");
    let saved = basic(&mut m, "SAVE /SYSTEM.DISK/SWAPPED");
    assert!(!saved.contains("ERR") && !saved.contains("NOT FOUND"), "{saved}");
    let now = card(&mut m).save(0).unwrap().unwrap();
    assert_eq!(now.len(), a.len(), "A, still");
    assert!(honeycrisp::prodos::Volume::new(&now[4 * 512..]).entries(2).iter().any(|e| e.name == "SWAPPED"), "saved to A");
}

// ---- The agent sees the hard disk (Maddy, 2026-10-26) ----

/// Pythia's disk catalog (System::disk_catalog, sent to the agent each turn)
/// lists every ProDOS partition of every attached hard disk, by SCSI ID,
/// beside the floppies: the agent shouldn't have to stumble on /HD1.
#[test]
fn the_agents_catalog_lists_the_hard_disks_partitions() {
    let hd = honeycrisp::scsi::apm::blank(82_020, &["HD1", "HD2"], [0; 4]).unwrap();
    let Some(mut m) = machine("roms/rom01.bin", vec![hd]) else { return };
    let cat = m.sys.disk_catalog();
    assert!(cat.contains("hard disk ID 0: /HD1: (empty)"), "{cat}");
    assert!(cat.contains("hard disk ID 0: /HD2: (empty)"), "{cat}");
    assert!(!cat.contains("no disk in any drive"), "{cat}");
}

// ---- hd-writer U3: Apple's systems and what Threadsnake wrote

/// An 8,192-block BIG, two bitmap blocks, without a name map, its free
/// space from block 4,085
/// (the blocks before marked used: leaks to check(), nothing to ProDOS),
/// so what Threadsnake writes there straddles bitmap blocks 1 and 2.
fn big() -> Vec<u8> {
    let mut v = honeycrisp::prodos::build(&[], "BIG", 8192).unwrap();
    // No name map, as any ProDOS tool makes a volume: Threadsnake reads
    // and writes it by the default spelling, so it sees what ProDOS 8
    // writes there (where a map is, the map alone decides).
    let (o, _) = entries(&v, 2).into_iter().find(|e| e.1 == "PYNAMES").unwrap();
    let key = u16at(&v, o + 0x11);
    v[o] = 0;
    let fc = 2 * 512 + 4 + 0x21;
    let n = u16at(&v, fc) - 1;
    v[fc] = n as u8;
    v[fc + 1] = (n >> 8) as u8;
    let map = u16at(&v, 2 * 512 + 4 + 0x23);
    v[map * 512 + key / 8] |= 0x80 >> (key % 8);
    for k in 0..4085 {
        v[(map + k / 4096) * 512 + (k % 4096) / 8] &= !(0x80 >> (k % 8));
    }
    v
}

/// Palimpsest's Threadsnake with the card holding `hda`: `lines` run at
/// its prompt (each silent), then the card's saved image.
fn threadsnake_writes(hda: Vec<u8>, lines: &[&str]) -> Option<Vec<u8>> {
    let rom = read(&[CARD_ROM])?.remove(0);
    let mut r = honeycrisp::threadsnake::Repl::boot().unwrap();
    r.m.fit_scsi(DEFAULT_SLOT, rom, vec![(0, hda)]).unwrap();
    for l in lines {
        assert_eq!(r.exec(l, 20000).unwrap().text, "", "{l}");
    }
    assert_eq!(r.m.scsi_mut().unwrap().stale_dacks(), 0, "#40.1");
    Some(r.m.scsi_mut().unwrap().save(0).unwrap().unwrap())
}

/// Partition `name` of the .hda `img`.
fn volume_of<'a>(img: &'a [u8], name: &str) -> &'a [u8] {
    let p = honeycrisp::scsi::apm::partitions(img).into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name}"));
    &img[p.start as usize * 512..(p.start + p.size) as usize * 512]
}

/// The blocks of the sapling `name` (its Python name) in `vol`'s root:
/// its index, then data.
fn sapling_blocks(vol: &[u8], name: &str) -> Vec<usize> {
    let e = honeycrisp::prodos::Volume::new(vol).lookup(name).unwrap();
    assert_eq!(e.storage, 2, "{name}: a sapling");
    let mut b = vec![e.key];
    b.extend((0..256).map(|i| vol[e.key * 512 + i] as usize | (vol[e.key * 512 + 256 + i] as usize) << 8).filter(|&k| k != 0));
    b
}

/// hd-writer Verification 4: ProDOS 8 (booted by ROM 01 from the hard
/// disk's first partition) catalogs and loads a file Threadsnake wrote
/// across BIG's two bitmap blocks; a text file ProDOS 8 writes there is
/// then appended from Threadsnake; check() clean throughout.
#[test]
fn prodos8_reads_and_writes_beside_threadsnake_across_two_bitmap_blocks() {
    let Some(sys) = read(&[SYSTEM]) else { return };
    let hda = honeycrisp::scsi::apm::from_volumes(&[p8_disk(&sys[0]), big()]).unwrap();
    let Some(img) = threadsnake_writes(hda, &["f = open('/BIG/hello.txt', 'w'); n = f.write('HELLO ' * 1000); f.close()"]) else { return };
    let b = sapling_blocks(volume_of(&img, "BIG"), "hello.txt");
    assert!(b.iter().any(|&k| k < 4096) && b.iter().any(|&k| k >= 4096), "both bitmap blocks: {b:?}");
    assert!(honeycrisp::prodos::check(volume_of(&img, "BIG")).ok());

    let Some(mut m) = machine("roms/rom01.bin", vec![img]) else { return };
    boot_p8(&mut m);
    let cat = basic(&mut m, "CAT /BIG");
    assert!(cat.contains("HELLO.TXT") && !cat.contains("ERR"), "{cat}");
    let out = basic(&mut m, "BLOAD /BIG/HELLO.TXT,TTXT,A$4000");
    assert!(!out.contains("ERR"), "{out}");
    assert!(m.sys.mem.fast[0x4000..0x4000 + 6000] == b"HELLO ".repeat(1000)[..], "ProDOS 8 loads Threadsnake's bytes");
    type_keys(&mut m, "NEW\r10 D$ = CHR$(4)\r20 PRINT D$\"OPEN /BIG/FROMP8\"\r30 PRINT D$\"WRITE /BIG/FROMP8\"\r");
    type_keys(&mut m, "40 PRINT \"WRITTEN BY PRODOS 8\"\r50 PRINT D$\"CLOSE /BIG/FROMP8\"\r");
    let out = basic(&mut m, "RUN");
    assert!(!out.contains("ERR"), "{out}");
    let p8 = card(&mut m).save(0).unwrap().unwrap();
    assert!(honeycrisp::prodos::check(volume_of(&p8, "BIG")).ok());
    let fromp8 = |vol: &[u8]| {
        let v = honeycrisp::prodos::Volume::new(vol);
        v.read(&v.lookup("FROMP8").expect("FROMP8"))
    };
    let mine = fromp8(volume_of(&p8, "BIG"));
    assert!(mine.starts_with(b"WRITTEN BY PRODOS 8"), "{mine:?}");

    let Some(img) = threadsnake_writes(p8.clone(), &["f = open('/BIG/FROMP8', 'a'); n = f.write('AND THREADSNAKE\\n'); f.close()"]) else { return };
    let vol = volume_of(&img, "BIG");
    let rep = honeycrisp::prodos::check(vol);
    assert!(rep.ok() && rep.leaks.iter().all(|&k| k < 4085), "{:?} {:?}", rep.errors, rep.leaks);
    assert_eq!(fromp8(vol), [&mine[..], b"AND THREADSNAKE\r"].concat(), "appended");
}

/// hd-writer Verification 4: GS/OS 6.0.4 (Apple's drivers, booted from
/// the hard disk's first partition) mounts BIG after Threadsnake wrote
/// across its two bitmap blocks: its icon in the Finder's column, below
/// System.Disk's, and no dialog (screenshot target/scsi_hdwriter_big.png).
#[test]
fn gsos_mounts_a_volume_threadsnake_wrote_across_two_bitmap_blocks() {
    let Some(sys) = system_with_scsi_drivers() else { return };
    let hda = honeycrisp::scsi::apm::from_volumes(&[sys.clone(), big()]).unwrap();
    let Some(img) = threadsnake_writes(hda, &["f = open('/BIG/hello.txt', 'w'); n = f.write('HELLO ' * 1000); f.close()"]) else { return };
    let b = sapling_blocks(volume_of(&img, "BIG"), "hello.txt");
    assert!(b.iter().any(|&k| k < 4096) && b.iter().any(|&k| k >= 4096), "{b:?}");
    let Some(mut with) = machine("roms/rom01.bin", vec![img]) else { return };
    assert!(reach_finder(&mut with, 12000).is_some(), "{}", text_screen(&with));
    let Some(mut without) = machine("roms/rom01.bin", vec![honeycrisp::scsi::apm::from_volumes(&[sys]).unwrap()]) else { return };
    assert!(reach_finder(&mut without, 12000).is_some());
    for _ in 0..600 {
        with.run_frame();
        without.run_frame();
    }
    write_png("target/scsi_hdwriter_big.png", &with);
    // (System.Disk's icon, the first, may differ by its selection
    // highlight; BIG's is the one below it, and no dialog is up.)
    let g = icon_groups(&with, &without);
    assert!(g.iter().all(|&(_, h)| h <= 40), "no dialog: {g:?}");
    assert!(g.iter().any(|&(y, h)| y > 60 && (10..=40).contains(&h)), "BIG's icon below System.Disk's: {g:?}");
    assert_eq!(card(&mut with).stale_dacks(), 0);
}

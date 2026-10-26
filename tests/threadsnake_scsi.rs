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

// ---- hd-writer: the writer on hard-disk partitions (docs/design/hd-writer.md)

fn syms() -> std::collections::HashMap<String, u32> {
    honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap().symbols
}

fn peek16(r: &mut Repl, at: u32) -> u16 {
    use honeycrisp::cpu::Bus;
    Bus::read(&mut r.m.sys, at) as u16 | (Bus::read(&mut r.m.sys, at + 1) as u16) << 8
}

fn poke16(r: &mut Repl, at: u32, v: u16) {
    use honeycrisp::cpu::Bus;
    Bus::write(&mut r.m.sys, at, v as u8);
    Bus::write(&mut r.m.sys, at + 1, (v >> 8) as u8);
}

/// The volumes read, as any path to the writer reads them first: the
/// card is looked for there (sc_scan). Before the first `wcall`: a
/// statement after a `call` isn't supported.
fn prime(r: &mut Repl) {
    r.exec("import os; os.listdir('/')", 6000).unwrap();
}

/// A writer routine (`name`, a LONG entry) on unit `unit`, in a writer's
/// session (pd_begin .. pd_done, pd_wchk set as the natives set it):
/// (A, carry).
fn wcall(r: &mut Repl, s: &std::collections::HashMap<String, u32>, unit: u8, name: &str, a: u16) -> (u16, bool) {
    r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
    poke16(r, s["pd_wchk"], 1);
    poke16(r, s["pd_unit"], unit as u16);
    let c = r.call(s[name], a, 400_000_000).unwrap();
    r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
    (c.a, c.p & 1 != 0)
}

fn vol(blocks: usize) -> Vec<u8> {
    build(&[file("a.txt", "a\n")], "HD1", blocks).unwrap()
}

/// U1: pw_vol takes a hard-disk partition's header when its total fits
/// the partition (the card's STATUS; lead #8: at most min(size, 65,535)),
/// with ceil(total / 4096) bitmap blocks inside the volume; else $5A.
#[test]
fn u1_pw_vol_takes_a_hard_disk_partitions_header() {
    let s = syms();
    for blocks in [4096usize, 4097, 32768, 65535] {
        let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[vol(blocks)]).unwrap())]) else { return };
        prime(&mut r);
        assert!(!wcall(&mut r, &s, 3, "pw_vol_l", 0).1, "{blocks} blocks");
        assert_eq!(peek16(&mut r, s["pw_tot"]) as usize, blocks);
        assert_eq!(peek16(&mut r, s["pw_bmap"]), 6);
        assert_eq!(peek16(&mut r, s["pw_nb"]) as usize, blocks.div_ceil(4096), "{blocks}: its bitmap blocks");
        assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
    }
}

/// U1, lead #8: a header total past the partition's usable size, or a
/// bitmap range outside the volume (or before block 3): $5A, nothing
/// written. (A total short of the partition is taken: u1b's pins.)
#[test]
fn u1_pw_vol_refuses_a_hard_disk_header_that_cant_be_its_partitions() {
    let s = syms();
    let total = 4 + 0x25;
    let bmap = 4 + 0x23;
    let cases: Vec<(&str, usize, Box<dyn Fn(&mut Vec<u8>)>)> = vec![
        ("the total one over", 4096, Box::new(|v: &mut Vec<u8>| { v[2 * 512 + total] = 0x01; })),  // 4096 -> 4097
        ("the bitmap's last block past the end", 4097, Box::new(|v: &mut Vec<u8>| { v[2 * 512 + bmap] = 0x00; v[2 * 512 + bmap + 1] = 0x10; })), // 4096 + 2 > 4097
        ("the bitmap before block 3", 4097, Box::new(|v: &mut Vec<u8>| { v[2 * 512 + bmap] = 2; })),
        // (reviewer #2.2: bmap + nb wraps 16 bits: $FFF8 + 16)
        ("the bitmap at $FFF8 of 65,535", 65535, Box::new(|v: &mut Vec<u8>| { v[2 * 512 + bmap] = 0xF8; v[2 * 512 + bmap + 1] = 0xFF; })),
    ];
    for (what, blocks, patch) in cases {
        let mut v = vol(blocks);
        patch(&mut v);
        let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v]).unwrap())]) else { return };
        prime(&mut r);
        assert_eq!(wcall(&mut r, &s, 3, "pw_vol_l", 0), (0x5A, true), "{what}");
        assert!(!r.m.scsi_mut().unwrap().dirty(0), "{what}: nothing written");
    }
    // The last block of the bitmap may be the volume's last.
    let mut v = vol(4097);
    v[2 * 512 + bmap] = 0xFF;
    v[2 * 512 + bmap + 1] = 0x0F; // 4095 + 2 = 4097
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v]).unwrap())]) else { return };
    prime(&mut r);
    assert!(!wcall(&mut r, &s, 3, "pw_vol_l", 0).1, "the bitmap ending at the volume's last block");
}

/// U1: the floppies' totals are as they were (280 on unit 0, 1,600 on 1
/// and 2), one bitmap block.
#[test]
fn u1_pw_vol_keeps_the_floppies_totals() {
    let s = syms();
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &build(&[file("a.txt", "a\n")], "FIVE", 280).unwrap()).unwrap();
    r.insert_disk_at(0, &build(&[file("b.txt", "b\n")], "THREE", 1600).unwrap()).unwrap();
    prime(&mut r);
    for (unit, blocks) in [(0u8, 280u16), (1, 1600)] {
        assert!(!wcall(&mut r, &s, unit, "pw_vol_l", 0).1, "unit {unit}");
        assert_eq!(peek16(&mut r, s["pw_tot"]), blocks);
        assert_eq!(peek16(&mut r, s["pw_nb"]), 1);
    }
    let mut bad = build(&[file("a.txt", "a\n")], "FIVE", 280).unwrap();
    bad[2 * 512 + 4 + 0x25] = 0x19; // 281
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &bad).unwrap();
    prime(&mut r);
    assert_eq!(wcall(&mut r, &s, 0, "pw_vol_l", 0), (0x5A, true));
}

/// Reviewer #2.4, lead #3 (stop-the-line class): the card doesn't bound a
/// block to its partition (verifier #6: unit 3's block 4098 is HD2's
/// header), so a hard-disk block at or past its partition's size is $2D
/// before the card is called. The last block inside is read.
#[test]
fn u1b_a_block_past_its_partition_is_refused_before_the_card_is_called() {
    let s = syms();
    let img = honeycrisp::scsi::apm::from_volumes(&[vol(4096), build(&[file("b.txt", "b\n")], "HDTWO", 2048).unwrap()]).unwrap();
    let Some(mut r) = repl(vec![(0, img.clone())]) else { return };
    prime(&mut r);
    let enter = s["sc_enter"] & 0xFFFF;
    for (unit, block, want) in [(3u8, 4095u16, (0u16, false)), (3, 4096, (0x2D, true)), (3, 4098, (0x2D, true)), (3, 0xFFFF, (0x2D, true)),
                                (4, 2047, (0, false)), (4, 2048, (0x2D, true))] {
        r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
        poke16(&mut r, s["pd_unit"], unit as u16);
        let mut calls = 0;
        let c = r.call_hook(s["pd_blk_l"], block, 400_000_000, enter, |_| calls += 1).unwrap();
        r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
        assert_eq!((c.a, c.p & 1 != 0), want, "unit {unit} block {block}");
        assert_eq!(calls, if want.1 { 0 } else { 1 }, "unit {unit} block {block}: the card called");
    }
    assert!(!r.m.scsi_mut().unwrap().dirty(0));
}

/// A locked .2mg (2IMG flags bit 31) holding the volume `v`.
fn locked_2mg(v: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 64];
    h[..4].copy_from_slice(b"2IMG");
    h[4..8].copy_from_slice(b"TEST");
    h[8] = 64;
    h[0x0A] = 1;
    h[0x0C] = 1; // ProDOS order
    h[0x13] = 0x80; // locked
    h[0x14..0x18].copy_from_slice(&((v.len() / 512) as u32).to_le_bytes());
    h[0x18] = 64;
    h[0x1C..0x20].copy_from_slice(&(v.len() as u32).to_le_bytes());
    [h, v.to_vec()].concat()
}

/// Partition `n` of the card's disk 0 (an .hda), as it stands now.
fn part(r: &mut Repl, n: usize) -> Vec<u8> {
    let img = r.m.scsi_mut().unwrap().save(0).unwrap().unwrap();
    let parts: Vec<_> = honeycrisp::scsi::apm::partitions(&img).into_iter().filter(|p| honeycrisp::scsi::apm::rom_takes_as_prodos(&p.kind)).collect();
    let p = &parts[n];
    img[p.start as usize * 512..(p.start + p.size) as usize * 512].to_vec()
}

fn data(seed: u8) -> Vec<u8> {
    (0..512).map(|i| (i as u8).wrapping_mul(37) ^ seed ^ (i >> 8) as u8).collect()
}

/// pd_wblk of `bytes` to block `block` of unit `unit`: (A, carry), and
/// how many times the card was called (sc_enter).
fn hd_wblk(r: &mut Repl, s: &std::collections::HashMap<String, u32>, unit: u8, block: u16, bytes: &[u8]) -> ((u16, bool), usize) {
    use honeycrisp::cpu::Bus;
    r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
    poke16(r, s["pd_unit"], unit as u16);
    for (i, &b) in bytes.iter().enumerate() {
        Bus::write(&mut r.m.sys, s["PD_BUF_L"] + i as u32, b);
    }
    let mut calls = 0;
    let c = r.call_hook(s["pd_wblk_l"], block, 400_000_000, s["sc_enter"] & 0xFFFF, |_| calls += 1).unwrap();
    r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
    ((c.a, c.p & 1 != 0), calls)
}

/// U2a: pd_wblk writes a hard-disk block through the card's WRITE BLOCK
/// and reads it back; past the partition it is $2D with the card never
/// called (reviewer #2.4); the next partition is untouched.
#[test]
fn u2a_pd_wblk_writes_a_hard_disk_block_through_the_card() {
    let s = syms();
    let hd2 = build(&[file("b.txt", "b\n")], "HDTWO", 2048).unwrap();
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[vol(4096), hd2.clone()]).unwrap())]) else { return };
    prime(&mut r);
    let before = part(&mut r, 0);
    let (res, calls) = hd_wblk(&mut r, &s, 3, 100, &data(1));
    assert_eq!(res, (0, false));
    assert!(calls >= 2, "a write and a read-back: {calls}");
    let after = part(&mut r, 0);
    assert_eq!(&after[100 * 512..101 * 512], &data(1)[..], "the block written");
    assert!((0..4096).filter(|&k| k != 100).all(|k| after[k * 512..k * 512 + 512] == before[k * 512..k * 512 + 512]), "nothing else");
    let (res, calls) = hd_wblk(&mut r, &s, 4, 2047, &data(2));
    assert_eq!(res, (0, false), "HD2's last block");
    assert!(calls >= 2);
    assert_eq!(&part(&mut r, 1)[2047 * 512..], &data(2)[..]);
    let (hd1, hd2) = (part(&mut r, 0), part(&mut r, 1));
    for (unit, block) in [(3u8, 4096u16), (3, 4098), (4, 2048), (4, 0xFFFF)] {
        assert_eq!(hd_wblk(&mut r, &s, unit, block, &data(3)), ((0x2D, true), 0), "unit {unit} block {block}: refused, the card not called");
    }
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
    assert!(part(&mut r, 0) == hd1 && part(&mut r, 1) == hd2);
}

/// U2a: write-protect. The SmartPort way first: a status byte with bit 2
/// (media write-protected) is $2B (Errno 30) before any WRITE BLOCK, and
/// pd_wprot says so; pinned by setting the bit as the STATUS returns,
/// since this card never sets it. On this card a locked disk's STATUS is
/// $F8 like any other (measured), and its WRITE BLOCK fails with the
/// card's own $27 (the drive's DATA PROTECT sense): refused, nothing
/// written, whatever the number.
#[test]
fn u2a_a_write_protected_hard_disk_writes_nothing() {
    let s = syms();
    let v = vol(4096);
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v.clone()]).unwrap())]) else { return };
    prime(&mut r);
    assert_eq!(wcall(&mut r, &s, 3, "pd_wprot_l", 0), (0, false), "writable");
    let st = s["sc_wprot@st"];
    let protect = |m: &mut honeycrisp::machine::Machine| {
        let b = honeycrisp::cpu::Bus::read(&mut m.sys, s["sp_st"]);
        honeycrisp::cpu::Bus::write(&mut m.sys, s["sp_st"], b | 0x04);
    };
    r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
    poke16(&mut r, s["pd_unit"], 3);
    let c = r.call_hook(s["pd_wprot_l"], 0, 400_000_000, st, protect).unwrap();
    assert_eq!((c.a, c.p & 1 != 0), (0x2B, true), "pd_wprot: bit 2");
    for (i, b) in data(1).iter().enumerate() {
        honeycrisp::cpu::Bus::write(&mut r.m.sys, s["PD_BUF_L"] + i as u32, *b);
    }
    let c = r.call_hook(s["pd_wblk_l"], 100, 400_000_000, st, protect).unwrap();
    assert_eq!((c.a, c.p & 1 != 0), (0x2B, true), "pd_wblk: bit 2");
    r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "bit 2: nothing written");
    // A locked .2mg: the card's own answer, nothing written.
    let Some(mut r) = repl(vec![(0, locked_2mg(&v))]) else { return };
    prime(&mut r);
    assert_eq!(hd_wblk(&mut r, &s, 3, 100, &data(1)).0, (0x27, true), "the card's WRITE BLOCK error");
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "locked: nothing written");
    assert_eq!(r.m.scsi_mut().unwrap().save(0).unwrap().unwrap(), locked_2mg(&v), "locked: the image as it was");
}

/// A disk whose first partition holds `v` and is `size` blocks (the map
/// entry patched; `size` - v's blocks padding after it, the second entry
/// made Apple_Free so it's no unit). Lead #8's shapes.
fn roomy(v: &[u8], size: u32) -> Vec<u8> {
    let pad = vec![0u8; (size as usize - v.len() / 512).max(1) * 512];
    let mut d = honeycrisp::scsi::apm::from_volumes(&[v.to_vec(), pad]).unwrap();
    d[2 * 512 + 12..2 * 512 + 16].copy_from_slice(&size.to_be_bytes());
    let ty = &mut d[3 * 512 + 48..3 * 512 + 80];
    ty.fill(0);
    ty[..10].copy_from_slice(b"Apple_Free");
    let parts = honeycrisp::scsi::apm::partitions(&d);
    assert!(parts.iter().any(|p| p.size == size && honeycrisp::scsi::apm::rom_takes_as_prodos(&p.kind)), "{parts:?}");
    d
}

/// Lead #8: the usable size is min(size, 65,535), and a volume short of
/// its partition is writable; every block at or past the volume's total
/// is $2D before the card is called, so a write stays strictly inside.
#[test]
fn u1b_a_volume_short_of_its_partition_is_writable_inside_its_total() {
    let s = syms();
    for (blocks, size) in [(65535usize, 82029u32), (60000, 65536), (4096, 4097)] {
        let Some(mut r) = repl(vec![(0, roomy(&vol(blocks), size))]) else { return };
        prime(&mut r);
        assert!(!wcall(&mut r, &s, 3, "pw_vol_l", 0).1, "{blocks} in {size}: taken");
        assert_eq!(peek16(&mut r, s["pw_tot"]) as usize, blocks);
        let last = blocks as u16 - 1;
        assert_eq!(hd_wblk(&mut r, &s, 3, last, &data(5)).0, (0, false), "{blocks} in {size}: its last block written");
        for b in [blocks as u32, size - 1, 65535].into_iter().filter(|&b| b <= 0xFFFF) {
            assert_eq!(hd_wblk(&mut r, &s, 3, b as u16, &data(6)), ((0x2D, true), 0), "{blocks} in {size}: block {b}");
        }
        let img = r.m.scsi_mut().unwrap().save(0).unwrap().unwrap();
        let p = honeycrisp::scsi::apm::partitions(&img).into_iter().find(|p| p.size == size).unwrap();
        let at = |k: usize| (p.start as usize + k) * 512;
        assert_eq!(&img[at(last as usize)..at(last as usize) + 512], &data(5)[..]);
        assert!(img[at(blocks)..at(size as usize)].iter().all(|&b| b == 0), "{blocks} in {size}: nothing past the volume touched");
    }
}

/// Lead #8: a STATUS that fails at the scan is an unknown size: the unit's
/// blocks are all $2D, and its writes are refused.
#[test]
fn u1b_a_failed_status_refuses_the_unit() {
    let s = syms();
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[vol(4096)]).unwrap())]) else { return };
    let res = s["sc_stat@res"];
    r.exec_hook("import os; print(len(os.listdir('/')))", 6000, res, &mut |m| m.cpu.a = 0x0027).unwrap();
    assert_eq!(wcall(&mut r, &s, 3, "pw_vol_l", 0), (0x2D, true), "block 2 itself out of reach");
    assert_eq!(hd_wblk(&mut r, &s, 3, 100, &data(1)), ((0x2D, true), 0));
    assert!(!r.m.scsi_mut().unwrap().dirty(0));
}

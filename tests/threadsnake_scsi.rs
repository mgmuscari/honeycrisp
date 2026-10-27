//! U8: Threadsnake reads the Apple II SCSI Card's hard disks
//! (docs/design/scsi-hard-disk.md; mailbox #2, #7: through the card's own
//! SmartPort entry, every partition a unit). Palimpsest, the built-in ROM;
//! the card's ROM from `roms/341-0437-A.bin` (skips without it).

use honeycrisp::prodos::{build, check, Node, Volume};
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

// ---- U2: the bitmap layer on multi-block bitmaps, through Threadsnake

const EIO: &str = "OSError: [Errno 5] Input/output error";
const NOSPC: &str = "OSError: [Errno 28] No space left on device\n";

fn w16(img: &[u8], blk: usize, off: usize) -> usize {
    img[blk * 512 + off] as usize | (img[blk * 512 + off + 1] as usize) << 8
}

/// Block k used in `img`'s bitmap (any number of bitmap blocks).
fn used(img: &[u8], k: usize) -> bool {
    let map = w16(img, 2, 4 + 0x23);
    img[(map + k / 4096) * 512 + (k % 4096) / 8] & (0x80 >> (k % 8)) == 0
}

fn set_used(img: &mut [u8], k: usize, on: bool) {
    let map = w16(img, 2, 4 + 0x23);
    let at = (map + k / 4096) * 512 + (k % 4096) / 8;
    if on { img[at] &= !(0x80 >> (k % 8)) } else { img[at] |= 0x80 >> (k % 8) }
}

/// A `blocks`-block HD1 whose free space starts at `first` (blocks
/// before it marked used: leaks to check(), never errors), with keep.txt.
fn hd_from(blocks: usize, first: usize) -> Vec<u8> {
    let mut v = build(&[file("keep.txt", "kept\n")], "HD1", blocks).unwrap();
    for k in 0..first {
        set_used(&mut v, k, true);
    }
    v
}

fn hd_repl(v: &[u8]) -> Option<Repl> {
    let mut r = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v.to_vec()]).unwrap())])?;
    prime(&mut r);
    Some(r)
}

/// check() passes and nothing the volume had is lost; returns the leaks.
fn sound(img: &[u8]) -> Vec<usize> {
    let rep = check(img);
    assert!(rep.ok(), "{:?}", rep.errors);
    let v = Volume::new(img);
    assert_eq!(v.read(&v.lookup("keep.txt").unwrap()), b"kept\n", "keep.txt intact");
    rep.leaks
}

fn blocks_of(img: &[u8], name: &str) -> Vec<usize> {
    let v = Volume::new(img);
    let e = v.lookup(name).unwrap();
    let mut out = vec![e.key];
    if e.storage == 2 {
        out.extend((0..256).map(|i| img[e.key * 512 + i] as usize | (img[e.key * 512 + 256 + i] as usize) << 8).filter(|&b| b != 0));
    }
    out
}

/// U2: a file written, appended and replaced across the 4,095/4,096
/// bitmap boundary: check() clean (no leaks), the bytes read back by the
/// host, and its blocks on both sides of the boundary.
#[test]
fn u2_a_file_straddles_the_bitmap_boundary() {
    let v = hd_from(4600, 4090);
    let Some(mut r) = hd_repl(&v) else { return };
    let want = |n: usize, c: char| c.to_string().repeat(n);
    assert_eq!(say(&mut r, "f = open('/big.txt', 'w'); n = f.write('a' * 9000); f.close()"), "");
    let img = part(&mut r, 0);
    let leaks = sound(&img);
    assert!(leaks.iter().all(|&k| k < 4090), "no new leak: {leaks:?}");
    let vv = Volume::new(&img);
    assert_eq!(vv.read(&vv.lookup("big.txt").unwrap()), want(9000, 'a').into_bytes());
    let b = blocks_of(&img, "big.txt");
    assert!(b.iter().any(|&k| k < 4096) && b.iter().any(|&k| k >= 4096), "both sides: {b:?}");
    assert_eq!(say(&mut r, "f = open('/big.txt', 'a'); n = f.write('b' * 5000); f.close()"), "");
    let img = part(&mut r, 0);
    assert!(sound(&img).iter().all(|&k| k < 4090));
    let vv = Volume::new(&img);
    assert_eq!(vv.read(&vv.lookup("big.txt").unwrap()), (want(9000, 'a') + &want(5000, 'b')).into_bytes());
    assert_eq!(say(&mut r, "f = open('/big.txt', 'w'); n = f.write('c' * 12000); f.close()"), "");
    let img = part(&mut r, 0);
    assert!(sound(&img).iter().all(|&k| k < 4090), "the old file's blocks given back");
    let vv = Volume::new(&img);
    assert_eq!(vv.read(&vv.lookup("big.txt").unwrap()), want(12000, 'c').into_bytes());
    assert_eq!(say(&mut r, "print(open('/big.txt').read() == 'c' * 12000)"), "True\n", "Threadsnake reads it back");
}

/// U2: a partition filled to full: Errno 28; the close gives the blocks
/// back, the free count as before (Volume::free_blocks); the bitmap
/// straddled. And a 'w' that can't fit leaves the old file.
#[test]
fn u2_a_partition_fills_to_full_and_gives_back() {
    let v = hd_from(4110, 4080);
    let free0 = Volume::new(&v).free_blocks();
    assert_eq!(free0, 30);
    let Some(mut r) = hd_repl(&v) else { return };
    assert_eq!(say(&mut r, "f = open('/fill.txt', 'w')"), "");
    assert_eq!(say(&mut r, "f.write('y' * 40000)"), NOSPC);
    let full = part(&mut r, 0);
    assert_eq!(Volume::new(&full).free_blocks(), 0, "full");
    assert!(check(&full).ok());
    assert_eq!(say(&mut r, "f.close()"), NOSPC, "the close says why");
    let after = part(&mut r, 0);
    assert_eq!(Volume::new(&after).free_blocks(), free0, "given back");
    sound(&after);
    assert!(Volume::new(&after).lookup("fill.txt").is_none());
    // A file that fits, then a 'w' over it that doesn't: the old one stays.
    assert_eq!(say(&mut r, "f = open('/f.txt', 'w'); n = f.write('z' * 6000); f.close()"), "");
    let mid = part(&mut r, 0);
    let free1 = Volume::new(&mid).free_blocks();
    assert_eq!(say(&mut r, "f = open('/f.txt', 'w')"), "");
    assert_eq!(say(&mut r, "f.write('q' * 40000)"), NOSPC);
    assert_eq!(say(&mut r, "f.close()"), NOSPC);
    let end = part(&mut r, 0);
    assert_eq!(Volume::new(&end).free_blocks(), free1);
    sound(&end);
    let ve = Volume::new(&end);
    assert_eq!(ve.read(&ve.lookup("f.txt").unwrap()), vec![b'z'; 6000], "the old file kept");
}

/// U2: a 65,535-block partition's last block, in its 16th bitmap block,
/// is allocated: a write runs to Errno 28 with every block taken, check()
/// clean; the close gives them back.
#[test]
fn u2_the_last_block_of_a_65535_block_partition_is_allocated() {
    let v = hd_from(65535, 65500);
    let free0 = Volume::new(&v).free_blocks();
    assert_eq!(free0, 35);
    assert!(!used(&v, 65534));
    let Some(mut r) = hd_repl(&v) else { return };
    assert_eq!(say(&mut r, "f = open('/end.txt', 'w')"), "");
    assert_eq!(say(&mut r, "f.write('e' * 30000)"), NOSPC);
    let full = part(&mut r, 0);
    assert!(used(&full, 65534), "the last block taken");
    assert_eq!(Volume::new(&full).free_blocks(), 0);
    assert!(check(&full).ok());
    assert_eq!(say(&mut r, "f.close()"), NOSPC);
    let after = part(&mut r, 0);
    assert_eq!(Volume::new(&after).free_blocks(), free0, "given back");
    sound(&after);
    // A file that fits, read back by both sides.
    assert_eq!(say(&mut r, "f = open('/end.txt', 'w'); n = f.write('e' * 7000); f.close()"), "");
    let img = part(&mut r, 0);
    sound(&img);
    let ve = Volume::new(&img);
    assert_eq!(ve.read(&ve.lookup("end.txt").unwrap()), vec![b'e'; 7000]);
    assert!(blocks_of(&img, "end.txt").iter().all(|&k| k >= 65500));
    assert_eq!(say(&mut r, "print(len(open('/end.txt').read()))"), "7000\n");
}

/// U2: a host-built volume whose bitmap doesn't mark its own second
/// bitmap block used is refused (EIO: $5A), nothing written.
#[test]
fn u2_a_bitmap_that_frees_its_own_block_is_refused() {
    let mut v = build(&[file("keep.txt", "kept\n")], "HD1", 8192).unwrap();
    let map = w16(&v, 2, 4 + 0x23);
    set_used(&mut v, map + 1, false);
    let Some(mut r) = hd_repl(&v) else { return };
    assert!(say(&mut r, "f = open('/new.txt', 'w'); f.write('x'); f.close()").starts_with(EIO));
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
}

/// Reviewer #2.1, lead #3: A1 on a hard disk. A folder's next pointer
/// aimed at the second bitmap block, its prev bytes forged to pass the
/// prev-link check: refused, nothing written.
#[test]
fn u2_a_folder_chain_into_a_later_bitmap_block_is_refused() {
    let sub: Vec<Node> = (0..11).map(|i| file(&format!("s{i}.txt"), "s\n")).collect();
    let mut v = build(&[Node::Dir("sub".into(), sub)], "HD1", 8192).unwrap();
    let map = w16(&v, 2, 4 + 0x23);
    let key = Volume::new(&v).lookup("sub").unwrap().key;
    assert_eq!(w16(&v, key, 2), 0, "sub's key block is its only block (11 files, PYNAMES, the header)");
    v[key * 512 + 2] = (map + 1) as u8;
    v[key * 512 + 3] = ((map + 1) >> 8) as u8;
    v[(map + 1) * 512] = key as u8; // its prev: forged
    v[(map + 1) * 512 + 1] = (key >> 8) as u8;
    let Some(mut r) = hd_repl(&v) else { return };
    assert!(say(&mut r, "f = open('/sub/new.txt', 'w'); f.write('x'); f.close()").starts_with(EIO));
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
}

/// Snapshots of partition 0 before every pd_wblk while `line` runs.
fn cuts_during(r: &mut Repl, line: &str) -> Vec<Vec<u8>> {
    let wblk = syms()["pd_wblk"];
    r.type_line(line);
    let tx0 = r.m.sys.scc.b.tx.len();
    let mut cuts = Vec::new();
    for i in 0..2_000_000_000u64 {
        if ((r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32) == wblk {
            cuts.push(part(r, 0));
        }
        r.m.cpu.step(&mut r.m.sys);
        if i % 4096 == 0 && r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") {
            break;
        }
    }
    cuts
}

/// U2, crash safety (the a5 harness on a hard disk): an allocation and a
/// close whose frees each span two bitmap blocks; a power cut before any
/// block write leaves a disk check() passes, keep.txt and the old file
/// intact.
#[test]
fn u2_every_power_cut_across_two_bitmap_blocks_is_safe() {
    let v = hd_from(4600, 4088);
    let Some(mut r) = hd_repl(&v) else { return };
    // An allocation across the boundary (a pool refill of up to 16).
    let cuts = cuts_during(&mut r, "f = open('/old.txt', 'w'); n = f.write('o' * 9000); f.close()");
    assert!(cuts.len() > 4, "{}", cuts.len());
    for (k, c) in cuts.iter().enumerate() {
        assert!(check(c).ok(), "alloc cut {k}: {:?}", check(c).errors);
        sound(c);
    }
    let before = part(&mut r, 0);
    let b = blocks_of(&before, "old.txt");
    assert!(b.iter().any(|&k| k < 4096) && b.iter().any(|&k| k >= 4096), "old.txt straddles: {b:?}");
    // A replace: the close frees old.txt's blocks, on both sides.
    let cuts = cuts_during(&mut r, "f = open('/old.txt', 'w'); n = f.write('n' * 300); f.close()");
    assert!(cuts.len() > 2);
    for (k, c) in cuts.iter().enumerate() {
        assert!(check(c).ok(), "free cut {k}: {:?}", check(c).errors);
        sound(c);
        let vc = Volume::new(c);
        let got = vc.read(&vc.lookup("old.txt").unwrap());
        assert!(got == vec![b'o'; 9000] || got == vec![b'n'; 300], "cut {k}: old.txt old or new");
    }
    let after = part(&mut r, 0);
    assert!(sound(&after).iter().all(|&k| k < 4088), "no leak at the end");
}

// ---- U3: the write path, end to end

/// U3: a file Threadsnake writes on a hard disk survives the .hda's save
/// and reload (a fresh machine reads it), and the card's PDMA never moved
/// a byte with DRQ low (stale_dacks, #40.1).
#[test]
fn u3_a_threadsnake_file_survives_saving_and_reloading_the_hda() {
    let v = hd_from(8192, 4085);
    let hd2 = build(&[file("b.txt", "b\n")], "HDTWO", 2048).unwrap();
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v, hd2.clone()]).unwrap())]) else { return };
    prime(&mut r);
    assert_eq!(say(&mut r, "save('hello', 'print(\"hello from the hard disk\")\\n')"), "");
    assert_eq!(say(&mut r, "f = open('/HDTWO/note.txt', 'w'); n = f.write('n' * 3000); f.close()"), "");
    assert_eq!(r.m.scsi_mut().unwrap().stale_dacks(), 0, "#40.1");
    let saved = r.m.scsi_mut().unwrap().save(0).unwrap().unwrap();
    let Some(mut r) = repl(vec![(0, saved.clone())]) else { return };
    assert_eq!(say(&mut r, "import hello"), "hello from the hard disk\n");
    assert_eq!(say(&mut r, "print(len(open('/HDTWO/note.txt').read()))"), "3000\n");
    let parts: Vec<_> = honeycrisp::scsi::apm::partitions(&saved).into_iter().filter(|p| honeycrisp::scsi::apm::rom_takes_as_prodos(&p.kind)).collect();
    for p in &parts {
        let vol = &saved[p.start as usize * 512..(p.start + p.size) as usize * 512];
        let rep = check(vol);
        assert!(rep.ok(), "{}: {:?}", p.name, rep.errors);
    }
}

/// U3: a locked image refuses a Threadsnake write: an OSError, the image
/// byte for byte as it was (this card reports the lock only through its
/// WRITE BLOCK's $27: mailbox #10).
#[test]
fn u3_a_locked_hard_disk_refuses_a_threadsnake_write() {
    let v = vol(4096);
    let Some(mut r) = repl(vec![(0, locked_2mg(&v))]) else { return };
    prime(&mut r);
    let out = say(&mut r, "f = open('/new.txt', 'w'); f.write('x'); f.close()");
    assert!(out.starts_with("OSError"), "{out}");
    assert!(!r.m.scsi_mut().unwrap().dirty(0));
    assert_eq!(r.m.scsi_mut().unwrap().save(0).unwrap().unwrap(), locked_2mg(&v));
    assert_eq!(say(&mut r, "print(open('/a.txt').read(), end='')"), "a\n", "still read");
}

// ---- U2b: the bitmap fence (reviewer #13, verifier #14, lead #16)

/// Verifier #14's forgery: the root's SUB entry keyed at block `to`, whose
/// bytes become a folder's key block (prev/next 0, $E3 "SUB", 27 0D, slot
/// 1 free).
fn forge_sub_into(v: &mut [u8], to: usize) {
    let e = (1..13).map(|s| 2 * 512 + 4 + 39 * s).find(|&e| v[e] >> 4 == 0xD && &v[e + 1..e + 4] == b"SUB").expect("SUB");
    v[e + 0x11] = to as u8;
    v[e + 0x12] = (to >> 8) as u8;
    let b = to * 512;
    v[b..b + 4].fill(0);
    v[b + 4] = 0xE3;
    v[b + 5..b + 8].copy_from_slice(b"SUB");
    v[b + 0x23] = 0x27;
    v[b + 0x24] = 0x0D;
    v[b + 0x2B] = 0;
}

/// Lead #16 pin (a): a folder keyed at the second bitmap block (a forged
/// header there): a create in it is refused (EIO), the image byte for
/// byte as it was; nothing else was ever at risk.
#[test]
fn u2b_a_folder_keyed_into_a_bitmap_block_is_refused_with_nothing_written() {
    let mut v = build(&[file("keep.txt", "kept\n"), Node::Dir("sub".into(), vec![file("s.txt", "s\n")])], "HD1", 8192).unwrap();
    forge_sub_into(&mut v, 7);
    let hda = honeycrisp::scsi::apm::from_volumes(&[v]).unwrap();
    let Some(mut r) = repl(vec![(0, hda.clone())]) else { return };
    prime(&mut r);
    let out = say(&mut r, "f = open('/sub/new.txt', 'w'); n = f.write('x' * 2000); f.close()");
    assert!(out.starts_with(EIO), "{out}");
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
    assert!(r.m.scsi_mut().unwrap().save(0).unwrap().unwrap() == hda);
}

/// Lead #16, the fence itself: in a writer's session, pd_wblk writes no
/// boot block and no bitmap block but the bitmap layer's own (pw_bmflush):
/// $5A, the card not called. Outside a writer's session it's untouched.
#[test]
fn u2b_pd_wblk_fences_the_boot_and_bitmap_blocks_in_a_writers_session() {
    let s = syms();
    let v = vol(8192);
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[v]).unwrap())]) else { return };
    prime(&mut r);
    assert!(!wcall(&mut r, &s, 3, "pw_vol_l", 0).1);
    let fenced = |r: &mut Repl, block: u16| {
        use honeycrisp::cpu::Bus;
        r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
        poke16(r, s["pd_wchk"], 1);
        poke16(r, s["pd_unit"], 3);
        for (i, b) in data(9).iter().enumerate() {
            Bus::write(&mut r.m.sys, s["PD_BUF_L"] + i as u32, *b);
        }
        let mut calls = 0;
        let c = r.call_hook(s["pd_wblk_l"], block, 400_000_000, s["sc_enter"] & 0xFFFF, |_| calls += 1).unwrap();
        r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
        ((c.a, c.p & 1 != 0), calls)
    };
    for b in [0u16, 1, 6, 7] {
        assert_eq!(fenced(&mut r, b), ((0x5A, true), 0), "block {b}");
    }
    assert!(!r.m.scsi_mut().unwrap().dirty(0), "nothing written");
    assert_eq!(fenced(&mut r, 8).0, (0, false), "a data block");
    assert_eq!(hd_wblk(&mut r, &s, 3, 7, &data(4)).0, (0, false), "outside a writer's session: untouched");
}

/// Reviewer #13 pin (b), the entry road: sub's chain runs on into the
/// second bitmap block (its prev forged), where s0.txt's entry has been
/// moved. 'a' on s0.txt finds it there (the read walk checks prev links
/// only), and the commit's entry write meets pd_wblk's fence: EIO, the
/// bitmap block byte for byte as it was, the other files intact.
#[test]
fn u2b_an_entry_found_in_a_bitmap_block_is_never_written() {
    let sub: Vec<Node> = (0..11).map(|i| file(&format!("s{i}.txt"), "s\n")).collect();
    let mut v = build(&[file("keep.txt", "kept\n"), Node::Dir("sub".into(), sub)], "HD1", 8192).unwrap();
    let map = w16(&v, 2, 4 + 0x23);
    let key = Volume::new(&v).lookup("sub").unwrap().key;
    assert_eq!(w16(&v, key, 2), 0, "sub's key block is full and its only block");
    let e = (1..13).map(|s| key * 512 + 4 + 39 * s).find(|&e| v[e] >> 4 != 0 && &v[e + 1..e + 1 + (v[e] & 15) as usize] == b"S0.TXT").unwrap();
    let ent: Vec<u8> = v[e..e + 39].to_vec();
    v[e] = 0; // (moved: its slot free)
    let bm2 = map + 1;
    v[key * 512 + 2] = bm2 as u8;
    v[key * 512 + 3] = (bm2 >> 8) as u8;
    let b = bm2 * 512;
    v[b] = key as u8; // its prev: forged
    v[b + 1] = (key >> 8) as u8;
    v[b + 2..b + 4].fill(0);
    v[b + 4..b + 43].copy_from_slice(&ent);
    let before = v.clone();
    let Some(mut r) = hd_repl(&v) else { return };
    assert_eq!(say(&mut r, "print(open('/sub/s0.txt').read(), end='')"), "s\n", "found there");
    let out = say(&mut r, "f = open('/sub/s0.txt', 'a'); n = f.write('more'); f.close()");
    assert!(out.starts_with(EIO), "{out}");
    let after = part(&mut r, 0);
    assert!(after[b..b + 512] == before[b..b + 512], "the bitmap block as it was");
    let va = Volume::new(&after);
    assert_eq!(va.read(&va.lookup("keep.txt").unwrap()), b"kept\n");
    assert_eq!(va.read(&va.lookup("sub/s1.txt").unwrap()), b"s\n");
}

/// Reviewer #21: the fence keeps no state that a stop can leave behind.
/// A KILL, Ctrl-C or reset inside the bitmap layer's own write once left
/// its flag (pw_bmw, pw_base + $AC; bank $03 survives a reset) set, the
/// fence open. With that word set, a writer's write to a bitmap block is
/// still $5A, the card not called.
#[test]
fn u2b_the_fence_holds_whatever_a_stop_left_in_the_writers_state() {
    let s = syms();
    let Some(mut r) = repl(vec![(0, honeycrisp::scsi::apm::from_volumes(&[vol(8192)]).unwrap())]) else { return };
    prime(&mut r);
    assert!(!wcall(&mut r, &s, 3, "pw_vol_l", 0).1);
    r.call(s["pd_begin_l"], 0, 20_000_000).unwrap();
    poke16(&mut r, s["pd_wchk"], 1);
    poke16(&mut r, s["pd_unit"], 3);
    poke16(&mut r, s["pw_base"] + 0xAC, 1); // (the old flag's word)
    let mut calls = 0;
    let c = r.call_hook(s["pd_wblk_l"], 7, 400_000_000, s["sc_enter"] & 0xFFFF, |_| calls += 1).unwrap();
    r.call(s["pd_done_l"], 0, 20_000_000).unwrap();
    assert_eq!(((c.a, c.p & 1 != 0), calls), ((0x5A, true), 0));
    assert!(!r.m.scsi_mut().unwrap().dirty(0));
}

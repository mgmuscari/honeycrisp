//! Hard-disk images and the Apple Partition Map.
//!
//! [TR] the *Apple II SCSI Card Technical Reference* (A2G0029), Appendix A
//! (pp. 45-51): the Driver Descriptor Map at block 0 (signature "ER",
//! block size, block count, drivers) and the Device Partition Map from
//! block 1, one Partition Descriptor Map ("PM") a block, the map's own
//! entry included. [ROM] what 341-0437-A reads of it (bank 7 READ_DDM,
//! READ_PDM, FILL_SDAT_TABLE; bank 14 FN_0E): "ER" at block 0 and its
//! block size, "PM" at block 1, the entry count from byte 7, entries 1..N,
//! and a ProDOS partition is one whose type at +$30 starts "Apple_PRO"
//! (case-folded); start (24 bits) and size. Status isn't read.
//!
//! Three kinds of file:
//! - a raw whole-disk image (`.hda`, `.img`): partitioned, or blank (no
//!   map and no ProDOS volume, for Apple's HD SC Partition); used as it
//!   is and saved as the disk's bytes;
//! - a ProDOS volume (`.hdv`, `.po`): wrapped in a synthesised map whose
//!   blocks the guest may not write (mailbox #3), stripped on save;
//! - a `.2mg` holding a ProDOS volume: wrapped the same way; its header
//!   and trailer are kept, its locked flag write-protects (#3).

use super::disk::{Disk, BLOCK};

/// A ProDOS volume's limit: the header's total is 16 bits.
pub const MAX_PRODOS_BLOCKS: usize = 65535;

/// New Blank Hard Disk's sizes: (label, blocks). Apple's own where the
/// research has them (docs/research/harddisk-drive.md: the HD40SC as Apple
/// formatted it, 82,020 blocks; the HD80SC, 163,940); 20 and 160 MB are
/// 2,048 blocks a MB [INF].
pub const PRESETS: [(&str, u32); 4] = [
    ("20 MB", 20 * 2048),
    ("40 MB (Apple Hard Disk 40SC)", 82_020),
    ("80 MB (Apple Hard Disk 80SC)", 163_940),
    ("160 MB", 160 * 2048),
];
/// The 40SC: mailbox #20.
pub const DEFAULT_PRESET: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A partitioned whole-disk image.
    Hda,
    /// A bare ProDOS volume, wrapped.
    Volume,
    /// A .2mg's ProDOS volume, wrapped.
    TwoImg,
}

/// How a disk's bytes go back into the file they came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HdImage {
    pub kind: Kind,
    /// Blocks synthesised in front of the volume (0 for an .hda).
    pub wrap: u32,
    /// A .2mg's header and trailer, around the volume.
    two_img: Option<(Vec<u8>, Vec<u8>)>,
}

/// One entry of a partition map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    pub start: u32,
    pub size: u32,
    pub name: String,
    pub kind: String,
}

fn be32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn cstr(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

/// What a hard-disk file is, in a word the front ends show: "hda" (a
/// partitioned disk), "raw" (no partition map and no ProDOS volume: a
/// blank disk, attached as it is), "hdv" (a ProDOS volume, wrapped) or
/// "2mg". Verifier #26/#41: a raw attach is said, not silent.
pub fn format_of(file: &[u8]) -> Result<&'static str, String> {
    if crate::machine::two_img_data(file)?.is_some() { return Ok("2mg"); }
    if is_partitioned(file) { return Ok("hda"); }
    if is_prodos_volume(file) { return Ok("hdv"); }
    if file.is_empty() || file.len() % BLOCK != 0 {
        return Err(format!("a hard disk image is whole 512-byte blocks, not {} bytes", file.len()));
    }
    Ok("raw")
}

/// The words for a format: "raw disk (no partition map)" and the like.
pub fn format_words(f: &str) -> &'static str {
    match f {
        "hda" => "partitioned disk",
        "raw" => "raw disk (no partition map)",
        "hdv" => "ProDOS volume",
        "2mg" => "2IMG volume",
        _ => "disk",
    }
}

/// Does `img` start with a DDM and a PDM?
pub fn is_partitioned(img: &[u8]) -> bool {
    img.len() >= 2 * BLOCK && &img[0..2] == b"ER" && &img[BLOCK..BLOCK + 2] == b"PM"
}

/// The entries of `img`'s partition map, as the ROM walks it: the count
/// from block 1, entries from block 1 on.
pub fn partitions(img: &[u8]) -> Vec<Partition> {
    if !is_partitioned(img) {
        return Vec::new();
    }
    let n = be32(img, BLOCK + 4) as usize;
    (1..=n)
        .map_while(|k| {
            let e = img.get(k * BLOCK..(k + 1) * BLOCK)?;
            (&e[0..2] == b"PM").then(|| Partition {
                start: be32(e, 8),
                size: be32(e, 12),
                name: cstr(&e[16..48]),
                kind: cstr(&e[48..80]),
            })
        })
        .collect()
}

/// [ROM] FN_0E: each of the first nine type characters is one of "apple
/// PRODO" or "APPLE_prodos" at that place.
pub fn rom_takes_as_prodos(kind: &str) -> bool {
    let (a, b, k) = (b"apple PRODO", b"APPLE_prodos", kind.as_bytes());
    k.len() >= 9 && (0..9).all(|i| k[i] == a[i] || k[i] == b[i])
}

/// Does block 2 hold a ProDOS volume directory header: no previous block,
/// storage type $F with a name, 39-byte entries, 13 to a block?
fn is_prodos_volume(img: &[u8]) -> bool {
    let k = 2 * BLOCK;
    img.len() >= 3 * BLOCK
        && img[k] == 0 && img[k + 1] == 0
        && img[k + 4] >> 4 == 0xF && img[k + 4] & 0x0F != 0
        && img[k + 4 + 0x1F] == 0x27 && img[k + 4 + 0x20] == 0x0D
}

/// The ProDOS volume name in a volume's key block, if it has one.
fn volume_name(vol: &[u8]) -> Option<String> {
    let h = vol.get(2 * BLOCK + 4..2 * BLOCK + 20)?;
    let len = (h[0] & 0x0F) as usize;
    (h[0] >> 4 == 0xF && len > 0).then(|| String::from_utf8_lossy(&h[1..1 + len]).into_owned())
}

/// A DDM for a disk of `blocks` [TR p46]: "ER", block size 512, the
/// block count; type, ID, data start 0; no drivers. [INF] the ROM reads
/// only the signature and the block size.
fn ddm(blocks: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0..2].copy_from_slice(b"ER");
    b[2..4].copy_from_slice(&(BLOCK as u16).to_be_bytes());
    b[4..8].copy_from_slice(&blocks.to_be_bytes());
    b
}

/// One PDM [TR p47-49]. [INF] status $33: valid, allocated, read ok,
/// write ok (the ROM doesn't read it).
fn pdm(map_entries: u32, start: u32, size: u32, name: &str, kind: &str) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0..2].copy_from_slice(b"PM");
    b[4..8].copy_from_slice(&map_entries.to_be_bytes());
    b[8..12].copy_from_slice(&start.to_be_bytes());
    b[12..16].copy_from_slice(&size.to_be_bytes());
    let n = name.len().min(31);
    b[16..16 + n].copy_from_slice(&name.as_bytes()[..n]);
    b[48..48 + kind.len()].copy_from_slice(kind.as_bytes());
    b[84..88].copy_from_slice(&size.to_be_bytes()); // data start 0, data size
    b[88..92].copy_from_slice(&0x33u32.to_be_bytes());
    b
}

/// A map: the DDM, the map's own entry, then `parts` (start, size, name)
/// as Apple_PRODOS.
fn map(total: u32, parts: &[(u32, u32, String)]) -> Vec<u8> {
    let n = parts.len() as u32 + 1;
    let mut v = ddm(total);
    v.extend(pdm(n, 1, n, "Apple", "Apple_partition_map"));
    for (s, z, name) in parts {
        v.extend(pdm(n, *s, *z, name, "Apple_PRODOS"));
    }
    v
}

/// The blocks in front of a wrapped volume: DDM, map entry, volume entry.
const WRAP: u32 = 3;

fn wrap(vol: &[u8]) -> Result<Vec<u8>, String> {
    if vol.is_empty() || vol.len() % BLOCK != 0 {
        return Err(format!("a ProDOS volume is whole 512-byte blocks, not {} bytes", vol.len()));
    }
    let blocks = vol.len() / BLOCK;
    if blocks > MAX_PRODOS_BLOCKS {
        return Err(format!(
            "{blocks} blocks has no partition map, and a ProDOS volume is at most {MAX_PRODOS_BLOCKS}"
        ));
    }
    let name = volume_name(vol).unwrap_or_else(|| "ProDOS".into());
    let mut v = map(WRAP + blocks as u32, &[(WRAP, blocks as u32, name)]);
    v.extend_from_slice(vol);
    Ok(v)
}

/// Open a hard-disk file: the disk the card sees, and how to save it.
pub fn open(file: Vec<u8>) -> Result<(Disk, HdImage), String> {
    if let Some((range, prodos)) = crate::machine::two_img_data(&file)? {
        if !prodos {
            // #3: a DOS-order .2mg isn't reinterpreted.
            return Err("this .2mg is DOS-ordered; a hard disk needs a ProDOS-order image".into());
        }
        // 2IMG flags (offset $10), bit 31: locked.
        let locked = file[0x13] & 0x80 != 0;
        let mut disk = Disk::new(wrap(&file[range.clone()])?)?;
        disk.set_protected(0..WRAP);
        disk.set_write_protect(locked);
        let around = (file[..range.start].to_vec(), file[range.end..].to_vec());
        return Ok((disk, HdImage { kind: Kind::TwoImg, wrap: WRAP, two_img: Some(around) }));
    }
    if is_partitioned(&file) || !is_prodos_volume(&file) {
        // A partitioned disk, or one with neither map nor volume (a blank
        // disk for Apple's HD SC Partition, U5): used as it is.
        return Ok((Disk::new(file)?, HdImage { kind: Kind::Hda, wrap: 0, two_img: None }));
    }
    let mut disk = Disk::new(wrap(&file)?)?;
    disk.set_protected(0..WRAP);
    Ok((disk, HdImage { kind: Kind::Volume, wrap: WRAP, two_img: None }))
}

impl HdImage {
    /// The file to write for `disk`: an .hda's bytes as they stand; a
    /// wrapped volume without its map (in its .2mg, header and trailer
    /// kept).
    pub fn save(&self, disk: &Disk) -> Result<Vec<u8>, String> {
        let img = disk.image();
        let vol = &img[self.wrap as usize * BLOCK..];
        Ok(match &self.two_img {
            Some((head, tail)) => [&head[..], vol, &tail[..]].concat(),
            None => vol.to_vec(),
        })
    }
}

/// A partitioned disk (an .hda) holding `volumes` (ProDOS images) as its
/// Apple_PRODOS partitions, in order, after a map of its own, each named
/// for its volume (tests and tools build disks this way).
pub fn from_volumes(volumes: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let n = volumes.len() as u32;
    let mut at = 1 + (n + 1);
    let mut parts = Vec::new();
    for v in volumes {
        if v.is_empty() || v.len() % BLOCK != 0 || v.len() / BLOCK > MAX_PRODOS_BLOCKS {
            return Err(format!("a partition is 1 to {MAX_PRODOS_BLOCKS} whole blocks, not {} bytes", v.len()));
        }
        let z = (v.len() / BLOCK) as u32;
        parts.push((at, z, volume_name(v).unwrap_or_else(|| "ProDOS".into())));
        at += z;
    }
    let mut img = map(at, &parts);
    for v in volumes { img.extend_from_slice(v); }
    Ok(img)
}

/// The partitions a blank disk of `total` blocks gets: the map takes block
/// 0 (DDM) and one block an entry (its own and one per partition); the
/// rest is split evenly into as few ProDOS partitions as fit 65,535.
pub fn blank_layout(total: u32) -> Vec<(u32, u32)> {
    let mut n = 1u32;
    loop {
        let first = 1 + (n + 1);
        let rest = total.saturating_sub(first);
        if rest.div_ceil(MAX_PRODOS_BLOCKS as u32) <= n {
            let (base, extra) = (rest / n, rest % n);
            let mut at = first;
            return (0..n)
                .map(|i| {
                    let z = base + (i < extra) as u32;
                    let p = (at, z);
                    at += z;
                    p
                })
                .collect();
        }
        n += 1;
    }
}

/// New Blank Hard Disk: a raw APM image of `total` blocks, its ProDOS
/// partitions formatted by the core's formatter and named `names` (one
/// per `blank_layout` entry).
pub fn blank(total: u32, names: &[&str], stamp: [u8; 4]) -> Result<Vec<u8>, String> {
    let layout = blank_layout(total);
    if names.len() != layout.len() {
        return Err(format!("{} blocks makes {} partitions; {} names given", total, layout.len(), names.len()));
    }
    let parts: Vec<(u32, u32, String)> =
        layout.iter().zip(names).map(|(&(s, z), n)| (s, z, n.to_string())).collect();
    let mut img = map(total, &parts);
    for ((_, z), name) in layout.iter().zip(names) {
        img.extend(crate::prodos::build_at(&[], name, *z as usize, stamp)?);
    }
    debug_assert_eq!(img.len(), total as usize * BLOCK);
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scsi::{Device, Reply, CHECK_CONDITION, GOOD};

    fn volume(blocks: usize) -> Vec<u8> {
        let mut v = crate::prodos::build(&[], "WRAPME", blocks).unwrap();
        for (i, b) in v.iter_mut().enumerate().skip(10 * BLOCK) {
            *b = (i % 251) as u8;
        }
        v
    }

    fn write(d: &mut Disk, lba: u32, data: &[u8]) -> u8 {
        let cdb = [0x0A, 0, (lba >> 8) as u8, lba as u8, (data.len() / BLOCK) as u8, 0];
        match d.command(&cdb, 0) {
            Reply::DataOut(_) => d.data_out(&cdb, data, 0),
            Reply::Status(s) => s,
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn apm_wrapping_an_hdv_then_saving_gives_identical_bytes() {
        let vol = volume(1600);
        let (disk, img) = open(vol.clone()).unwrap();
        assert_eq!(img.kind, Kind::Volume);
        assert_eq!(disk.blocks(), 1603);
        let parts = partitions(disk.image());
        assert_eq!(parts.len(), 2, "the map lists itself, then the volume (#9b)");
        assert_eq!(parts[0].kind, "Apple_partition_map");
        assert_eq!((parts[1].start, parts[1].size), (3, 1600));
        assert_eq!(parts[1].name, "WRAPME");
        assert!(rom_takes_as_prodos(&parts[1].kind) && !rom_takes_as_prodos(&parts[0].kind));
        assert_eq!(&disk.image()[3 * BLOCK..], &vol[..]);
        assert_eq!(img.save(&disk).unwrap(), vol);
    }

    #[test]
    fn apm_a_guest_write_lands_in_the_saved_volume_and_nowhere_else() {
        let vol = volume(280);
        let (mut disk, img) = open(vol.clone()).unwrap();
        assert_eq!(write(&mut disk, 3 + 7, &[0xEE; BLOCK]), GOOD);
        let saved = img.save(&disk).unwrap();
        let mut want = vol.clone();
        want[7 * BLOCK..8 * BLOCK].fill(0xEE);
        assert_eq!(saved, want);
    }

    #[test]
    fn apm_a_wrapped_targets_map_refuses_writes_and_format() {
        // Mailbox #3.
        let vol = volume(280);
        let (mut disk, img) = open(vol.clone()).unwrap();
        let before = disk.image().to_vec();
        assert_eq!(write(&mut disk, 0, &[0; BLOCK]), CHECK_CONDITION);
        assert_eq!(write(&mut disk, 1, &[0; BLOCK]), CHECK_CONDITION);
        assert_eq!(write(&mut disk, 2, &[0; 2 * BLOCK]), CHECK_CONDITION, "straddles the volume");
        assert_eq!(disk.command(&[0x04, 0, 0, 0, 0, 0], 0), Reply::Status(CHECK_CONDITION));
        assert_eq!(disk.image(), &before[..]);
        assert_eq!(img.save(&disk).unwrap(), vol);
    }

    fn two_img(vol: &[u8], format: u32, locked: bool) -> Vec<u8> {
        let mut h = vec![0u8; 64];
        h[0..4].copy_from_slice(b"2IMG");
        h[4..8].copy_from_slice(b"HCRS");
        h[8..10].copy_from_slice(&64u16.to_le_bytes());
        h[10..12].copy_from_slice(&1u16.to_le_bytes());
        h[12..16].copy_from_slice(&format.to_le_bytes());
        h[16..20].copy_from_slice(&(if locked { 0x8000_0000u32 } else { 0 }).to_le_bytes());
        h[20..24].copy_from_slice(&((vol.len() / BLOCK) as u32).to_le_bytes());
        h[24..28].copy_from_slice(&64u32.to_le_bytes());
        h[28..32].copy_from_slice(&(vol.len() as u32).to_le_bytes());
        let mut f = h;
        f.extend_from_slice(vol);
        f.extend_from_slice(b"a trailing comment");
        f
    }

    #[test]
    fn apm_a_2mg_keeps_its_header_and_honours_locked() {
        let vol = volume(280);
        let f = two_img(&vol, 1, false);
        let (mut disk, img) = open(f.clone()).unwrap();
        assert_eq!(img.kind, Kind::TwoImg);
        assert_eq!(img.save(&disk).unwrap(), f, ".2mg in, .2mg out");
        assert_eq!(write(&mut disk, 3 + 9, &[0x5A; BLOCK]), GOOD);
        let saved = img.save(&disk).unwrap();
        assert_eq!(&saved[..64], &f[..64]);
        assert!(saved.ends_with(b"a trailing comment"));
        assert_eq!(&saved[64 + 9 * BLOCK..64 + 10 * BLOCK], &[0x5A; BLOCK][..]);

        let (mut disk, _) = open(two_img(&vol, 1, true)).unwrap();
        assert_eq!(write(&mut disk, 3 + 9, &[0x5A; BLOCK]), CHECK_CONDITION, "locked");
    }

    #[test]
    fn apm_a_dos_order_2mg_is_refused() {
        let e = open(two_img(&volume(280), 0, false)).err().unwrap();
        assert!(e.contains("DOS"), "{e}");
    }

    #[test]
    fn apm_a_raw_hda_is_used_as_it_is() {
        let raw = blank(2 * 2048, &["ONE"], [0; 4]).unwrap();
        let (mut disk, img) = open(raw.clone()).unwrap();
        assert_eq!(img.kind, Kind::Hda);
        assert_eq!(disk.image(), &raw[..]);
        assert_eq!(write(&mut disk, 1, &raw[BLOCK..2 * BLOCK]), GOOD, "an .hda's map is the guest's to write");
        assert_eq!(write(&mut disk, 100, &[7; BLOCK]), GOOD);
        let saved = img.save(&disk).unwrap();
        assert_eq!(saved.len(), raw.len());
        assert_eq!(&saved[100 * BLOCK..101 * BLOCK], &[7; BLOCK][..]);
        assert_eq!(&saved[..100 * BLOCK], &raw[..100 * BLOCK], "nothing else rewritten");
    }

    #[test]
    fn apm_a_disk_from_volumes_holds_each_as_a_partition() {
        let (a, b) = (volume(280), crate::prodos::build(&[], "SECOND", 1600).unwrap());
        let img = from_volumes(&[a.clone(), b.clone()]).unwrap();
        let p = partitions(&img);
        assert_eq!(p.len(), 3);
        assert_eq!((p[1].name.as_str(), p[1].start, p[1].size), ("WRAPME", 4, 280));
        assert_eq!((p[2].name.as_str(), p[2].start, p[2].size), ("SECOND", 284, 1600));
        assert_eq!(&img[284 * BLOCK..], &b[..]);
        assert_eq!(format_of(&img).unwrap(), "hda");
    }

    #[test]
    fn apm_a_raw_disk_is_named_as_such() {
        assert_eq!(format_of(&vec![0; 2048 * BLOCK]).unwrap(), "raw");
        assert_eq!(format_words("raw"), "raw disk (no partition map)");
        assert_eq!(format_of(&volume(280)).unwrap(), "hdv");
        assert_eq!(format_of(&blank(4096, &["A"], [0; 4]).unwrap()).unwrap(), "hda");
        assert!(format_of(&[0; 100]).is_err());
    }

    #[test]
    fn apm_refuses_a_partial_block() {
        assert!(open(vec![0; 513]).is_err());
    }

    #[test]
    fn apm_an_unpartitioned_disk_that_isnt_prodos_attaches_raw() {
        // U5: HD SC Partition gets a blank disk, as a real one comes from
        // the factory: no map, no volume. It attaches as it is, the guest
        // may write every block, and it saves byte for byte.
        for blocks in [40 * 2048, 2048] {
            let (mut disk, img) = open(vec![0; blocks * BLOCK]).unwrap();
            assert_eq!((img.kind, img.wrap), (Kind::Hda, 0), "{blocks}");
            assert_eq!(write(&mut disk, 0, &[0x45; BLOCK]), GOOD, "block 0 is the guest's");
            assert_eq!(disk.command(&[0x04, 0, 0, 0, 0, 0], 0), Reply::Status(GOOD), "and FORMAT UNIT");
            assert_eq!(img.save(&disk).unwrap(), vec![0; blocks * BLOCK]);
        }
        // A ProDOS volume is still wrapped.
        assert_eq!(open(volume(280)).unwrap().1.kind, Kind::Volume);
    }

    #[test]
    fn apm_a_blank_80mb_disk_has_a_ddm_four_entries_and_valid_volumes() {
        let total = 80 * 2048;
        let layout = blank_layout(total);
        assert_eq!(layout.len(), 3);
        let img = blank(total, &["HD1", "HD2", "HD3"], [0; 4]).unwrap();
        assert_eq!(img.len(), total as usize * BLOCK);
        // DDM [TR p46].
        assert_eq!(&img[0..2], b"ER");
        assert_eq!(u16::from_be_bytes([img[2], img[3]]), 512);
        assert_eq!(be32(&img, 4), total);
        // [ROM] FILL_SDAT_TABLE: the entry count from byte 7 of block 1.
        assert_eq!(img[BLOCK + 7], 4, "map + 3 ProDOS (#9b)");
        let parts = partitions(&img);
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0].kind, "Apple_partition_map");
        assert_eq!((parts[0].start, parts[0].size), (1, 4));
        let mut next = 5;
        for (p, name) in parts[1..].iter().zip(["HD1", "HD2", "HD3"]) {
            assert!(rom_takes_as_prodos(&p.kind));
            assert_eq!(p.start, next, "contiguous");
            assert!(p.size as usize <= MAX_PRODOS_BLOCKS);
            next += p.size;
            let vol = &img[p.start as usize * BLOCK..(p.start + p.size) as usize * BLOCK];
            let r = crate::prodos::check(vol);
            assert!(r.ok() && r.leaks.is_empty(), "{name}: {:?} {:?}", r.errors, r.leaks);
            assert_eq!(crate::prodos::Volume::new(vol).name(), name);
        }
        assert_eq!(next, total, "every block used");
    }

    #[test]
    fn apm_blank_presets_split_into_at_most_65535_block_partitions() {
        for ((label, blocks), n) in PRESETS.iter().zip([1, 2, 3, 5]) {
            let l = blank_layout(*blocks);
            assert_eq!(l.len(), n, "{label}");
            assert!(l.iter().all(|&(_, z)| z as usize <= MAX_PRODOS_BLOCKS));
        }
        assert_eq!(PRESETS[DEFAULT_PRESET].1, 82_020, "#20: the 40SC as Apple formatted it");
        assert!(blank(20 * 2048, &["A", "B"], [0; 4]).is_err(), "one name per partition");
        assert!(blank(20 * 2048, &["not a name"], [0; 4]).is_err());
    }

    #[test]
    fn apm_the_formatter_refuses_a_volume_over_65535_blocks() {
        // #9: build_at at 65,536 wrote a total of 0.
        assert!(crate::prodos::build_at(&[], "BIG", 65535, [0; 4]).is_ok());
        assert!(crate::prodos::build_at(&[], "BIG", 65536, [0; 4]).is_err());
    }
}

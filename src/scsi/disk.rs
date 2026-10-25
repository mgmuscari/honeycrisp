//! A SCSI-1/CCS direct-access device (a hard disk) over 512-byte blocks.
//!
//! [SCSI] ANSI X3.131-1986 and the Common Command Set: the commands, their
//! CDB fields, the status and the extended sense format. Each command cites
//! its section. The disk is the command layer only; `Target` (mod.rs) is
//! its bus side.

use std::ops::Range;

use super::mech::Mech;
use super::{Device, Reply, CHECK_CONDITION, GOOD};

pub const BLOCK: usize = 512;

/// [SCSI] §7.2.14 sense keys.
pub mod key {
    pub const NO_SENSE: u8 = 0x0;
    pub const NOT_READY: u8 = 0x2;
    pub const ILLEGAL_REQUEST: u8 = 0x5;
    pub const DATA_PROTECT: u8 = 0x7;
    pub const MISCOMPARE: u8 = 0xE;
}

/// CCS additional sense codes.
pub mod asc {
    pub const NOT_READY: u8 = 0x04;
    pub const INVALID_OPCODE: u8 = 0x20;
    pub const LBA_OUT_OF_RANGE: u8 = 0x21;
    pub const INVALID_FIELD: u8 = 0x24;
    pub const LUN_NOT_SUPPORTED: u8 = 0x25;
    pub const WRITE_PROTECTED: u8 = 0x27;
    pub const MISCOMPARE: u8 = 0x1D;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sense {
    key: u8,
    asc: u8,
    ascq: u8,
    /// The information field (an LBA), when valid.
    info: Option<u32>,
}

pub struct Disk {
    data: Vec<u8>,
    sense: Sense,
    dirty: bool,
    /// The whole unit is write-protected (a locked .2mg).
    write_protect: bool,
    /// Blocks the guest may read but never write (a wrapped image's
    /// synthesised map, mailbox #3).
    protect: Range<u32>,
    /// The LUN an IDENTIFY message named, for this command.
    identify_lun: Option<u8>,
    /// The mechanism, when the disk is timed (the card's always are).
    mech: Option<Mech>,
    /// The current command: when each DATA IN block, and the STATUS, may go.
    avail: Vec<u64>,
    status_at: u64,
}

impl Disk {
    /// A disk over `data`: a whole number of 512-byte blocks, at least one.
    pub fn new(data: Vec<u8>) -> Result<Disk, String> {
        if data.is_empty() || data.len() % BLOCK != 0 {
            return Err(format!("a hard disk image is whole 512-byte blocks, not {} bytes", data.len()));
        }
        Ok(Disk { data, sense: Sense::default(), dirty: false, write_protect: false, protect: 0..0, identify_lun: None, mech: None, avail: Vec::new(), status_at: 0 })
    }

    pub fn blocks(&self) -> u32 {
        (self.data.len() / BLOCK) as u32
    }

    /// The image as it stands (for writeback).
    pub fn image(&self) -> &[u8] {
        &self.data
    }

    /// Whether the guest has written since the last `clean`.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn clean(&mut self) {
        self.dirty = false;
    }

    pub fn set_write_protect(&mut self, on: bool) {
        self.write_protect = on;
    }

    pub fn set_protected(&mut self, r: Range<u32>) {
        self.protect = r;
    }

    /// Time this disk by a mechanism (scsi::mech).
    pub fn set_mech(&mut self, m: Mech) {
        self.mech = Some(m);
    }

    pub fn mech_mut(&mut self) -> Option<&mut Mech> {
        self.mech.as_mut()
    }

    fn check(&mut self, key: u8, asc: u8, info: Option<u32>) -> u8 {
        self.sense = Sense { key, asc, ascq: 0, info };
        CHECK_CONDITION
    }

    fn ok(&mut self) -> u8 {
        self.sense = Sense::default();
        GOOD
    }

    fn fail(&mut self, key: u8, asc: u8, info: Option<u32>) -> Reply {
        Reply::Status(self.check(key, asc, info))
    }

    /// The LBA and block count of a READ/WRITE/VERIFY/SEEK CDB.
    fn extent(cdb: &[u8]) -> (u32, u32) {
        if cdb[0] >> 5 == 0 {
            // [SCSI] §8.2.5 READ(6): a 21-bit LBA; a count of 0 means 256.
            let lba = (cdb[1] as u32 & 0x1F) << 16 | (cdb[2] as u32) << 8 | cdb[3] as u32;
            let n = if cdb[4] == 0 { 256 } else { cdb[4] as u32 };
            (lba, n)
        } else {
            // [SCSI] §8.2.6 READ(10): 32-bit LBA, 16-bit count (0: none).
            let lba = u32::from_be_bytes([cdb[2], cdb[3], cdb[4], cdb[5]]);
            (lba, u16::from_be_bytes([cdb[7], cdb[8]]) as u32)
        }
    }

    /// An extent past the end: CHECK CONDITION, ILLEGAL REQUEST, the
    /// first bad LBA in the information field.
    fn in_range(&mut self, lba: u32, n: u32) -> Result<(), Reply> {
        let end = lba as u64 + n as u64;
        if lba >= self.blocks() || end > self.blocks() as u64 {
            let bad = lba.max(self.blocks());
            return Err(self.fail(key::ILLEGAL_REQUEST, asc::LBA_OUT_OF_RANGE, Some(bad)));
        }
        Ok(())
    }

    fn writable(&mut self, lba: u32, n: u32) -> Result<(), Reply> {
        let hits = lba < self.protect.end && lba + n > self.protect.start;
        if self.write_protect || hits {
            return Err(self.fail(key::DATA_PROTECT, asc::WRITE_PROTECTED, None));
        }
        Ok(())
    }

    fn request_sense(&mut self, alloc: u8) -> Vec<u8> {
        let s = self.sense;
        // [SCSI] §8.2.14: an allocation length of 0 asks for the 4-byte
        // non-extended format.
        let v = if alloc == 0 {
            vec![0, 0, 0, 0]
        } else {
            // Extended sense (§7.2.14): $70, key, info, length 10, ASC.
            let mut v = vec![0u8; 18];
            v[0] = 0x70 | if s.info.is_some() { 0x80 } else { 0 };
            v[2] = s.key;
            v[3..7].copy_from_slice(&s.info.unwrap_or(0).to_be_bytes());
            v[7] = 10;
            v[12] = s.asc;
            v[13] = s.ascq;
            v.truncate(alloc as usize);
            v
        };
        self.sense = Sense::default();
        v
    }

    /// [INF] a plausible geometry for the format and rigid-disk pages: 32
    /// sectors a track, 4 heads, as many cylinders as cover the blocks.
    const SECTORS: u32 = 32;
    const HEADS: u32 = 4;

    fn mode_page(&self, page: u8) -> Option<Vec<u8>> {
        let cyl = self.blocks().div_ceil(Self::SECTORS * Self::HEADS);
        match page {
            // [SCSI] CCS error recovery page.
            0x01 => Some(vec![0x01, 6, 0, 8, 0, 0, 0, 0]),
            // CCS format device page: sectors per track, bytes per sector.
            0x03 => {
                let mut v = vec![0u8; 24];
                v[0] = 0x03;
                v[1] = 22;
                v[3] = 1; // tracks per zone
                v[10..12].copy_from_slice(&(Self::SECTORS as u16).to_be_bytes());
                v[12..14].copy_from_slice(&(BLOCK as u16).to_be_bytes());
                v[14..16].copy_from_slice(&1u16.to_be_bytes()); // interleave
                v[20] = 0x40; // HSEC: hard sectored
                Some(v)
            }
            // CCS rigid disk geometry page: cylinders (3 bytes), heads.
            0x04 => {
                let mut v = vec![0u8; 20];
                v[0] = 0x04;
                v[1] = 18;
                v[2..5].copy_from_slice(&cyl.to_be_bytes()[1..]);
                v[5] = Self::HEADS as u8;
                Some(v)
            }
            _ => None,
        }
    }

    fn mode_sense(&mut self, cdb: &[u8]) -> Reply {
        let page = cdb[2] & 0x3F;
        let pages: Vec<u8> = match page {
            0x00 => Vec::new(),
            0x3F => [0x01, 0x03, 0x04].iter().flat_map(|&p| self.mode_page(p).unwrap()).collect(),
            p => match self.mode_page(p) {
                Some(v) => v,
                None => return self.fail(key::ILLEGAL_REQUEST, asc::INVALID_FIELD, None),
            },
        };
        // [SCSI] §8.2.10 MODE SENSE(6): a 4-byte header (length, medium
        // type, device-specific with WP in bit 7, descriptor length), one
        // 8-byte block descriptor (density, blocks, block length), pages.
        let mut v = vec![0, 0, if self.write_protect { 0x80 } else { 0 }, 8];
        v.push(0);
        v.extend_from_slice(&self.blocks().to_be_bytes()[1..]);
        v.push(0);
        v.extend_from_slice(&(BLOCK as u32).to_be_bytes()[1..]);
        v.extend(pages);
        v[0] = (v.len() - 1) as u8;
        v.truncate(cdb[4] as usize);
        let s = self.ok();
        Reply::DataIn(v, s)
    }

    fn inquiry(&mut self, lun: u8, alloc: u8) -> Reply {
        // The ProDrive 40S's own (lead, U5b): [QPM] pp. 5-39, 5-40 (Table
        // 5-22 and "ProDrive drive identification information"). Device type
        // 0 ($7F for a LUN with no device), not removable, ANSI version 1,
        // response format 1 (CCS); vendor "QUANTUM"; product "P40S
        // 940-40-94XX", the manual's own default for bytes 16-31 ("XX" is
        // each drive's, not printed); the serial its default "DRV SER NUM ".
        // [INF] the microcode revision and date (bytes 32-43) aren't
        // printed: spaces. Data runs to byte 119; the additional length is
        // the rest, 115.
        let mut v = vec![0u8; 120];
        v[0] = if lun == 0 { 0x00 } else { 0x7F };
        v[2] = 1;
        v[3] = 1;
        v[4] = 115;
        v[8..16].copy_from_slice(b"QUANTUM ");
        v[16..32].copy_from_slice(b"P40S 940-40-94XX");
        v[32..44].copy_from_slice(b"            ");
        v[44..56].copy_from_slice(b"DRV SER NUM ");
        v.truncate(alloc as usize);
        let s = self.ok();
        Reply::DataIn(v, s)
    }
}

impl Device for Disk {
    fn command(&mut self, cdb: &[u8], now: u64) -> Reply {
        self.avail.clear();
        self.status_at = self.mech.as_ref().map_or(0, |m| m.idle_command(now));
        // [QPM] PDF p.15: not ready until spun up. [SCSI] NOT READY, "logical
        // unit is in process of becoming ready" (ASC 4, ASCQ 1); REQUEST
        // SENSE and INQUIRY still answer.
        if self.mech.as_ref().is_some_and(|m| !m.ready(now)) && cdb[0] != 0x03 && cdb[0] != 0x12 {
            self.sense = Sense { key: key::NOT_READY, asc: asc::NOT_READY, ascq: 1, info: None };
            return Reply::Status(CHECK_CONDITION);
        }
        let lun = self.identify_lun.take().unwrap_or(cdb.get(1).map_or(0, |b| b >> 5));
        let op = cdb[0];
        // [SCSI] §8.2.14 REQUEST SENSE and INQUIRY answer for any LUN;
        // everything else on a LUN with no device is ILLEGAL REQUEST.
        if lun != 0 && op != 0x03 && op != 0x12 {
            return self.fail(key::ILLEGAL_REQUEST, asc::LUN_NOT_SUPPORTED, None);
        }
        match op {
            // TEST UNIT READY (§8.1.13), REZERO UNIT (§8.2.13), START/STOP
            // UNIT (§8.2.17), RESERVE/RELEASE (§8.2.12/§8.2.11), SEND
            // DIAGNOSTIC (§8.1.11): no data, GOOD. [INF] the last four do
            // nothing a block image needs.
            0x00 | 0x01 | 0x1B | 0x16 | 0x17 | 0x1D => Reply::Status(self.ok()),
            0x03 => {
                if lun != 0 {
                    self.sense = Sense { key: key::ILLEGAL_REQUEST, asc: asc::LUN_NOT_SUPPORTED, ascq: 0, info: None };
                }
                Reply::DataIn(self.request_sense(cdb[4]), GOOD)
            }
            0x12 => self.inquiry(lun, cdb[4]),
            // READ CAPACITY (§8.2.7): last LBA, block length.
            0x25 => {
                let mut v = (self.blocks() - 1).to_be_bytes().to_vec();
                v.extend_from_slice(&(BLOCK as u32).to_be_bytes());
                let s = self.ok();
                Reply::DataIn(v, s)
            }
            // READ(6)/READ(10) (§8.2.5/§8.2.6).
            0x08 | 0x28 => {
                let (lba, n) = Self::extent(cdb);
                if let Err(r) = self.in_range(lba, n) { return r; }
                if n == 0 { return Reply::Status(self.ok()); }
                if let Some(m) = &mut self.mech {
                    self.avail = m.read(now, lba, n);
                    self.status_at = *self.avail.last().unwrap();
                }
                let a = lba as usize * BLOCK;
                let v = self.data[a..a + n as usize * BLOCK].to_vec();
                let s = self.ok();
                Reply::DataIn(v, s)
            }
            // WRITE(6)/WRITE(10) (§8.2.20/§8.2.21), VERIFY with BYTCHK
            // (§8.2.19): the data comes in DATA OUT.
            0x0A | 0x2A | 0x2E => {
                let (lba, n) = Self::extent(cdb);
                if let Err(r) = self.in_range(lba, n) { return r; }
                if let Err(r) = self.writable(lba, n) { return r; }
                Reply::DataOut(n as usize * BLOCK)
            }
            0x2F => {
                let (lba, n) = Self::extent(cdb);
                if let Err(r) = self.in_range(lba, n) { return r; }
                if cdb[1] & 0x02 != 0 { Reply::DataOut(n as usize * BLOCK) } else { Reply::Status(self.ok()) }
            }
            // SEEK(6) (§8.2.15): a range check.
            0x0B => {
                let (lba, _) = Self::extent(cdb);
                if let Err(r) = self.in_range(lba, 1) { return r; }
                Reply::Status(self.ok())
            }
            0x1A => self.mode_sense(cdb),
            // MODE SELECT(6) (§8.2.9): the parameter list is taken and
            // ignored. [INF] nothing a page sets changes a block image.
            0x15 => Reply::DataOut(cdb[4] as usize),
            // FORMAT UNIT (§8.2.1): every block zeroed. With FmtData the
            // 4-byte defect list header comes first ([INF] its list is
            // ignored). A wrapped image refuses (mailbox #3).
            0x04 => {
                if self.write_protect || self.protect.start < self.protect.end {
                    return self.fail(key::DATA_PROTECT, asc::WRITE_PROTECTED, None);
                }
                if cdb[1] & 0x10 != 0 { Reply::DataOut(4) } else {
                    self.format();
                    Reply::Status(self.ok())
                }
            }
            _ => self.fail(key::ILLEGAL_REQUEST, asc::INVALID_OPCODE, None),
        }
    }

    fn data_out(&mut self, cdb: &[u8], data: &[u8], now: u64) -> u8 {
        match cdb[0] {
            0x0A | 0x2A | 0x2E => {
                let (lba, n) = Self::extent(cdb);
                if let Some(m) = &mut self.mech {
                    self.status_at = m.write(now, lba, n);
                }
                let a = lba as usize * BLOCK;
                if self.data[a..a + data.len()] != *data {
                    self.data[a..a + data.len()].copy_from_slice(data);
                    self.dirty = true;
                }
                self.ok()
            }
            0x2F => {
                let (lba, _) = Self::extent(cdb);
                let a = lba as usize * BLOCK;
                if self.data[a..a + data.len()] == *data { self.ok() } else {
                    self.check(key::MISCOMPARE, asc::MISCOMPARE, None)
                }
            }
            0x04 => {
                self.format();
                self.ok()
            }
            _ => self.ok(),
        }
    }

    fn data_ready(&self, off: usize) -> u64 {
        self.avail.get(off / BLOCK).copied().unwrap_or(0)
    }

    fn status_ready(&self) -> u64 {
        self.status_at
    }

    fn message(&mut self, m: u8) {
        // [SCSI] §6.6.7 IDENTIFY: bit 7 set, the LUN in bits 2-0.
        if m & 0x80 != 0 {
            self.identify_lun = Some(m & 7);
        }
    }

    fn reset(&mut self) {
        self.sense = Sense::default();
        self.identify_lun = None;
    }
}

impl Disk {
    fn format(&mut self) {
        if self.data.iter().any(|&b| b != 0) {
            self.data.fill(0);
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(blocks: usize) -> Disk {
        let mut d = vec![0u8; blocks * BLOCK];
        for (i, b) in d.iter_mut().enumerate() {
            *b = (i / BLOCK) as u8 ^ (i as u8);
        }
        Disk::new(d).unwrap()
    }

    fn data_in(r: Reply) -> (Vec<u8>, u8) {
        match r {
            Reply::DataIn(v, s) => (v, s),
            o => panic!("expected DATA IN, got {o:?}"),
        }
    }

    fn sense(d: &mut Disk) -> (u8, u8, Vec<u8>) {
        let (v, s) = data_in(d.command(&[0x03, 0, 0, 0, 18, 0], 0));
        assert_eq!(s, GOOD);
        (v[2] & 0x0F, v[12], v)
    }

    #[test]
    fn scsi_disk_refuses_a_partial_block_image() {
        assert!(Disk::new(vec![0; 513]).is_err());
        assert!(Disk::new(vec![]).is_err());
    }

    #[test]
    fn scsi_disk_inquiry_says_direct_access() {
        let mut d = disk(8);
        let (v, s) = data_in(d.command(&[0x12, 0, 0, 0, 36, 0], 0));
        assert_eq!(s, GOOD);
        assert_eq!(v.len(), 36);
        assert_eq!(v[0], 0x00, "peripheral device type 0: direct access");
        assert_eq!(v[1] & 0x80, 0, "not removable");
        assert_eq!(v[4], 115, "additional length: to byte 119");
        assert_eq!(&v[8..16], b"QUANTUM ", "the ProDrive 40S, [QPM] p. 5-40");
        assert_eq!(&v[16..32], b"P40S 940-40-94XX");
        let (all, _) = data_in(d.command(&[0x12, 0, 0, 0, 130, 0], 0));
        assert_eq!(all.len(), 120, "130 asked (the manual's advice), 120 there");
        assert_eq!(&all[44..56], b"DRV SER NUM ");
        let (v, _) = data_in(d.command(&[0x12, 0, 0, 0, 5, 0], 0));
        assert_eq!(v.len(), 5, "allocation length caps it");
        let (v, _) = data_in(d.command(&[0x12, 1 << 5, 0, 0, 36, 0], 0));
        assert_eq!(v[0], 0x7F, "LUN 1: no device");
    }

    #[test]
    fn scsi_disk_read_capacity_is_last_lba_and_512() {
        let mut d = disk(65535);
        let (v, s) = data_in(d.command(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0));
        assert_eq!(s, GOOD);
        assert_eq!(v, [0, 0, 0xFF, 0xFE, 0, 0, 2, 0]);
    }

    fn read10(d: &mut Disk, lba: u32, n: u16) -> Reply {
        let l = lba.to_be_bytes();
        let c = n.to_be_bytes();
        d.command(&[0x28, 0, l[0], l[1], l[2], l[3], 0, c[0], c[1], 0], 0)
    }

    fn write6(d: &mut Disk, lba: u32, data: &[u8]) -> u8 {
        let cdb = [0x0A, (lba >> 16) as u8 & 0x1F, (lba >> 8) as u8, lba as u8, (data.len() / BLOCK) as u8, 0];
        match d.command(&cdb, 0) {
            Reply::DataOut(n) => {
                assert_eq!(n, data.len());
                d.data_out(&cdb, data, 0)
            }
            Reply::Status(s) => s,
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn scsi_disk_read_write_round_trip_at_start_middle_and_end() {
        let n = 1000;
        let mut d = disk(n);
        for lba in [0, n as u32 / 2, n as u32 - 2] {
            let pat: Vec<u8> = (0..2 * BLOCK).map(|i| (i * 7 + lba as usize) as u8).collect();
            assert!(!d.dirty() || lba != 0);
            assert_eq!(write6(&mut d, lba, &pat), GOOD);
            assert!(d.dirty());
            let (v, s) = data_in(read10(&mut d, lba, 2));
            assert_eq!(s, GOOD);
            assert_eq!(v, pat, "lba {lba}");
            // READ(6) sees it too.
            let (v6, _) = data_in(d.command(&[0x08, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 2, 0], 0));
            assert_eq!(v6, pat);
        }
        assert_eq!(&d.image()[0..2 * BLOCK], &(0..2 * BLOCK).map(|i| (i * 7) as u8).collect::<Vec<_>>()[..]);
        d.clean();
        assert!(!d.dirty());
    }

    #[test]
    fn scsi_disk_read6_count_zero_is_256_blocks() {
        let mut d = disk(300);
        let (v, _) = data_in(d.command(&[0x08, 0, 0, 0, 0, 0], 0));
        assert_eq!(v.len(), 256 * BLOCK);
        assert!(matches!(read10(&mut d, 0, 0), Reply::Status(GOOD)), "READ(10) count 0: no transfer");
    }

    #[test]
    fn scsi_disk_bad_lba_is_check_condition_illegal_request() {
        let mut d = disk(100);
        assert_eq!(read10(&mut d, 100, 1), Reply::Status(CHECK_CONDITION));
        let (k, a, v) = sense(&mut d);
        assert_eq!((k, a), (key::ILLEGAL_REQUEST, asc::LBA_OUT_OF_RANGE));
        assert_eq!(v[0], 0xF0, "extended sense, information valid");
        assert_eq!(&v[3..7], &100u32.to_be_bytes());
        assert_eq!(read10(&mut d, 99, 2), Reply::Status(CHECK_CONDITION), "runs past the end");
        assert_eq!(write6(&mut d, 100, &[0; BLOCK]), CHECK_CONDITION);
        let (k, _, _) = sense(&mut d);
        assert_eq!(k, key::ILLEGAL_REQUEST);
        let (k, _, _) = sense(&mut d);
        assert_eq!(k, key::NO_SENSE, "REQUEST SENSE clears it");
        assert!(!d.dirty());
    }

    #[test]
    fn scsi_disk_unknown_opcode_is_illegal_request() {
        let mut d = disk(8);
        assert_eq!(d.command(&[0xC7, 0, 0, 0, 0, 0], 0), Reply::Status(CHECK_CONDITION));
        assert_eq!(sense(&mut d).0, key::ILLEGAL_REQUEST, "a vendor-group opcode");
        assert_eq!(d.command(&[0x3B, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0), Reply::Status(CHECK_CONDITION));
        let (k, a, _) = sense(&mut d);
        assert_eq!((k, a), (key::ILLEGAL_REQUEST, asc::INVALID_OPCODE));
    }

    #[test]
    fn scsi_disk_request_sense_with_zero_length_is_four_bytes() {
        let mut d = disk(8);
        let (v, _) = data_in(d.command(&[0x03, 0, 0, 0, 0, 0], 0));
        assert_eq!(v.len(), 4);
    }

    #[test]
    fn scsi_disk_no_data_commands_are_good() {
        let mut d = disk(8);
        for op in [0x00u8, 0x01, 0x1B, 0x16, 0x17, 0x1D] {
            assert_eq!(d.command(&[op, 0, 0, 0, 0, 0], 0), Reply::Status(GOOD), "op {op:02X}");
        }
        assert_eq!(d.command(&[0x0B, 0, 0, 7, 0, 0], 0), Reply::Status(GOOD), "SEEK in range");
        assert_eq!(d.command(&[0x0B, 0, 0, 8, 0, 0], 0), Reply::Status(CHECK_CONDITION));
    }

    #[test]
    fn scsi_disk_mode_sense_has_the_block_descriptor_and_pages() {
        let mut d = disk(2048);
        let (v, s) = data_in(d.command(&[0x1A, 0, 0x00, 0, 255, 0], 0));
        assert_eq!(s, GOOD);
        assert_eq!(v.len(), 12);
        assert_eq!(v[0], 11, "mode data length excludes itself");
        assert_eq!(v[3], 8, "one block descriptor");
        assert_eq!(&v[5..8], &[0, 0x08, 0x00], "2048 blocks");
        assert_eq!(&v[9..12], &[0, 2, 0], "512-byte blocks");
        let (v, _) = data_in(d.command(&[0x1A, 0, 0x04, 0, 255, 0], 0));
        assert_eq!(v[12], 0x04);
        assert_eq!(&v[14..17], &[0, 0, 16], "2048 / (4 heads x 32 sectors) cylinders");
        let (v, _) = data_in(d.command(&[0x1A, 0, 0x3F, 0, 255, 0], 0));
        assert_eq!(v.len(), 12 + 8 + 24 + 20);
        assert_eq!(d.command(&[0x1A, 0, 0x2A, 0, 255, 0], 0), Reply::Status(CHECK_CONDITION));
        let (v, _) = data_in(d.command(&[0x1A, 0, 0x3F, 0, 4, 0], 0));
        assert_eq!(v.len(), 4, "allocation length caps it");
    }

    #[test]
    fn scsi_disk_mode_select_takes_its_list() {
        let mut d = disk(8);
        let cdb = [0x15, 0, 0, 0, 12, 0];
        assert_eq!(d.command(&cdb, 0), Reply::DataOut(12));
        assert_eq!(d.data_out(&cdb, &[0; 12], 0), GOOD);
    }

    #[test]
    fn scsi_disk_format_unit_zeroes_every_block() {
        let mut d = disk(16);
        assert_eq!(d.command(&[0x04, 0, 0, 0, 0, 0], 0), Reply::Status(GOOD));
        assert!(d.image().iter().all(|&b| b == 0));
        assert!(d.dirty());
    }

    #[test]
    fn scsi_disk_verify_compares_with_bytchk() {
        let mut d = disk(4);
        let blk = d.image()[BLOCK..2 * BLOCK].to_vec();
        let cdb = [0x2F, 0x02, 0, 0, 0, 1, 0, 0, 1, 0];
        assert_eq!(d.command(&cdb, 0), Reply::DataOut(BLOCK));
        assert_eq!(d.data_out(&cdb, &blk, 0), GOOD);
        assert_eq!(d.data_out(&cdb, &[0xAA; BLOCK], 0), CHECK_CONDITION);
        assert_eq!(sense(&mut d).0, key::MISCOMPARE);
        assert_eq!(d.command(&[0x2F, 0, 0, 0, 0, 3, 0, 0, 1, 0], 0), Reply::Status(GOOD), "no BYTCHK: GOOD");
    }

    #[test]
    fn scsi_disk_protected_blocks_and_write_protect_refuse_writes() {
        // Mailbox #3: a wrapped image's synthesised map is read-only, and
        // so is FORMAT UNIT on it.
        let mut d = disk(64);
        let before = d.image().to_vec();
        d.set_protected(0..2);
        assert_eq!(write6(&mut d, 1, &[0; BLOCK]), CHECK_CONDITION);
        assert_eq!(sense(&mut d).0, key::DATA_PROTECT);
        assert_eq!(write6(&mut d, 0, &[0; 3 * BLOCK]), CHECK_CONDITION, "overlapping");
        assert_eq!(d.command(&[0x04, 0, 0, 0, 0, 0], 0), Reply::Status(CHECK_CONDITION));
        assert_eq!(d.image(), &before[..]);
        assert_eq!(write6(&mut d, 2, &[0; BLOCK]), GOOD, "the volume's own blocks");
        d.set_protected(0..0);
        d.set_write_protect(true);
        assert_eq!(write6(&mut d, 5, &[1; BLOCK]), CHECK_CONDITION);
        let (v, _) = data_in(d.command(&[0x1A, 0, 0, 0, 12, 0], 0));
        assert_eq!(v[2] & 0x80, 0x80, "MODE SENSE shows WP");
    }

    #[test]
    fn scsi_disk_through_the_5380_reads_and_writes_a_block() {
        use crate::scsi::ncr5380::{cbs, icr, Ncr5380};
        use crate::scsi::{Phase, Target};
        let mut c = Ncr5380::new();
        c.attach(Box::new(Target::new(2, disk(16)))).unwrap();
        let xfer = |c: &mut Ncr5380, cdb: &[u8], out: &[u8]| -> (Vec<u8>, u8) {
            c.write(3, 0); // [DS p12] the data bus drives only in a matching phase
            c.write(0, 0x84);
            c.write(1, icr::DBUS | icr::SEL);
            assert!(c.read(4) & cbs::BSY != 0);
            c.write(1, 0);
            let (mut got, mut status, mut sent) = (Vec::new(), 0xFF, 0);
            let mut cmd = cdb.iter();
            loop {
                let b = c.read(4);
                if b & cbs::BSY == 0 { break; }
                if b & cbs::REQ == 0 { continue; }
                let ph = Phase::from_bits(b >> 2);
                c.write(3, ph as u8);
                let v = match ph {
                    Phase::Command => *cmd.next().unwrap(),
                    Phase::DataOut => { sent += 1; out[sent - 1] }
                    _ => 0,
                };
                c.write(0, v);
                c.write(1, if b & cbs::IO == 0 { icr::DBUS } else { 0 });
                let r = c.read(0);
                c.write(1, icr::ACK | if b & cbs::IO == 0 { icr::DBUS } else { 0 });
                c.write(1, 0);
                match ph { Phase::DataIn => got.push(r), Phase::Status => status = r, _ => {} }
            }
            (got, status)
        };
        let pat: Vec<u8> = (0..BLOCK).map(|i| (i * 3) as u8).collect();
        assert_eq!(xfer(&mut c, &[0x0A, 0, 0, 9, 1, 0], &pat).1, GOOD);
        let (got, s) = xfer(&mut c, &[0x08, 0, 0, 9, 1, 0], &[]);
        assert_eq!(s, GOOD);
        assert_eq!(got, pat);
    }

    #[test]
    fn scsi_disk_with_mechanics_holds_req_until_the_media_has_the_block() {
        use crate::scsi::mech::{Geometry, Mech};
        use crate::scsi::ncr5380::{cbs, icr, Ncr5380};
        use crate::scsi::{Phase, Target};
        let blocks = Geometry::PRODRIVE_40S_BLOCKS as usize;
        let mut d = Disk::new(vec![0; blocks * BLOCK]).unwrap();
        d.set_mech(Mech::new(blocks as u32));
        let mut c = Ncr5380::new();
        c.attach(Box::new(Target::new(0, d))).unwrap();
        c.set_time(1000);
        c.write(0, 0x81);
        c.write(1, icr::DBUS | icr::SEL);
        c.write(1, 0);
        // READ(10) of one block 400 cylinders in.
        let lba = 400u32 * 105;
        let l = lba.to_be_bytes();
        for b in [0x28, 0, l[0], l[1], l[2], l[3], 0, 0, 1, 0] {
            c.write(3, Phase::Command as u8);
            c.write(0, b);
            c.write(1, icr::DBUS);
            c.write(1, icr::DBUS | icr::ACK);
            c.write(1, 0);
        }
        assert_eq!(Phase::from_bits(c.read(4) >> 2), Phase::DataIn);
        assert_eq!(c.read(4) & cbs::REQ, 0, "the heads are still seeking");
        let seek = (crate::scsi::mech::seek_ms(400) * crate::timing::TICKS_PER_SECOND as f64 / 1000.0) as u64;
        c.set_time(1000 + seek);
        assert_eq!(c.read(4) & cbs::REQ, 0, "seeked, but the sector hasn't come round");
        c.set_time(1000 + seek + 2 * crate::scsi::mech::REV_TICKS);
        assert_eq!(c.read(4) & cbs::REQ, cbs::REQ, "the block is in the buffer");
    }

    #[test]
    fn scsi_disk_with_mechanics_is_not_ready_while_spinning_up() {
        use crate::scsi::mech::Mech;
        let mut d = disk(64);
        let mut m = Mech::new(64);
        m.power_on(0);
        d.set_mech(m);
        assert_eq!(d.command(&[0, 0, 0, 0, 0, 0], 10), Reply::Status(CHECK_CONDITION));
        let (v, _) = data_in(d.command(&[0x03, 0, 0, 0, 18, 0], 10));
        assert_eq!((v[2], v[12], v[13]), (key::NOT_READY, asc::NOT_READY, 0x01), "becoming ready");
        let t = crate::scsi::mech::spin_up();
        assert_eq!(d.command(&[0, 0, 0, 0, 0, 0], t), Reply::Status(GOOD));
    }
}


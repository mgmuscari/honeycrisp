//! Apple 3.5" (Sony) drive on the J8 disk port, reached through the IWM when
//! $C031 bit 6 is set.
//!
//! The schematic gives the wiring only: PH0-PH2 (CA0-CA2), PH3 (LSTRB), the
//! $C031 head-select line (SEL) and SENSE. NOT-FROM-SCHEMATIC: the drive's
//! register map, the command set, the five speed zones and the GCR sector
//! format (12-byte tag + 512 data bytes, three-checksum encoding).

use crate::iwm::GCR62;

pub const TRACKS: usize = 80;
pub const BLOCKS_800K: usize = 1600;

pub fn sectors_on(track: usize) -> usize {
    12 - track / 16
}

/// First block of `track` (both sides) in a ProDOS-order 800K image.
pub fn first_block(track: usize) -> usize {
    (0..track).map(|t| 2 * sectors_on(t)).sum()
}

fn gcr(v: u8) -> u8 {
    GCR62[(v & 0x3F) as usize]
}

/// Encode 524 bytes (tag + data) into 699 data nibbles + 4 checksum nibbles.
pub fn encode_sector(buf: &[u8; 524]) -> Vec<u8> {
    let (mut c1, mut c2, mut c3) = (0u32, 0u32, 0u32);
    let mut out = Vec::with_capacity(703);
    let mut i = 0;
    while i < 524 {
        c1 = (c1 & 0xFF) << 1;
        if c1 & 0x100 != 0 { c1 += 1; }
        let a = buf[i] as u32;
        c3 += a;
        if c1 & 0x100 != 0 { c3 += 1; c1 &= 0xFF; }
        let w1 = (a ^ c1) as u8;
        let b = buf[i + 1] as u32;
        c2 += b;
        if c3 > 0xFF { c2 += 1; c3 &= 0xFF; }
        let w2 = (b ^ c3) as u8;
        let last = i + 2 >= 524;
        let w3 = if last {
            0
        } else {
            let c = buf[i + 2] as u32;
            c1 += c;
            if c2 > 0xFF { c1 += 1; c2 &= 0xFF; }
            (c ^ c2) as u8
        };
        let hi = ((w1 & 0xC0) >> 2) | ((w2 & 0xC0) >> 4) | ((w3 & 0xC0) >> 6);
        out.extend([gcr(hi), gcr(w1), gcr(w2)]);
        if !last { out.push(gcr(w3)); }
        i += 3;
    }
    let (c1, c2, c3) = (c1 as u8, c2 as u8, c3 as u8);
    let hi = ((c1 & 0xC0) >> 6) | ((c2 & 0xC0) >> 4) | ((c3 & 0xC0) >> 2);
    out.extend([gcr(hi), gcr(c3), gcr(c2), gcr(c1)]);
    out
}

/// Inverse of `encode_sector`; None on a bad nibble or checksum.
pub fn decode_sector(nib: &[u8]) -> Option<[u8; 524]> {
    let inv = |n: u8| GCR62.iter().position(|&g| g == n).map(|p| p as u8);
    let mut out = [0u8; 524];
    let (mut c1, mut c2, mut c3) = (0u32, 0u32, 0u32);
    let mut p = 0;
    let mut i = 0;
    while i < 524 {
        let last = i + 2 >= 524;
        let hi = inv(nib[p])?;
        let w1 = inv(nib[p + 1])? | (hi << 2) & 0xC0;
        let w2 = inv(nib[p + 2])? | (hi << 4) & 0xC0;
        let w3 = if last { 0 } else { inv(nib[p + 3])? | (hi << 6) & 0xC0 };
        p += if last { 3 } else { 4 };
        c1 = (c1 & 0xFF) << 1;
        if c1 & 0x100 != 0 { c1 += 1; }
        let a = (w1 as u32 ^ c1) & 0xFF;
        c3 += a;
        if c1 & 0x100 != 0 { c3 += 1; c1 &= 0xFF; }
        out[i] = a as u8;
        let carry = (c3 > 0xFF) as u32;
        c3 &= 0xFF;
        let b = w2 as u32 ^ c3;
        c2 += b + carry;
        out[i + 1] = b as u8;
        if !last {
            let carry = (c2 > 0xFF) as u32;
            c2 &= 0xFF;
            let c = w3 as u32 ^ c2;
            c1 += c + carry;
            out[i + 2] = c as u8;
        }
        i += 3;
    }
    let hi = inv(nib[p])?;
    let k3 = inv(nib[p + 1])? | (hi << 2) & 0xC0;
    let k2 = inv(nib[p + 2])? | (hi << 4) & 0xC0;
    let k1 = inv(nib[p + 3])? | (hi << 6) & 0xC0;
    (k1 == c1 as u8 && k2 == c2 as u8 && k3 == c3 as u8).then_some(out)
}

/// Physical sector order around a track: 2:1 interleave.
fn interleave(n: usize) -> Vec<usize> {
    let mut order = vec![usize::MAX; n];
    let mut pos = 0;
    for s in 0..n {
        while order[pos] != usize::MAX { pos = (pos + 1) % n; }
        order[pos] = s;
        pos = (pos + 2) % n;
    }
    order
}

pub struct Disk35 {
    /// Nibble tracks, index = track * 2 + side.
    pub tracks: Vec<Vec<u8>>,
    pub write_protect: bool,
    /// Set when a track is written, cleared when flushed to `image`.
    dirty: Vec<bool>,
    pub image: Vec<u8>,
}

impl Disk35 {
    pub fn from_image(img: &[u8]) -> Result<Self, String> {
        if img.len() != BLOCKS_800K * 512 {
            return Err(format!("3.5\" image must be 819200 bytes, got {}", img.len()));
        }
        let mut tracks = Vec::with_capacity(TRACKS * 2);
        for t in 0..TRACKS {
            for side in 0..2 {
                tracks.push(Self::build_track(img, t, side));
            }
        }
        Ok(Disk35 { tracks, write_protect: false, dirty: vec![false; TRACKS * 2], image: img.to_vec() })
    }

    fn build_track(img: &[u8], t: usize, side: usize) -> Vec<u8> {
        let n = sectors_on(t);
        let mut tr = vec![0xFF; 64];
        for s in interleave(n) {
            let block = first_block(t) + side * n + s;
            let side_byte = (side as u8) << 5 | (t >> 6) as u8;
            let fmt = 0x22u8;
            tr.extend([0xD5, 0xAA, 0x96]);
            for b in [t as u8 & 0x3F, s as u8, side_byte, fmt, (t as u8 & 0x3F) ^ s as u8 ^ side_byte ^ fmt] {
                tr.push(gcr(b));
            }
            tr.extend([0xDE, 0xAA, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
            tr.extend([0xD5, 0xAA, 0xAD, gcr(s as u8)]);
            let mut buf = [0u8; 524];
            buf[12..].copy_from_slice(&img[block * 512..block * 512 + 512]);
            tr.extend(encode_sector(&buf));
            tr.extend([0xDE, 0xAA, 0xFF]);
            tr.extend([0xFF; 16]);
        }
        tr
    }

    pub fn mark_dirty(&mut self, idx: usize) {
        self.dirty[idx] = true;
    }

    /// The block image with every written track decoded back into it.
    pub fn to_image(&mut self) -> Vec<u8> {
        self.flush();
        self.image.clone()
    }

    /// Decode written tracks back into the block image.
    pub fn flush(&mut self) {
        for idx in 0..self.tracks.len() {
            if !std::mem::take(&mut self.dirty[idx]) { continue; }
            let (t, side) = (idx / 2, idx % 2);
            let tr = &self.tracks[idx];
            let len = tr.len();
            let at = |i: usize| tr[i % len];
            for i in 0..len {
                if at(i) != 0xD5 || at(i + 1) != 0xAA || at(i + 2) != 0xAD { continue; }
                let Some(s) = GCR62.iter().position(|&g| g == at(i + 3)) else { continue };
                let nib: Vec<u8> = (0..703).map(|k| at(i + 4 + k)).collect();
                if let (Some(buf), true) = (decode_sector(&nib), s < sectors_on(t)) {
                    let block = first_block(t) + side * sectors_on(t) + s;
                    self.image[block * 512..block * 512 + 512].copy_from_slice(&buf[12..]);
                }
            }
        }
    }
}

/// One 3.5" drive mechanism.
#[derive(Default)]
pub struct Drive35 {
    pub disk: Option<Disk35>,
    pub track: usize,
    step_out: bool,
    motor: bool,
    /// Disk-switched latch, set on insert.
    switched: bool,
    /// For tests only (off by default): TK0 never reads low, as with a
    /// broken track-0 sensor, so a recal that trusts it would step
    /// forever (Threadsnake T7a U2: the ROM's recal is bounded).
    pub stuck_off_track0: bool,
}

impl Drive35 {
    pub fn insert(&mut self, d: Disk35) {
        self.disk = Some(d);
        self.switched = true;
    }

    pub fn motor_on(&self) -> bool {
        self.motor && self.disk.is_some()
    }

    /// SENSE for status register `reg` = CA2 CA1 CA0 SEL.
    pub fn sense(&self, reg: u8) -> bool {
        let disk = self.disk.is_some();
        match reg & 0xF {
            0x0 => self.step_out,                 // DIRTN
            0x1 => !disk,                         // CSTIN: low = disk in place
            0x2 => true,                          // STEP: high = step complete
            0x3 => !self.disk.as_ref().is_some_and(|d| d.write_protect), // WRTPRT: low = protected
            0x4 => !self.motor_on(),              // MOTORON: low = running
            0x5 => self.track != 0 || self.stuck_off_track0, // TK0: low = at track 0
            0x6 => self.switched,                 // SWITCHED: high = disk was switched
            0x7 => true,                          // TACH
            0xA => true,                          // SUPERDR: not a FDHD drive
            0xC => true,                          // SIDES: double sided
            0xD => false,                         // READY
            0xE => false,                         // DRVIN: low = drive installed
            0xF => true,                          // 800K drive
            _ => true,
        }
    }

    /// LSTRB: commit command `cmd` = CA1 CA0 SEL with data CA2.
    pub fn command(&mut self, cmd: u8, ca2: bool) {
        match cmd & 7 {
            0b000 => self.step_out = ca2,
            0b001 => if ca2 { self.switched = false },
            0b010 => {
                if !ca2 {
                    self.track = if self.step_out { self.track.saturating_sub(1) } else { (self.track + 1).min(TRACKS - 1) };
                }
            }
            0b100 => self.motor = !ca2,
            0b110 => if ca2 {
                if let Some(d) = &mut self.disk { d.flush(); }
                self.disk = None;
                self.motor = false;
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_add_up_to_800k() {
        assert_eq!(first_block(TRACKS), BLOCKS_800K);
        assert_eq!(sectors_on(0), 12);
        assert_eq!(sectors_on(79), 8);
        assert_eq!(first_block(16), 16 * 24);
    }

    #[test]
    fn sector_encoding_roundtrips_and_checksums() {
        let mut buf = [0u8; 524];
        for (i, b) in buf.iter_mut().enumerate() { *b = (i * 131 + 7) as u8; }
        let nib = encode_sector(&buf);
        assert_eq!(nib.len(), 703);
        assert!(nib.iter().all(|n| GCR62.contains(n)));
        assert_eq!(decode_sector(&nib).unwrap(), buf);
        let mut bad = nib.clone();
        bad[100] = GCR62[(GCR62.iter().position(|&g| g == bad[100]).unwrap() + 1) % 64];
        assert!(decode_sector(&bad).is_none());
    }

    #[test]
    fn interleave_is_a_permutation() {
        for n in 8..=12 {
            let mut o = interleave(n);
            o.sort();
            assert_eq!(o, (0..n).collect::<Vec<_>>());
        }
        assert_eq!(&interleave(12)[..4], &[0, 6, 1, 7]);
    }

    #[test]
    fn written_track_flushes_back_to_image() {
        let img = vec![0u8; BLOCKS_800K * 512];
        let mut d = Disk35::from_image(&img).unwrap();
        let mut buf = [0u8; 524];
        buf[12] = 0xAB;
        // Overwrite the data field of track 3 side 1 sector 2 in place.
        let tr = &mut d.tracks[3 * 2 + 1];
        let target = gcr(2);
        let at = (0..tr.len() - 4).find(|&i| tr[i..i + 4] == [0xD5, 0xAA, 0xAD, target]).unwrap();
        let enc = encode_sector(&buf);
        tr[at + 4..at + 4 + 703].copy_from_slice(&enc);
        d.mark_dirty(3 * 2 + 1);
        d.flush();
        let block = first_block(3) + sectors_on(3) + 2;
        assert_eq!(d.image[block * 512], 0xAB);
    }

    #[test]
    fn registers_and_commands() {
        let mut dr = Drive35::default();
        assert!(!dr.sense(0xE), "drive installed");
        assert!(dr.sense(0x1), "no disk");
        dr.insert(Disk35::from_image(&vec![0; BLOCKS_800K * 512]).unwrap());
        assert!(!dr.sense(0x1));
        // Polarity settled by the ROM: reading low here made GS/OS's loader
        // report error $2E (disk switched) on a fresh boot.
        assert!(dr.sense(0x6), "switched after insert");
        dr.command(0b001, true);
        assert!(!dr.sense(0x6));
        dr.command(0b100, false);
        assert!(!dr.sense(0x4), "motor on");
        assert!(!dr.sense(0x5), "track 0");
        dr.command(0b000, false);
        dr.command(0b010, false);
        dr.command(0b010, false);
        assert_eq!(dr.track, 2);
        dr.command(0b000, true);
        dr.command(0b010, false);
        assert_eq!(dr.track, 1);
        dr.command(0b110, true);
        assert!(dr.disk.is_none());
        dr.track = 0;
        dr.stuck_off_track0 = true;
        assert!(dr.sense(0x5), "a stuck sensor: TK0 high at track 0");
    }
}

/// T7a-0: the protocol as the ROM will drive it, through the IWM's soft
/// switches ($C0E0-$C0EF) with $C031's bits (sel35, head) set directly,
/// pinned against this model. A change to the model that would break
/// the ROM's 3.5" reader breaks one of these first.
#[cfg(test)]
mod rom_protocol {
    use super::*;
    use crate::iwm::{DiskEvent, Iwm};

    /// A drive-1 3.5" disk whose every block starts with its number.
    fn iwm_with_disk() -> (Iwm, Vec<u8>) {
        let mut img = vec![0u8; BLOCKS_800K * 512];
        for b in 0..BLOCKS_800K {
            img[b * 512] = b as u8;
            img[b * 512 + 1] = (b >> 8) as u8;
            img[b * 512 + 511] = 0xA5 ^ b as u8;
        }
        let mut w = Iwm::default();
        w.drives35[0].insert(Disk35::from_image(&img).unwrap());
        w.sel35 = true; // $C031 bit 6
        w.disk_log = Some(Vec::new());
        (w, img)
    }

    /// Nothing written, by the shared three-part check (`Iwm::unchanged`).
    fn untouched(w: &mut Iwm, img: &[u8]) {
        assert_eq!(w.unchanged(&[(0, img)]), Ok(()));
    }

    /// The commands drive `drive` was sent, from the disk log, counted
    /// under CA2 << 3 | CA1 CA0 SEL.
    fn strobes(w: &Iwm, drive: u8) -> [u32; 16] {
        let mut n = [0u32; 16];
        for e in w.disk_log.as_deref().unwrap() {
            if let DiskEvent::Strobe { drive: d, ca, sel, .. } = *e {
                if d == drive {
                    n[((ca & 4) << 1 | (ca & 3) << 1 | sel as u8) as usize] += 1;
                }
            }
        }
        n
    }

    /// The four phase lines as CA0 CA1 CA2 LSTRB: line n on or off.
    fn line(w: &mut Iwm, n: u16, on: bool) {
        w.access(0xC0E0 + n * 2 + on as u16, None, 0);
    }

    /// Select register `reg` = CA2 CA1 CA0 SEL, LSTRB held low.
    fn select(w: &mut Iwm, reg: u8) {
        line(w, 3, false);
        w.head = reg & 1 != 0; // $C031 bit 7
        for n in 0..3 {
            line(w, n, reg >> (n + 1) & 1 != 0);
        }
    }

    /// SENSE through the status register (Q6H, Q7L): bit 7.
    fn sense(w: &mut Iwm, reg: u8) -> bool {
        select(w, reg);
        w.access(0xC0ED, None, 0);
        let s = w.access(0xC0EE, None, 0);
        w.access(0xC0EC, None, 0);
        s & 0x80 != 0
    }

    /// Command `cmd` = CA1 CA0 SEL with data CA2: the lines set with
    /// LSTRB low, then LSTRB up and down.
    fn strobe(w: &mut Iwm, cmd: u8, ca2: bool) {
        select(w, (ca2 as u8) << 3 | (cmd >> 1 & 3) << 1 | cmd & 1);
        line(w, 3, true);
        line(w, 3, false);
    }

    const DIRTN: u8 = 0b000;
    const SWITCHED: u8 = 0b001;
    const STEP: u8 = 0b010;
    const MOTOR: u8 = 0b100;
    const EJECT: u8 = 0b110;

    #[test]
    fn status_reads_strobe_nothing() {
        let (mut w, _) = iwm_with_disk();
        assert!(!sense(&mut w, 0xE), "DRVIN low: a drive is there");
        assert!(sense(&mut w, 0xF), "an 800K drive");
        assert!(!sense(&mut w, 0x1), "CSTIN low: a disk in place");
        assert!(sense(&mut w, 0x3), "WRTPRT high: not protected");
        assert!(sense(&mut w, 0x4), "MOTORON high: stopped");
        assert!(!sense(&mut w, 0x5), "TK0 low: at track 0");
        assert!(sense(&mut w, 0x2), "STEP high: no step under way");
        assert!(sense(&mut w, 0x6), "SWITCHED high after an insert");
        w.drives35[0].disk.as_mut().unwrap().write_protect = true;
        assert!(!sense(&mut w, 0x3), "WRTPRT low: protected");
        w.drives35[1] = Drive35::default();
        w.access(0xC0EB, None, 0); // drive 2: empty
        assert!(sense(&mut w, 0x1), "CSTIN high: no disk");
        w.access(0xC0EA, None, 0);
        assert_eq!(strobes(&w, 0), [0; 16], "a status read is never a command");
        assert_eq!(strobes(&w, 1), [0; 16]);
        assert_eq!(w.nibbles_written, 0);
    }

    #[test]
    fn lstrb_commits_on_its_rising_edge_only() {
        let (mut w, _) = iwm_with_disk();
        // Any rise of PH3 in 3.5" mode commits whatever the lines hold
        // (here 000 with CA2 low: DIRTN in), so the ROM sets the lines
        // with LSTRB low, always.
        line(&mut w, 3, true);
        let mut want = [0u32; 16];
        want[DIRTN as usize] = 1;
        assert_eq!(strobes(&w, 0), want);
        // While it stays high, the lines change and nothing is committed.
        line(&mut w, 2, true);
        line(&mut w, 1, true);
        line(&mut w, 0, true);
        assert_eq!(strobes(&w, 0), want);
        assert!(w.drives35[0].disk.is_some(), "110 with CA2 high (eject) set up under a high LSTRB: not committed");
        // Every command is counted under CA2 << 3 | CA1 CA0 SEL.
        strobe(&mut w, MOTOR, false);
        assert!(!sense(&mut w, 0x4), "motor on");
        want[MOTOR as usize] = 1;
        assert_eq!(strobes(&w, 0), want);
        strobe(&mut w, MOTOR, true);
        assert!(sense(&mut w, 0x4), "motor off");
        want[8 | MOTOR as usize] = 1;
        assert_eq!(strobes(&w, 0), want);
        strobe(&mut w, SWITCHED, true);
        assert!(!sense(&mut w, 0x6), "the switched latch cleared");
    }

    #[test]
    fn seek_steps_one_track_a_strobe_within_0_to_79() {
        let (mut w, _) = iwm_with_disk();
        strobe(&mut w, DIRTN, false); // in: toward 79
        for t in 1..=79 {
            strobe(&mut w, STEP, false);
            assert_eq!(w.drives35[0].track, t);
            assert!(sense(&mut w, 0x2), "STEP high again at once (the model's step takes no time)");
            assert!(sense(&mut w, 0x5), "TK0 high off track 0");
        }
        strobe(&mut w, STEP, false);
        assert_eq!(w.drives35[0].track, 79, "stops at the last track");
        strobe(&mut w, DIRTN, true); // out
        assert!(sense(&mut w, 0x0), "DIRTN reads back out");
        for _ in 0..85 {
            strobe(&mut w, STEP, false);
        }
        assert_eq!(w.drives35[0].track, 0);
        assert!(!sense(&mut w, 0x5), "TK0 low");
    }

    /// The ROM's reader: poll the data register (Q6L, Q7L) every `poll`
    /// ticks; nibbles are the reads with bit 7 set.
    fn nibbles(w: &mut Iwm, now: &mut u64, poll: u64, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            *now += poll;
            let v = w.access(0xC0EC, None, *now);
            if v & 0x80 != 0 {
                out.push(v);
            }
        }
        out
    }

    /// Find sector `s` of `t` on `side` as the ROM will: an address field
    /// (D5 AA 96, five 6-and-2 values, the last their XOR), then its data
    /// field (D5 AA AD, the sector again, 703 nibbles).
    fn read_sector(w: &mut Iwm, now: &mut u64, t: usize, side: usize, s: usize) -> [u8; 524] {
        let inv = |n: u8| GCR62.iter().position(|&g| g == n).unwrap() as u8;
        let poll = 13; // a ~45-cycle loop at 2.8 MHz is 16 polls a nibble; this is tighter
        for _ in 0..40 {
            let mut prev = [0u8; 2];
            loop {
                let b = nibbles(w, now, poll, 1)[0];
                if prev == [0xD5, 0xAA] && b == 0x96 { break; }
                prev = [prev[1], b];
            }
            let f: Vec<u8> = nibbles(w, now, poll, 5).into_iter().map(inv).collect();
            assert_eq!(f[0] ^ f[1] ^ f[2] ^ f[3], f[4], "address checksum");
            assert_eq!(f[3], 0x22, "format: double sided, 2:1");
            let trk = (f[0] as usize) | (f[2] as usize & 1) << 6;
            assert_eq!((trk, (f[2] >> 5) as usize & 1), (t, side), "track and side");
            if f[1] as usize != s { continue; }
            let tail = nibbles(w, now, poll, 2);
            assert_eq!(tail, [0xDE, 0xAA], "address field's bit slip");
            let mut prev = [0u8; 2];
            loop {
                let b = nibbles(w, now, poll, 1)[0];
                if prev == [0xD5, 0xAA] && b == 0xAD { break; }
                prev = [prev[1], b];
            }
            let d = nibbles(w, now, poll, 704);
            assert_eq!(inv(d[0]) as usize, s, "the data field names its sector");
            let buf = decode_sector(&d[1..]).expect("data checksum");
            assert_eq!(nibbles(w, now, poll, 2), [0xDE, 0xAA]);
            return buf;
        }
        panic!("sector {s} of track {t} side {side} never came");
    }

    #[test]
    fn a_sector_of_every_zone_reads_back_through_the_iwm() {
        let (mut w, img) = iwm_with_disk();
        // Mode: with the IWM's enable off a Q6H Q7H write is the mode
        // (fast: 2 us cells; no motor-off timer); confirmed in the status.
        w.access(0xC0E8, None, 0);
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0x0F), 0);
        assert_eq!(w.access(0xC0EE, None, 0) & 0x1F, 0x0F);
        w.access(0xC0EC, None, 0);
        assert_eq!(w.mode() & 0x08, 0x08, "2 us cells: the 3.5\" drive's rate (verifier #2, B)");
        strobe(&mut w, MOTOR, false);
        w.access(0xC0EA, None, 0); // drive 1
        w.access(0xC0E9, None, 0); // the IWM's enable
        strobe(&mut w, DIRTN, false);
        let mut now = 0u64;
        let mut at = 0;
        for t in [0usize, 15, 16, 31, 32, 47, 48, 63, 64, 79] {
            while at < t {
                strobe(&mut w, STEP, false);
                at += 1;
            }
            for side in 0..2 {
                w.head = side == 1;
                for s in [0, sectors_on(t) - 1] {
                    let buf = read_sector(&mut w, &mut now, t, side, s);
                    let block = first_block(t) + side * sectors_on(t) + s;
                    assert_eq!(&buf[12..], &img[block * 512..block * 512 + 512], "t{t} side{side} s{s}");
                }
            }
        }
        // A whole revolution of track 79 side 1 is under 10,000 nibbles.
        assert!(w.drives35[0].disk.as_ref().unwrap().tracks[159].len() < 10_000);
        // The session's end: the motor off, the enable off.
        strobe(&mut w, MOTOR, true);
        w.access(0xC0E8, None, 0);
        assert!(!w.motor_on());
        assert!(sense(&mut w, 0x4), "the drive's motor stopped");
        // The read strobed only its table: motor on and off, direction in, steps.
        let mut want = [0u32; 16];
        want[MOTOR as usize] = 1;
        want[8 | MOTOR as usize] = 1;
        want[DIRTN as usize] = 1;
        want[STEP as usize] = 79;
        assert_eq!(strobes(&w, 0), want);
        untouched(&mut w, &img);
    }

    #[test]
    fn a_mode_write_with_the_enable_on_is_a_data_write() {
        // The U11b lesson, on the 3.5" side: Q6H then a store to Q7H is the
        // mode only while the IWM's enable is off; with it on, it writes a
        // nibble onto the track under the head.
        let (mut w, _) = iwm_with_disk();
        let before = w.drives35[0].disk.as_ref().unwrap().tracks[0].clone();
        strobe(&mut w, MOTOR, false);
        w.access(0xC0E9, None, 0);
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0x0F), 1000);
        assert_eq!(w.nibbles_written, 1);
        assert!(w.drives35[0].disk.as_ref().unwrap().tracks[0] != before, "the track under the head changed");
        assert_eq!(w.access(0xC0EE, None, 0) & 0x1F, 0, "the mode unchanged");
    }

    #[test]
    fn a_slot_6_recal_with_sel35_left_set_strobes_the_3_5_drive() {
        // Reviewer #3: the phase lines are shared. A Disk II recal (each
        // phase on, then off, 3 2 1 0) run with $C031 bit 6 still set
        // raises LSTRB once a cycle: DIRTN commands, counted. The ROM
        // clears sel35 before any slot 6 phase access; this is the disk log
        // seeing it when it doesn't.
        let (mut w, img) = iwm_with_disk();
        for _ in 0..20 {
            for p in [3u16, 2, 1, 0] {
                line(&mut w, p, true);
                line(&mut w, p, false);
            }
        }
        let mut want = [0u32; 16];
        want[DIRTN as usize] = 20;
        assert_eq!(strobes(&w, 0), want);
        untouched(&mut w, &img);
        // With sel35 clear, the same steps reach the Disk II's stepper and
        // no 3.5" command.
        w.sel35 = false;
        w.access(0xC0E9, None, 0);
        for p in [3u16, 2, 1, 0] {
            line(&mut w, p, true);
            line(&mut w, p, false);
        }
        assert_eq!(strobes(&w, 0), want);
    }

    #[test]
    fn eject_is_a_command_the_reader_never_strobes() {
        let (mut w, _) = iwm_with_disk();
        strobe(&mut w, EJECT, true);
        assert!(w.drives35[0].disk.is_none(), "CA2 high on 110 ejects");
        assert_eq!(strobes(&w, 0)[8 | EJECT as usize], 1);
    }
}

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
/// IWM fast mode: 2 us bit cells, 16 us per nibble.
pub const TICKS_PER_NIBBLE_FAST: u64 = 229;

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
            0x5 => self.track != 0,               // TK0: low = at track 0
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
    }
}

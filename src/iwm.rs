//! IWM (sheet 4, UE6) and a 5.25" drive on the J8 disk port.
//!
//! From the schematic: A0-A3 select one of 16 soft switches; PH0-3 step the
//! head; EN1/EN2 pick the drive; RD/WDAT/WREQ carry the bit stream; SENSE is
//! write-protect. NOT-FROM-SCHEMATIC: IWM register semantics (Q6/Q7 select
//! data/status/handshake/mode) and the 6-and-2 GCR disk format.
//!
//! With $C031 bit 6 set the same lines drive 3.5" drives (`drive35`).

use crate::drive35::Drive35;
use crate::timing::TICKS_PER_NIBBLE_FAST;

use crate::timing::{MOTOR_OFF_TICKS as MOTOR_OFF_DELAY, TICKS_PER_NIBBLE};

pub const GCR62: [u8; 64] = [
    0x96, 0x97, 0x9A, 0x9B, 0x9D, 0x9E, 0x9F, 0xA6, 0xA7, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF, 0xB2, 0xB3,
    0xB4, 0xB5, 0xB6, 0xB7, 0xB9, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xCB, 0xCD, 0xCE, 0xCF, 0xD3,
    0xD6, 0xD7, 0xD9, 0xDA, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE5, 0xE6, 0xE7, 0xE9, 0xEA, 0xEB, 0xEC,
    0xED, 0xEE, 0xEF, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF,
];

/// Physical sector -> image sector, per image sector order.
const DOS_ORDER: [usize; 16] = [0, 7, 14, 6, 13, 5, 12, 4, 11, 3, 10, 2, 9, 1, 8, 15];
const PRODOS_ORDER: [usize; 16] = [0, 8, 1, 9, 2, 10, 3, 11, 4, 12, 5, 13, 6, 14, 7, 15];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Dos,
    ProDos,
}

pub struct Disk525 {
    pub tracks: Vec<Vec<u8>>,
    pub write_protect: bool,
    pub volume: u8,
    order: Order,
}

/// Inverse of `encode_62`: 343 data-field nibbles back to 256 bytes.
pub fn decode_62(nibs: &[u8]) -> Option<Vec<u8>> {
    let inv = |n: u8| GCR62.iter().position(|&g| g == n).map(|p| p as u8);
    let mut a = 0u8;
    let mut vals = Vec::with_capacity(342);
    for &n in &nibs[..342] {
        a ^= inv(n)?;
        vals.push(a);
    }
    if inv(nibs[342])? != a { return None; }
    let (aux, main) = vals.split_at(86);
    Some((0..256).map(|i| {
        let x = aux[i % 86] >> (2 * (i / 86));
        main[i] << 2 | (x & 1) << 1 | (x >> 1) & 1
    }).collect())
}

fn four_and_four(out: &mut Vec<u8>, b: u8) {
    out.push((b >> 1) | 0xAA);
    out.push(b | 0xAA);
}

/// Encode one 256-byte sector into the 343-nibble data field body.
pub fn encode_62(data: &[u8]) -> Vec<u8> {
    let swap = |b: u8| (b & 1) << 1 | (b >> 1) & 1;
    let mut vals = Vec::with_capacity(342);
    for k in 0..86 {
        let mut v = swap(data[k]);
        if k + 86 < 256 { v |= swap(data[k + 86]) << 2; }
        if k + 172 < 256 { v |= swap(data[k + 172]) << 4; }
        vals.push(v);
    }
    vals.extend(data.iter().map(|b| b >> 2));
    let mut out = Vec::with_capacity(343);
    let mut prev = 0;
    for v in vals {
        out.push(GCR62[(v ^ prev) as usize]);
        prev = v;
    }
    out.push(GCR62[prev as usize]);
    out
}

impl Disk525 {
    /// Decode the nibble tracks back into a 140K image in the original order.
    pub fn to_image(&self) -> Vec<u8> {
        let map = if self.order == Order::Dos { &DOS_ORDER } else { &PRODOS_ORDER };
        let mut img = vec![0u8; 35 * 16 * 256];
        for (t, tr) in self.tracks.iter().enumerate() {
            let len = tr.len();
            let at = |i: usize| tr[i % len];
            let mut sector = None;
            for i in 0..len {
                match (at(i), at(i + 1), at(i + 2)) {
                    (0xD5, 0xAA, 0x96) => {
                        let de = |j: usize| ((at(i + j) << 1) | 1) & at(i + j + 1);
                        sector = Some(de(7) as usize);
                    }
                    (0xD5, 0xAA, 0xAD) => {
                        if let Some(p) = sector.take().filter(|&p| p < 16) {
                            let nib: Vec<u8> = (0..343).map(|k| at(i + 3 + k)).collect();
                            if let Some(data) = decode_62(&nib) {
                                let off = (t * 16 + map[p]) * 256;
                                img[off..off + 256].copy_from_slice(&data);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        img
    }

    pub fn from_image(img: &[u8], order: Order) -> Result<Self, String> {
        if img.len() != 35 * 16 * 256 {
            return Err(format!("5.25\" image must be 143360 bytes, got {}", img.len()));
        }
        let map = if order == Order::Dos { &DOS_ORDER } else { &PRODOS_ORDER };
        let volume = 254;
        let tracks = (0..35)
            .map(|t| {
                let mut tr = vec![0xFF; 48];
                for p in 0..16 {
                    tr.extend([0xD5, 0xAA, 0x96]);
                    for b in [volume, t as u8, p as u8, volume ^ t as u8 ^ p as u8] {
                        four_and_four(&mut tr, b);
                    }
                    tr.extend([0xDE, 0xAA, 0xEB]);
                    tr.extend([0xFF; 6]);
                    tr.extend([0xD5, 0xAA, 0xAD]);
                    let off = (t * 16 + map[p]) * 256;
                    tr.extend(encode_62(&img[off..off + 256]));
                    tr.extend([0xDE, 0xAA, 0xEB]);
                    tr.extend([0xFF; 27]);
                }
                tr
            })
            .collect();
        Ok(Disk525 { tracks, write_protect: false, volume, order })
    }
}

/// One event on the disk port, for the never-write pins (Threadsnake
/// T7a-0, lead #6): what the software told the drives, whatever path
/// told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskEvent {
    /// LSTRB's rising edge with `$C031`'s 3.5" select set: a command to
    /// 3.5" drive `drive` (0, 1), with `ca` = CA2 CA1 CA0 and SEL; `en`:
    /// the IWM's enable was on (a real drive takes a command only then,
    /// lead #14; the model takes it regardless).
    Strobe { drive: u8, ca: u8, sel: bool, en: bool },
    /// A status-register read (Q6H, Q7L) with the 3.5" select set: drive
    /// `drive`'s SENSE for register `reg` (CA2 CA1 CA0 SEL); `en` as above
    /// (a real drive drives SENSE only while enabled).
    Sense { drive: u8, reg: u8, en: bool },
    /// A mode-register write (Q6H, then a store to Q7H, the enable off).
    Mode(u8),
    /// A write to `$C031`, whole.
    Diskreg(u8),
}

#[derive(Default)]
pub struct Iwm {
    pub disks: [Option<Disk525>; 2],
    pub drives35: [Drive35; 2],
    /// $C031 bit 6: phase lines and data go to the 3.5" drives.
    pub sel35: bool,
    /// $C031 bit 7: SEL line (3.5" head / register select).
    pub head: bool,
    /// Tick at which the write shift register runs dry (underrun).
    drain_at: u64,
    phases: u8,
    /// Head position in half tracks.
    pub half_track: [i32; 2],
    motor: bool,
    motor_off_at: Option<u64>,
    drive2: bool,
    /// The drives' lights lit since the last `take_leds` (crate::leds).
    lit: u8,
    q6: bool,
    q7: bool,
    mode: u8,
    last_pos: Option<usize>,
    write_pos: usize,
    now: u64,
    /// Nibbles written to a disk (or tried, onto a protected one): the
    /// read-only readers' promise made testable (Threadsnake T6a U11b).
    pub nibbles_written: u64,
    /// The write instrument (Threadsnake T7b U6, verifier #3.1). The model
    /// puts every store on the track; a real IWM in async mode (mode bit
    /// 1) would lose one made before the handshake's ready (`write_early`:
    /// it overwrites the latch) and stop at one made after the buffer ran
    /// dry (`write_underruns`). Counted, never acted on. Kept across /RESET.
    pub write_early: u64,
    pub write_underruns: u64,
    /// Write sessions: Q7 rising with the motor on.
    pub write_sessions: u64,
    /// When Some, the tick of every store with the motor on (the 5.25"'s
    /// sync mode has no handshake: its pins check the cadence).
    pub write_log: Option<Vec<u64>>,
    /// NOT-FROM-SCHEMATIC, for tests only (off by default): a head
    /// resting between two tracks reads nothing. A real Disk II reads
    /// there marginally, sometimes well and sometimes not at all; this is
    /// the pessimistic end (Threadsnake T6a U11c, lead #45).
    pub silent_half_tracks: bool,
    /// For tests only (off by default): a drive whose write head is dead.
    /// Stores are counted and logged but never reach the track, so a
    /// writer that reads back from the disk sees the old data (Threadsnake
    /// T7b U6, reviewer #2.8).
    pub dead_write_head: bool,
    /// When Some, every `DiskEvent` is appended (off by default, as
    /// `System::io_log`). Kept across /RESET, as `nibbles_written` is.
    pub disk_log: Option<Vec<DiskEvent>>,
}

impl Iwm {
    /// /RESET clears the IWM's switches; inserted disks stay put.
    pub fn reset(&mut self) {
        let disks = std::mem::take(&mut self.disks);
        let drives35 = std::mem::take(&mut self.drives35);
        let heads = self.half_track;
        let (log, written) = (self.disk_log.take(), self.nibbles_written);
        let (early, under, sessions, wlog) = (self.write_early, self.write_underruns, self.write_sessions, self.write_log.take());
        *self = Iwm {
            disks, drives35, half_track: heads, disk_log: log, nibbles_written: written,
            write_early: early, write_underruns: under, write_sessions: sessions, write_log: wlog,
            ..Default::default()
        };
    }

    fn record(&mut self, e: DiskEvent) {
        if let Some(l) = &mut self.disk_log { l.push(e); }
    }

    /// A write to `$C031`: bit 6 the 3.5" select, bit 7 SEL.
    pub fn set_diskreg(&mut self, val: u8) {
        self.sel35 = val & 0x40 != 0;
        self.head = val & 0x80 != 0;
        self.lit |= self.enabled();
        self.record(DiskEvent::Diskreg(val));
    }

    /// The never-write check (Threadsnake T7a-0, lead #6), for each
    /// `(drive, image)` as `Machine::insert_disk` placed it (800K: the
    /// 3.5" drive, else the 5.25"): no nibble written or tried since
    /// power-on, the disk still in, every nibble track as built from the
    /// image, and the image read back equal. Err says which failed.
    pub fn unchanged(&mut self, disks: &[(usize, &[u8])]) -> Result<(), String> {
        if self.nibbles_written != 0 {
            return Err(format!("{} nibbles written", self.nibbles_written));
        }
        for &(drive, img) in disks {
            if img.len() == crate::drive35::BLOCKS_800K * 512 {
                let d = self.drives35[drive].disk.as_mut().ok_or(format!("3.5\" drive {drive}: no disk"))?;
                let fresh = crate::drive35::Disk35::from_image(img)?;
                if let Some(t) = (0..d.tracks.len()).find(|&t| d.tracks[t] != fresh.tracks[t]) {
                    return Err(format!("3.5\" drive {drive}: track {} side {} changed", t / 2, t % 2));
                }
                if d.to_image() != img {
                    return Err(format!("3.5\" drive {drive}: the image changed"));
                }
            } else {
                let d = self.disks[drive].as_ref().ok_or(format!("5.25\" drive {drive}: no disk"))?;
                let fresh = Disk525::from_image(img, d.order)?;
                if let Some(t) = (0..d.tracks.len()).find(|&t| d.tracks[t] != fresh.tracks[t]) {
                    return Err(format!("5.25\" drive {drive}: track {t} changed"));
                }
                if d.to_image() != img {
                    return Err(format!("5.25\" drive {drive}: the image changed"));
                }
            }
        }
        Ok(())
    }

    fn nibble_ticks(&self) -> u64 {
        if self.mode & 0x08 != 0 { TICKS_PER_NIBBLE_FAST } else { TICKS_PER_NIBBLE }
    }

    /// Selected 3.5" drive register: CA2 CA1 CA0 SEL.
    fn reg35(&self) -> u8 {
        (self.phases & 7) << 1 | self.head as u8
    }

    /// The nibble track under the head of whichever drive is selected.
    fn cur_track(&mut self) -> Option<&mut Vec<u8>> {
        if self.sel35 {
            let (head, dr) = (self.head as usize, &mut self.drives35[self.drive2 as usize]);
            if !dr.motor_on() { return None; }
            let t = dr.track;
            dr.disk.as_mut().map(|d| &mut d.tracks[t * 2 + head])
        } else {
            let (drive, ht) = (self.drive(), self.half_track[self.drive()]);
            if self.silent_half_tracks && ht % 2 != 0 { return None; }
            self.disks[drive].as_mut().and_then(|d| d.tracks.get_mut((ht / 2) as usize))
        }
    }

    pub fn motor_on(&self) -> bool {
        self.motor
    }

    /// The drive whose enable line is low now, as a light (crate::leds):
    /// the IWM's motor-on goes to the selected drive of the selected pair.
    fn enabled(&self) -> u8 {
        if !self.motor { return 0; }
        1 << (2 * self.sel35 as u8 + self.drive2 as u8)
    }

    /// The drives' lights lit at any time since the last call: bits of
    /// crate::leds::Leds (DISK525, DISK35).
    pub fn take_leds(&mut self) -> u32 {
        let now = self.enabled();
        let r = self.lit | now;
        self.lit = now;
        r as u32
    }

    /// The mode register's five bits (Q6H Q7H with the enable off): for
    /// pins that the ROM's 3.5" reader sets 2 us cells (Threadsnake T7a).
    pub fn mode(&self) -> u8 {
        self.mode
    }

    pub fn advance(&mut self, ticks: u64) {
        self.now += ticks;
        if let Some(t) = self.motor_off_at {
            if self.now >= t {
                self.motor = false;
                self.motor_off_at = None;
            }
        }
    }

    fn drive(&self) -> usize {
        self.drive2 as usize
    }

    fn read_nibble(&mut self, ticks: u64) -> u8 {
        let nt = self.nibble_ticks();
        let Some(tr) = self.cur_track() else { return 0xFF };
        let pos = ((ticks / nt) as usize) % tr.len();
        let b = tr[pos];
        if self.last_pos == Some(pos) {
            return b & 0x7F;
        }
        self.last_pos = Some(pos);
        b
    }

    fn write_nibble(&mut self, v: u8) {
        self.nibbles_written += 1;
        let pos = self.write_pos;
        let wp = if self.sel35 {
            self.drives35[self.drive2 as usize].disk.as_ref().is_none_or(|d| d.write_protect)
        } else {
            self.disks[self.drive()].as_ref().is_none_or(|d| d.write_protect)
        };
        if wp || self.dead_write_head { return; }
        if self.sel35 {
            let (head, dr) = (self.head as usize, &mut self.drives35[self.drive2 as usize]);
            let t = dr.track;
            if let Some(d) = &mut dr.disk { d.mark_dirty(t * 2 + head); }
        }
        let Some(tr) = self.cur_track() else { return };
        let len = tr.len();
        tr[pos % len] = v;
        self.write_pos = (pos + 1) % len;
    }

    fn step(&mut self, phase: u8, on: bool) {
        let bit = 1 << phase;
        if on { self.phases |= bit } else { self.phases &= !bit }
        if !on || !self.motor { return; }
        let ht = &mut self.half_track[self.drive2 as usize];
        let diff = (phase as i32 - *ht).rem_euclid(4);
        if diff == 1 { *ht += 1 } else if diff == 3 { *ht -= 1 }
        *ht = (*ht).clamp(0, 68);
    }

    /// The SENSE line: write protect on a 5.25" drive, the selected
    /// register on a 3.5" drive.
    fn sense(&self) -> bool {
        if self.sel35 {
            self.drives35[self.drive2 as usize].sense(self.reg35())
        } else {
            self.disks[self.drive()].as_ref().is_none_or(|d| d.write_protect)
        }
    }

    /// Access to $C0E0+n. `write` carries the value on a CPU write.
    pub fn access(&mut self, a: u16, write: Option<u8>, ticks: u64) -> u8 {
        let n = (a & 0xF) as u8;
        let on = n & 1 == 1;
        match n >> 1 {
            0..=3 if self.sel35 => {
                let bit = 1 << (n >> 1);
                let was = self.phases;
                if on { self.phases |= bit } else { self.phases &= !bit }
                // LSTRB (PH3) rising edge commits a command to the drive.
                if n >> 1 == 3 && on && was & 8 == 0 {
                    let e = DiskEvent::Strobe { drive: self.drive2 as u8, ca: self.phases & 7, sel: self.head, en: self.motor };
                    self.record(e);
                    let cmd = (self.phases & 3) << 1 | self.head as u8;
                    let ca2 = self.phases & 4 != 0;
                    self.drives35[self.drive2 as usize].command(cmd, ca2);
                }
            }
            0..=3 => self.step(n >> 1, on),
            4 => {
                if on {
                    self.motor = true;
                    self.motor_off_at = None;
                } else if self.motor && self.mode & 0x04 == 0 {
                    self.motor_off_at.get_or_insert(self.now + MOTOR_OFF_DELAY);
                } else {
                    self.motor = false;
                }
                self.lit |= self.enabled();
            }
            5 => {
                self.drive2 = on;
                self.lit |= self.enabled();
            }
            6 => self.q6 = on,
            _ => {
                if on && !self.q7 {
                    let nt = self.nibble_ticks();
                    self.write_pos = self.cur_track().map_or(0, |t| ((ticks / nt) as usize) % t.len());
                    self.drain_at = ticks + nt;
                    if self.motor { self.write_sessions += 1; }
                }
                self.q7 = on;
            }
        }
        if let Some(v) = write {
            if self.q6 && self.q7 && on {
                if self.motor {
                    let nt = self.nibble_ticks();
                    if self.mode & 0x02 != 0 {
                        if ticks >= self.drain_at { self.write_underruns += 1 }
                        else if ticks + nt < self.drain_at { self.write_early += 1 }
                    }
                    if let Some(l) = &mut self.write_log { l.push(ticks); }
                    self.drain_at = if ticks >= self.drain_at { ticks + nt } else { self.drain_at + nt };
                    self.write_nibble(v)
                } else {
                    self.mode = v & 0x1F;
                    self.record(DiskEvent::Mode(self.mode));
                }
            }
            return 0;
        }
        if on { return 0; } // only even addresses drive the data bus
        match (self.q6, self.q7) {
            (false, false) => if self.motor { self.read_nibble(ticks) } else { 0xFF },
            (true, false) => {
                if self.sel35 {
                    let e = DiskEvent::Sense { drive: self.drive2 as u8, reg: self.reg35(), en: self.motor };
                    self.record(e);
                }
                (self.sense() as u8) << 7 | (self.motor as u8) << 5 | self.mode
            }
            (false, true) => {
                // Handshake: bit 7 = write buffer empty, bit 6 low = underrun.
                let nt = self.nibble_ticks();
                let ready = ticks + nt >= self.drain_at;
                let running = ticks < self.drain_at;
                (ready as u8) << 7 | (running as u8) << 6
            }
            (true, true) => 0xFF,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    fn disk35() -> Vec<u8> {
        (0..crate::drive35::BLOCKS_800K * 512).map(|i| (i * 7 + i / 512) as u8).collect()
    }

    #[test]
    fn the_disk_log_is_off_until_asked_for() {
        let mut w = Iwm::default();
        assert!(w.disk_log.is_none());
        w.set_diskreg(0x40);
        w.access(0xC0E7, None, 0);
        assert!(w.disk_log.is_none(), "nothing kept unless asked");
    }

    #[test]
    fn the_disk_log_records_strobes_modes_and_c031() {
        let mut w = Iwm::default();
        w.drives35[1].insert(crate::drive35::Disk35::from_image(&disk35()).unwrap());
        w.disk_log = Some(Vec::new());
        // The mode, with the enable off: logged.
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0x0F), 0);
        w.access(0xC0EC, None, 0);
        // $C031 whole: 3.5" select and SEL.
        w.set_diskreg(0xC0);
        // Drive 2; CA1 on, CA2 on, then LSTRB up: CA2 CA1 CA0 = 110 with SEL
        // high (command 101, a no-op to the model, logged as it is).
        w.access(0xC0EB, None, 0);
        w.access(0xC0E3, None, 0);
        w.access(0xC0E5, None, 0);
        w.access(0xC0E7, None, 0);
        w.access(0xC0E6, None, 0);
        // With 3.5" select off, PH3's rise is a Disk II phase: no strobe.
        w.set_diskreg(0x00);
        w.access(0xC0E7, None, 0);
        assert_eq!(w.disk_log.as_deref().unwrap(), &[
            DiskEvent::Mode(0x0F),
            DiskEvent::Diskreg(0xC0),
            DiskEvent::Strobe { drive: 1, ca: 0b110, sel: true, en: false },
            DiskEvent::Diskreg(0x00),
        ]);
        // A Q6H Q7H store with the enable on is a nibble, not a mode.
        w.access(0xC0E9, None, 0);
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0x0C), 10);
        assert_eq!(w.disk_log.as_ref().unwrap().len(), 4, "no Mode logged");
        assert_eq!(w.nibbles_written, 1);
    }

    #[test]
    fn the_disk_log_records_the_enable_with_strobes_and_status_reads() {
        // Lead #14: a real 3.5" drive answers only while the IWM's enable
        // is on; the model doesn't enforce it, so the log records it.
        let mut w = Iwm::default();
        w.disk_log = Some(Vec::new());
        w.set_diskreg(0x40);
        w.access(0xC0E1, None, 0); // CA0: register 2 (STEP)
        w.access(0xC0ED, None, 0);
        w.access(0xC0EE, None, 0); // status, enable off
        w.access(0xC0E9, None, 0);
        w.access(0xC0EE, None, 0); // status, enable on
        w.access(0xC0E7, None, 0); // LSTRB up, enable on
        w.set_diskreg(0x00);
        w.access(0xC0EE, None, 0); // slot 6's status: no 3.5" status read
        let log = w.disk_log.as_deref().unwrap();
        assert_eq!(&log[1..], &[
            DiskEvent::Sense { drive: 0, reg: 2, en: false },
            DiskEvent::Sense { drive: 0, reg: 2, en: true },
            DiskEvent::Strobe { drive: 0, ca: 0b001, sel: false, en: true },
            DiskEvent::Diskreg(0),
        ]);
    }

    #[test]
    fn reset_keeps_the_log_and_the_write_count() {
        let mut w = Iwm::default();
        w.disk_log = Some(Vec::new());
        w.set_diskreg(0x40);
        w.access(0xC0E9, None, 0);
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0), 10);
        w.reset();
        assert_eq!(w.nibbles_written, 1, "a write before a reset still counts");
        assert_eq!(w.disk_log.as_deref().unwrap(), &[DiskEvent::Diskreg(0x40)]);
        assert!(!w.sel35);
    }

    #[test]
    fn unchanged_is_three_checks_on_both_drives() {
        let img35 = disk35();
        let img525: Vec<u8> = (0..143360).map(|i| (i * 3) as u8).collect();
        let fresh = || {
            let mut w = Iwm::default();
            w.drives35[0].insert(crate::drive35::Disk35::from_image(&img35).unwrap());
            w.disks[0] = Some(Disk525::from_image(&img525, Order::ProDos).unwrap());
            w
        };
        let both = [(0, &img35[..]), (0, &img525[..])];
        assert_eq!(fresh().unchanged(&both), Ok(()));
        // A nibble tried, onto a protected disk: nothing changed, but a write.
        let mut w = fresh();
        w.nibbles_written = 1;
        assert!(w.unchanged(&both).is_err());
        // A garbled 3.5" data field: the image can't tell, the tracks can.
        let mut w = fresh();
        let d = w.drives35[0].disk.as_mut().unwrap();
        let at = d.tracks[0].iter().position(|&b| b == 0xAD).unwrap();
        d.tracks[0][at + 10..at + 210].fill(0xFF);
        d.mark_dirty(0);
        assert!(d.to_image() == img35);
        assert!(w.unchanged(&both).unwrap_err().contains("3.5"));
        // A 5.25" track changed.
        let mut w = fresh();
        w.disks[0].as_mut().unwrap().tracks[5][100] ^= 0x01;
        assert!(w.unchanged(&both).unwrap_err().contains("5.25"));
        // Ejected.
        let mut w = fresh();
        w.drives35[0].command(0b110, true);
        assert!(w.unchanged(&both).unwrap_err().contains("no disk"));
    }

    #[test]
    fn write_instrument_counts_early_stores_underruns_and_sessions() {
        // T7b U6 (verifier #3.1): the model writes every store, so the
        // pins need to see what a real IWM would drop. In async mode a
        // store before the handshake's ready is early; one after the
        // buffer ran dry is an underrun. Counted only; behaviour as before.
        let nt = TICKS_PER_NIBBLE_FAST;
        let mut w = Iwm::default();
        w.drives35[0].insert(crate::drive35::Disk35::from_image(&disk35()).unwrap());
        w.set_diskreg(0x40);
        w.access(0xC0ED, None, 0);
        w.access(0xC0EF, Some(0x0F), 0); // the mode, the enable off
        w.access(0xC0EE, None, 0); // Q7L, Q6L: read mode
        w.access(0xC0EC, None, 0);
        w.access(0xC0E9, None, 0); // enable on; the 3.5"'s motor:
        w.drives35[0].command(0b100, false);
        w.write_log = Some(Vec::new());
        // A session paced by the handshake: nothing counted.
        let mut t = 1000;
        w.access(0xC0ED, None, t);
        w.access(0xC0EF, Some(0xFF), t);
        for _ in 0..20 {
            loop {
                t += 40;
                if w.access(0xC0EC, None, t) & 0x80 != 0 { break; }
            }
            w.access(0xC0ED, Some(0x96), t);
        }
        assert_eq!((w.write_early, w.write_underruns, w.write_sessions), (0, 0, 1));
        // Two stores at once: the second before ready.
        w.access(0xC0ED, Some(0x96), t);
        assert_eq!((w.write_early, w.write_underruns), (1, 0));
        // A wait of three nibbles: the buffer ran dry.
        t += 4 * nt;
        w.access(0xC0ED, Some(0x96), t);
        assert_eq!((w.write_early, w.write_underruns), (1, 1));
        assert_eq!(w.write_log.as_ref().unwrap().len(), 23, "every store's tick");
        w.access(0xC0EE, None, t); // Q7L: the session's end
        // Sync mode (the 5.25"'s $04): no handshake, nothing counted.
        w.set_diskreg(0x00);
        w.access(0xC0E8, None, t);
        w.access(0xC0ED, None, t);
        w.access(0xC0EF, Some(0x04), t);
        w.access(0xC0EE, None, t);
        w.access(0xC0EC, None, t);
        w.disks[0] = Some(Disk525::from_image(&vec![0; 143360], Order::ProDos).unwrap());
        w.access(0xC0E9, None, t);
        w.access(0xC0ED, None, t);
        w.access(0xC0EF, Some(0xFF), t);
        w.access(0xC0ED, Some(0xFF), t);
        w.access(0xC0ED, Some(0xFF), t + 100 * nt);
        assert_eq!((w.write_early, w.write_underruns, w.write_sessions), (1, 1, 2));
        w.reset();
        assert_eq!((w.write_early, w.write_underruns, w.write_sessions), (1, 1, 2), "kept across /RESET");
    }

    #[test]
    fn gcr_table_is_the_valid_disk_byte_set() {
        // Disk bytes: high bit set, two adjacent 1s, at most one 00 pair, not D5/AA.
        let valid: Vec<u8> = (0x80..=0xFFu8)
            .filter(|&b| {
                let ones = (0..6).any(|i| (b >> i) & 3 == 3);
                let zero_pairs = (0..7).filter(|i| (b >> i) & 3 == 0).count();
                ones && zero_pairs <= 1 && b != 0xD5 && b != 0xAA
            })
            .collect();
        assert_eq!(valid, GCR62.to_vec());
    }

    #[test]
    fn six_and_two_roundtrip() {
        let data: Vec<u8> = (0..256).map(|i| (i * 37 + 11) as u8).collect();
        assert_eq!(decode_62(&encode_62(&data)).unwrap(), data);
    }

    #[test]
    fn nibblized_track_has_sixteen_address_fields_in_order() {
        let mut img = vec![0u8; 143360];
        img[(3 * 16 + 7) * 256] = 0xA5; // DOS logical sector 7 of track 3 = physical 1
        let d = Disk525::from_image(&img, Order::Dos).unwrap();
        let t = &d.tracks[3];
        let mut found = vec![];
        for i in 0..t.len() - 14 {
            if t[i..i + 3] == [0xD5, 0xAA, 0x96] {
                let de = |j: usize| ((t[i + j] << 1) | 1) & t[i + j + 1];
                assert_eq!(de(5), 3);
                found.push(de(7));
                if de(7) == 1 {
                    let data = &t[i + 14 + 6 + 3..i + 14 + 6 + 3 + 343];
                    assert_eq!(decode_62(data).unwrap()[0], 0xA5);
                }
            }
        }
        assert_eq!(found, (0..16).collect::<Vec<u8>>());
    }

    #[test]
    fn image_roundtrips_through_nibbles_in_both_orders() {
        let img: Vec<u8> = (0..143360).map(|i| (i * 7 + i / 256) as u8).collect();
        for order in [Order::Dos, Order::ProDos] {
            let d = Disk525::from_image(&img, order).unwrap();
            assert!(d.to_image() == img, "{order:?}");
        }
    }

    #[test]
    fn stepping_phases_moves_the_head() {
        let mut w = Iwm::default();
        w.access(0xC0E9, None, 0);
        for p in [1u16, 2, 3, 0] {
            w.access(0xC0E0 + p * 2 + 1, None, 0);
            w.access(0xC0E0 + p * 2, None, 0);
        }
        assert_eq!(w.half_track[0], 4, "two tracks in");
        w.access(0xC0E7, None, 0); // phase 3: back one half track
        assert_eq!(w.half_track[0], 3);
    }

    #[test]
    fn data_register_yields_each_nibble_once_with_bit7() {
        let img = vec![0u8; 143360];
        let mut w = Iwm::default();
        w.disks[0] = Some(Disk525::from_image(&img, Order::Dos).unwrap());
        w.access(0xC0E9, None, 0);
        w.access(0xC0EE, None, 0); // even address in read mode: consumes nibble 0
        let a = w.access(0xC0EC, None, TICKS_PER_NIBBLE);
        let b = w.access(0xC0EC, None, TICKS_PER_NIBBLE + 10);
        assert_eq!(a, 0xFF);
        assert_eq!(b, 0x7F, "same nibble again: not ready");
        let c = w.access(0xC0EC, None, TICKS_PER_NIBBLE * 48);
        assert_eq!(c, 0xD5);
    }

    /// The drives' lights (blinkenlights): a drive's light follows its
    /// enable line, which the IWM drives from its motor-on (with the one
    /// second motor-off delay) to the selected drive: $C0EA/B pick drive
    /// 1 or 2, $C031 bit 6 the 3.5" or the 5.25" pair. Each frame takes
    /// whether it was lit at any time since the last.
    #[test]
    fn the_lights_follow_the_drive_enable() {
        use crate::leds::Leds;
        let mut w = Iwm::default();
        assert_eq!(w.take_leds(), 0, "dark");
        w.access(0xC0E9, None, 0); // motor on, drive 1
        assert_eq!(w.take_leds(), Leds::DISK525[0]);
        assert_eq!(w.take_leds(), Leds::DISK525[0], "on: lit every frame");
        w.access(0xC0EB, None, 0); // drive 2
        assert_eq!(w.take_leds(), Leds::DISK525[0] | Leds::DISK525[1], "both, this frame");
        assert_eq!(w.take_leds(), Leds::DISK525[1]);
        w.access(0xC0E8, None, 0); // motor off: the enable holds a second
        w.advance(MOTOR_OFF_DELAY / 2);
        assert_eq!(w.take_leds(), Leds::DISK525[1], "the motor-off delay");
        w.advance(MOTOR_OFF_DELAY);
        assert_eq!(w.take_leds(), Leds::DISK525[1], "went out this frame");
        assert_eq!(w.take_leds(), 0, "out");
        w.set_diskreg(0x40); // the 3.5" pair
        w.access(0xC0EA, None, 0);
        w.access(0xC0E9, None, 0);
        w.access(0xC0E8, None, 0);
        w.mode = 0x04; // no motor-off delay
        w.access(0xC0E9, None, 0);
        w.access(0xC0E8, None, 0);
        assert_eq!(w.take_leds(), Leds::DISK35[0], "a blink inside one frame still shows");
        assert_eq!(w.take_leds(), 0);
    }
}

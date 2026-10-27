//! The Apple II SCSI Card, rev C (ROM 341-0437-A): an NCR 5380, 8K of
//! RAM and 16K of ROM.
//!
//! Tags: [TR] the *Apple II SCSI Card Technical Reference* (A2G0029);
//! [SCH-GG] GGLabs' published schematic of their rev C re-engineering
//! (A2SCSI rev A00), read for the wiring Apple's manual doesn't give;
//! [ROM] what the card's own firmware does (the gorlik disassembly of
//! 341-0437-A). Mailbox #19 has the reading.
//!
//! | `$C0nX` | [TR] Table 2-1 | here |
//! |---|---|---|
//! | 0-7 | 5380 registers | `Ncr5380::read/write` |
//! | 8 | PDMA/DACK | one DACK cycle; nothing moves with DRQ low |
//! | 9 | SCSI ID switch | ID 7: `$80` |
//! | A | bank select | write-only latch: bits 0-3 ROM bank, 4-6 RAM bank |
//! | B | reset 5380 | any access |
//! | D | PDMA enable | no effect ([SCH-GG] the decoder's output is unconnected) |
//! | E | DRQ on D7 | D0-D6 read 0 |
//!
//! `$Cn00-$CnFF` is ROM offset 0-255 of bank 0 or 8 (bank bit 3 is ROM A13,
//! which IOSEL doesn't gate [SCH-GG]). `$C800-$CBFF` is the selected 1K of
//! RAM, `$CC00-$CFFF` the selected 1K of ROM [TR pp. 5-8, Figure 2-4
//! (RAM bank bits 6-4, ROM bank 3-0) and Table 2-1; ROM: code runs at
//! $CC00, tables at $C831].

use crate::scsi::apm::{self, HdImage};
use crate::scsi::disk::Disk;
use crate::scsi::mech::Mech;
use crate::scsi::ncr5380::Ncr5380;
use crate::scsi::Target;
use crate::slot::SlotCard;

pub const ROM_SIZE: usize = 0x4000;
const RAM_SIZE: usize = 0x2000;
/// The card's own SCSI ID: [SCH-GG] U17 reads the ID switch inverted, and
/// the ROM ORs `$C0n9` into the selection byte [ROM bank 0 $CECC], so ID 7
/// reads `$80`.
pub const HOST_ID: u8 = 7;
/// Where the card goes unless told otherwise: the boot scan's first slot.
pub const DEFAULT_SLOT: usize = 7;
/// The drives' volume by default, in percent: the level the sound was
/// tuned at (scsi::acoustic); 100 is twice its amplitude.
pub const DEFAULT_DRIVE_VOLUME: u8 = 50;

pub struct ScsiCard {
    rom: Vec<u8>,
    ram: Vec<u8>,
    /// [SCH-GG] U15 74LS273, cleared by /RST.
    bank: u8,
    chip: Ncr5380,
    /// How each ID's disk goes back to its file.
    images: [Option<HdImage>; 7],
    /// When each byte-moving `$C0n8` read happened, while asked (U6's
    /// rate measurement). Not bus-visible.
    dack_log: Option<Vec<u64>>,
    /// The seeks' lengths in cylinders as `mix_sound` takes them, while
    /// asked (the seek demo's headless check). Not bus-visible.
    seek_log: Option<Vec<u32>>,
    /// Every mechanism event as `mix_sound` takes it, while asked (the
    /// drive-sound renderer, examples/drivesound). Not bus-visible.
    event_log: Option<Vec<crate::scsi::mech::Event>>,
    /// What the drives sound like (U7b): one box beside the computer.
    acoustic: crate::scsi::acoustic::Acoustic,
    /// The drives' volume, 0-100% (DEFAULT_DRIVE_VOLUME).
    volume: u8,
    /// `$C0n8` accesses made while DRQ was low: on the real card U16A holds
    /// RDY until DRQ rises; here nothing moves (#6, #19). A driver that
    /// relies on that hold would read a stale byte, so these are counted
    /// (reviewer #40.1) and pinned at zero.
    stale_dacks: u64,
    /// Reviewer #54.1: a drive changes only with the power off. Once the
    /// machine has touched the card (its firmware may have built its
    /// tables), attach and detach are refused: a /RST keeps the firmware's tables in card RAM (#6) and
    /// leaves the resident OS running, so a disk changed then would be
    /// read and written through the old one's partition table. The page
    /// queues the change and restarts the machine.
    powered: bool,
}

impl ScsiCard {
    /// A card with `rom` (341-0437-A, 16K).
    pub fn new(rom: Vec<u8>) -> Result<ScsiCard, String> {
        if rom.len() != ROM_SIZE {
            return Err(format!("the SCSI card ROM is {ROM_SIZE} bytes, not {}", rom.len()));
        }
        Ok(ScsiCard { rom, ram: vec![0; RAM_SIZE], bank: 0, chip: Ncr5380::new(), images: Default::default(), dack_log: None, seek_log: None, event_log: None, acoustic: Default::default(), volume: DEFAULT_DRIVE_VOLUME, stale_dacks: 0, powered: false })
    }

    /// Attach a hard-disk file (`apm::open`) at SCSI ID `id` (0-6), with
    /// the power off (#54.1).
    pub fn attach(&mut self, id: u8, file: Vec<u8>) -> Result<(), String> {
        self.off()?;
        if id >= HOST_ID {
            return Err(format!("SCSI ID {id} is the card's own; disks take 0-6"));
        }
        let (mut disk, img) = apm::open(file)?;
        // Every disk is a ProDrive 40S mechanism (mailbox #20), spinning.
        let blocks = disk.blocks();
        disk.set_mech(Mech::new(blocks));
        self.chip.attach(Box::new(Target::new(id, disk)))?;
        self.images[id as usize] = Some(img);
        Ok(())
    }

    /// Take the disk at `id` off the bus, with the power off (#54.1; and
    /// not mid-transfer).
    pub fn detach(&mut self, id: u8) -> Result<(), String> {
        self.off()?;
        self.chip.detach(id)?;
        self.images[id as usize] = None;
        Ok(())
    }

    fn off(&self) -> Result<(), String> {
        if self.powered {
            return Err("a hard disk changes only with the power off: restart the machine".into());
        }
        Ok(())
    }

    pub fn ids(&self) -> Vec<u8> {
        self.chip.ids()
    }

    /// The drives' activity lights lit since the last call, a bit per
    /// SCSI ID (scsi::Target: [QPM] §2.4.6).
    pub fn take_leds(&mut self) -> u8 {
        self.chip.take_leds()
    }

    fn disk_mut(&mut self, id: u8) -> Option<&mut Disk> {
        let t = self.chip.target_mut(id)?.as_any_mut()?;
        t.downcast_mut::<Target<Disk>>().map(|t| &mut t.dev)
    }

    /// For Pythia's disk catalog (System::disk_catalog): each attached
    /// disk's ProDOS partitions as `hard disk ID n: <catalog>` lines, and
    /// their library cards, read in place (no image is copied). A disk
    /// with no partition map is read as one volume.
    pub fn catalog(&mut self) -> (Vec<String>, Vec<(String, String)>) {
        let (mut lines, mut cards) = (Vec::new(), Vec::new());
        for id in self.ids() {
            let Some(d) = self.disk_mut(id) else { continue };
            let img = d.image();
            let parts = crate::scsi::apm::partitions(img);
            let vols: Vec<&[u8]> = if parts.is_empty() {
                vec![img]
            } else {
                parts.iter().filter(|p| crate::scsi::apm::rom_takes_as_prodos(&p.kind)).filter_map(|p| {
                    img.get(p.start as usize * 512..(p.start as usize + p.size as usize) * 512)
                }).collect()
            };
            for v in vols {
                let Some(what) = crate::prodos::catalog(v) else { continue };
                lines.push(format!("hard disk ID {id}: {what}"));
                cards.extend(crate::prodos::cards(v));
            }
        }
        (lines, cards)
    }

    /// Whether the guest has changed the disk at `id` since the last save.
    pub fn dirty(&mut self, id: u8) -> bool {
        self.disk_mut(id).is_some_and(|d| d.dirty())
    }

    /// The file for the disk at `id`, in the form it came in; marks it clean.
    pub fn save(&mut self, id: u8) -> Option<Result<Vec<u8>, String>> {
        let img = self.images.get(id as usize)?.clone()?;
        let d = self.disk_mut(id)?;
        let r = img.save(d);
        if r.is_ok() { d.clean(); }
        Some(r)
    }

    /// What every drive's mechanism did since the last call (seeks, head
    /// switches, spin-up), by SCSI ID: U7b's sound reads it.
    pub fn drain_events(&mut self) -> Vec<(u8, crate::scsi::mech::Event)> {
        let mut out = Vec::new();
        for id in self.ids() {
            if let Some(m) = self.disk_mut(id).and_then(|d| d.mech_mut()) {
                out.extend(m.events.drain(..).map(|e| (id, e)));
            }
        }
        out
    }

    /// The drives' sound on or off (on by default): off is volume 0; on
    /// keeps a volume already set, or else the default.
    pub fn set_drive_sound(&mut self, on: bool) {
        if !on {
            self.set_drive_volume(0);
        } else if self.volume == 0 {
            self.set_drive_volume(DEFAULT_DRIVE_VOLUME);
        }
    }

    /// The drives' volume, 0-100% (clamped): amplitude volume/50 of the
    /// tuned level, clicks and spindle alike; 0 is off.
    pub fn set_drive_volume(&mut self, pct: u8) {
        self.volume = pct.min(100);
        self.acoustic.gain = self.volume as f64 / DEFAULT_DRIVE_VOLUME as f64;
    }

    pub fn drive_volume(&self) -> u8 {
        self.volume
    }

    /// Where the drives are heard from (scsi::room; the 40SC on the desk
    /// by default).
    pub fn set_drive_place(&mut self, place: crate::scsi::room::Place) {
        self.acoustic.set_place(place);
    }

    pub fn drive_place(&self) -> crate::scsi::room::Place {
        self.acoustic.place()
    }

    /// Add the drives' sound to `out`, host samples whose first is at
    /// machine tick `t0` (the machine's frame end calls this). The
    /// mechanisms' events are taken either way, so none pile up.
    pub fn mix_sound(&mut self, out: &mut [f32], t0: f64) {
        for (_, e) in self.drain_events() {
            if let (Some(log), crate::scsi::mech::Event::Seek(s)) = (self.seek_log.as_mut(), &e) { log.push(s.cylinders); }
            if let Some(log) = self.event_log.as_mut() { log.push(e); }
            self.acoustic.push(e);
        }
        if self.volume > 0 {
            self.acoustic.render(out, t0);
        } else {
            let mut sink = vec![0.0; out.len()];
            self.acoustic.render(&mut sink, t0);
        }
    }

    /// How many `$C0n8` accesses came with DRQ low (each would have been
    /// held by RDY on the real card; reviewer #40.1).
    pub fn stale_dacks(&self) -> u64 {
        self.stale_dacks
    }

    /// Start (or stop) timestamping the `$C0n8` reads that move a byte.
    pub fn log_dacks(&mut self, on: bool) {
        self.dack_log = on.then(Vec::new);
    }

    /// Start (or stop) logging the seeks' lengths as they're mixed.
    pub fn log_seeks(&mut self, on: bool) {
        self.seek_log = on.then(Vec::new);
    }

    /// The seeks so far, in cylinders.
    pub fn seek_log(&self) -> &[u32] {
        self.seek_log.as_deref().unwrap_or(&[])
    }

    /// Start (or stop) logging the mechanisms' events as they're mixed.
    pub fn log_events(&mut self, on: bool) {
        self.event_log = on.then(Vec::new);
    }

    /// The events so far, each with its own ticks.
    pub fn event_log(&self) -> &[crate::scsi::mech::Event] {
        self.event_log.as_deref().unwrap_or(&[])
    }

    /// The timestamps so far.
    pub fn dack_times(&self) -> &[u64] {
        self.dack_log.as_deref().unwrap_or(&[])
    }

    pub fn chip(&mut self) -> &mut Ncr5380 {
        &mut self.chip
    }
}

impl SlotCard for ScsiCard {
    fn devsel(&mut self, reg: u8, write: Option<u8>, now: u64) -> u8 {
        self.powered = true;
        self.chip.set_time(now);
        match (reg, write) {
            (0..=7, Some(v)) => { self.chip.write(reg, v); 0 }
            (0..=7, None) => self.chip.read(reg),
            (8, Some(v)) => {
                if !self.chip.drq() { self.stale_dacks += 1; }
                self.chip.dack_write(v, false);
                0
            }
            (8, None) => {
                if !self.chip.drq() { self.stale_dacks += 1; }
                if let (true, Some(l)) = (self.chip.drq(), &mut self.dack_log) { l.push(now); }
                self.chip.dack_read(false)
            }
            (9, _) => 1 << HOST_ID,
            (0xA, Some(v)) => { self.bank = v; 0 }
            (0xB, _) => { self.chip.reset(); 0 }
            // [SCH-GG] only D7 is driven. NOT-FROM-SCHEMATIC: D0-D6 float;
            // the ROM tests the sign bit alone.
            (0xE, None) => (self.chip.drq() as u8) << 7,
            _ => 0,
        }
    }

    fn iosel(&mut self, off: u8, _write: Option<u8>, _now: u64) -> u8 {
        self.powered = true;
        self.rom[((self.bank & 0x08) as usize) << 10 | off as usize]
    }

    fn iostrobe(&mut self, off: u16, write: Option<u8>, _now: u64) -> u8 {
        self.powered = true;
        let off = off as usize & 0x7FF;
        if off < 0x400 {
            let a = ((self.bank >> 4) & 7) as usize * 0x400 + off;
            if let Some(v) = write { self.ram[a] = v; }
            self.ram[a]
        } else {
            self.rom[(self.bank & 0x0F) as usize * 0x400 + off - 0x400]
        }
    }

    /// /RST: the bank latch clears and the 5380 resets [SCH-GG]; the RAM,
    /// which holds the firmware's tables, keeps its contents (#6).
    fn reset(&mut self) {
        self.bank = 0;
        self.chip.reset();
    }

    fn debug_state(&self) -> String {
        format!("scsi bank={:02X} drq={} stale_dacks={}", self.bank, self.chip.drq(), self.stale_dacks)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scsi::disk::BLOCK;
    use crate::scsi::ncr5380::{cbs, icr, mode};
    use crate::scsi::Phase;

    /// A ROM whose every byte names its bank and offset: bank << 4 | low
    /// nibble of the offset, so a read shows where it came from.
    fn rom() -> Vec<u8> {
        (0..ROM_SIZE).map(|a| ((a / 0x400) as u8) << 4 | (a & 0x0F) as u8).collect()
    }

    fn card() -> ScsiCard {
        ScsiCard::new(rom()).unwrap()
    }

    #[test]
    fn scsi_card_wants_a_16k_rom() {
        assert!(ScsiCard::new(vec![0; 0x2000]).is_err());
        assert!(ScsiCard::new(vec![0; ROM_SIZE]).is_ok());
    }

    #[test]
    fn scsi_card_cn00_is_bank_0_or_8_by_bit_3() {
        let mut c = card();
        assert_eq!(c.iosel(0x05, None, 0), 0x05);
        c.devsel(0xA, Some(0x03), 0);
        assert_eq!(c.iosel(0x05, None, 0), 0x05, "ROM A10-A12 gated by IOSEL");
        c.devsel(0xA, Some(0x0B), 0);
        assert_eq!(c.iosel(0x05, None, 0), 0x85, "A13 isn't [SCH-GG]");
    }

    #[test]
    fn scsi_card_cc00_is_the_rom_bank_and_c800_the_ram_bank() {
        let mut c = card();
        for b in 0..16u8 {
            c.devsel(0xA, Some(b), 0);
            assert_eq!(c.iostrobe(0x400 + 0x13, None, 0), b << 4 | 3, "ROM bank {b}");
        }
        c.iostrobe(0x400, Some(0xFF), 0);
        assert_eq!(c.iostrobe(0x400, None, 0), 0xF0, "ROM ignores writes");
        for rb in 0..8u8 {
            c.devsel(0xA, Some(rb << 4), 0);
            c.iostrobe(0x031, Some(0x40 + rb), 0);
        }
        for rb in 0..8u8 {
            c.devsel(0xA, Some(rb << 4 | 5), 0);
            assert_eq!(c.iostrobe(0x031, None, 0), 0x40 + rb, "RAM bank {rb}, whatever the ROM bank");
        }
    }

    #[test]
    fn scsi_card_reset_clears_the_bank_and_keeps_the_ram() {
        let mut c = card();
        c.devsel(0xA, Some(0x10), 0);
        c.iostrobe(0x100, Some(0x5A), 0);
        c.devsel(0xA, Some(0x17), 0);
        c.devsel(1, Some(icr::ATN), 0);
        c.reset();
        assert_eq!(c.devsel(1, None, 0), 0, "the 5380 reset");
        assert_eq!(c.iostrobe(0x400, None, 0), 0x00, "ROM bank 0");
        c.devsel(0xA, Some(0x10), 0);
        assert_eq!(c.iostrobe(0x100, None, 0), 0x5A, "#6: RAM survives /RST");
    }

    #[test]
    fn scsi_card_id_switch_reset_and_spare_registers() {
        let mut c = card();
        assert_eq!(c.devsel(9, None, 0), 0x80);
        c.devsel(1, Some(icr::SEL), 0);
        assert_eq!(c.devsel(4, None, 0) & cbs::SEL, cbs::SEL);
        c.devsel(0xB, None, 0);
        assert_eq!(c.devsel(4, None, 0), 0, "$C0nB resets the 5380");
        for r in [0xC, 0xD, 0xF] {
            c.devsel(r, Some(0xFF), 0);
            assert_eq!(c.devsel(r, None, 0), 0);
        }
        assert!(!c.irq(), "[SCH-GG] the 5380's INT isn't wired");
    }

    /// Select `id` and send `cdb`, by PIO, as the ROM does.
    fn command(c: &mut ScsiCard, id: u8, cdb: &[u8]) {
        c.devsel(3, Some(0), 0);
        c.devsel(0, Some(0x80 | 1 << id), 0);
        c.devsel(1, Some(icr::DBUS | icr::SEL), 0);
        assert!(c.devsel(4, None, 0) & cbs::BSY != 0, "ID {id} answers");
        c.devsel(1, Some(0), 0);
        for &b in cdb {
            assert_eq!(c.devsel(4, None, 0) & (cbs::REQ | 0x1C), cbs::REQ | (Phase::Command as u8) << 2);
            c.devsel(3, Some(Phase::Command as u8), 0);
            c.devsel(0, Some(b), 0);
            c.devsel(1, Some(icr::DBUS), 0);
            c.devsel(1, Some(icr::DBUS | icr::ACK), 0);
            c.devsel(1, Some(0), 0);
        }
    }

    fn pio_in(c: &mut ScsiCard) -> u8 {
        pio_in_at(c, 0)
    }

    /// One PIO handshake at time `t`, once REQ is up.
    fn pio_in_at(c: &mut ScsiCard, t: u64) -> u8 {
        assert_eq!(c.devsel(4, None, t) & cbs::REQ, cbs::REQ, "REQ");
        let v = c.devsel(0, None, t);
        c.devsel(1, Some(icr::ACK), t);
        c.devsel(1, Some(0), t);
        v
    }

    /// Poll `$C0nE` a slow cycle at a time until DRQ: the time it came.
    fn wait_drq(c: &mut ScsiCard) -> u64 {
        let mut t = 0;
        while c.devsel(0xE, None, t) & 0x80 == 0 {
            t += crate::timing::TICKS_SLOW;
            assert!(t < crate::timing::TICKS_PER_SECOND, "no DRQ in a second");
        }
        t
    }

    /// Reviewer #54.1: once the machine has touched the card (here, one
    /// `$Cn00` read: the boot scan's first) its disks stay as they are,
    /// across /RST; the one there stays saveable. Before that, a disk can
    /// still come and go (the page attaches its disks one at a time).
    #[test]
    fn scsi_card_disks_change_only_with_the_power_off() {
        let mut c = card();
        let a = crate::prodos::build(&[], "A", 280).unwrap();
        let b = crate::prodos::build(&[], "B", 400).unwrap();
        c.attach(0, a.clone()).unwrap();
        c.reset();
        c.attach(1, b.clone()).unwrap();
        c.detach(1).unwrap();
        c.iosel(0, None, 0);
        assert!(c.attach(1, b.clone()).unwrap_err().contains("power off"));
        assert!(c.detach(0).unwrap_err().contains("power off"));
        c.reset();
        assert!(c.detach(0).is_err(), "a /RST isn't the power off");
        assert_eq!((c.ids(), c.save(0).unwrap().unwrap()), (vec![0], a));
    }

    #[test]
    fn scsi_card_pdma_reads_a_block_through_c0n8_with_drq_on_d7() {
        let mut c = card();
        let mut vol = crate::prodos::build(&[], "PDMA", 280).unwrap();
        vol[5 * BLOCK..6 * BLOCK].iter_mut().enumerate().for_each(|(i, b)| *b = (i * 5) as u8);
        c.attach(0, vol.clone()).unwrap();
        assert!(c.attach(7, vol.clone()).is_err(), "#18: the card's own ID");
        assert!(c.attach(0, vol.clone()).is_err(), "taken");
        // READ(6) of the volume's block 5 (block 8 behind the 3-block map).
        command(&mut c, 0, &[0x08, 0, 0, 8, 1, 0]);
        assert_eq!(c.devsel(0xE, None, 0), 0, "no DMA yet: DRQ low");
        assert_eq!(c.devsel(8, None, 0), 0, "#6: DRQ low moves nothing");
        assert_eq!(c.stale_dacks(), 1, "and it's counted (#40.1)");
        // [ROM bank 1 FN_61] TCR = DATA IN, DMA mode, start initiator receive.
        c.devsel(3, Some(Phase::DataIn as u8), 0);
        c.devsel(0xD, Some(2), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(7, Some(0), 0);
        // The drive seeks and waits for the sector: poll DRQ, as the ROM
        // does, while time passes (a slow cycle a poll).
        let t = wait_drq(&mut c);
        assert!(t > 0, "a timed drive: the first byte isn't there at once");
        let mut got = Vec::new();
        while got.len() < BLOCK {
            assert_eq!(c.devsel(0xE, None, t), 0x80, "byte {}", got.len());
            got.push(c.devsel(8, None, t));
        }
        assert_eq!(&got[..], &vol[5 * BLOCK..6 * BLOCK]);
        assert_eq!(c.devsel(0xE, None, t), 0, "STATUS: phase mismatch, no DRQ");
        c.devsel(2, Some(0), t);
        c.devsel(3, Some(Phase::Status as u8), t);
        assert_eq!(pio_in_at(&mut c, t), 0, "GOOD");
        c.devsel(3, Some(Phase::MsgIn as u8), t);
        assert_eq!(pio_in_at(&mut c, t), 0);
        assert_eq!(c.devsel(4, None, t) & cbs::BSY, 0);
    }

    #[test]
    fn scsi_card_pdma_write_releases_the_last_ack_with_a_spare_dack() {
        // [ROM bank 1 LCE10]: bytes go out through $C0n8 while DRQ is up;
        // past the count it keeps writing $C0n8 while DRQ is up, until the
        // phase changes. That spare DACK releases the last byte's ACK
        // (SP-1051 p25).
        let mut c = card();
        let vol = crate::prodos::build(&[], "PDMA", 280).unwrap();
        c.attach(3, vol.clone()).unwrap();
        command(&mut c, 3, &[0x0A, 0, 0, 3 + 9, 1, 0]);
        c.devsel(3, Some(Phase::DataOut as u8), 0);
        c.devsel(1, Some(icr::DBUS), 0);
        c.devsel(0xD, Some(2), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(5, Some(0), 0);
        for i in 0..BLOCK {
            assert_eq!(c.devsel(0xE, None, 0), 0x80);
            c.devsel(8, Some(i as u8 ^ 0x3C), 0);
        }
        assert!(!c.dirty(3), "the last byte is still on ACK");
        let mut spare = 0;
        while c.devsel(0xE, None, 0) & 0x80 != 0 {
            c.devsel(8, Some(0xEE), 0);
            spare += 1;
        }
        assert_eq!(spare, 1);
        assert_eq!(c.devsel(5, None, 0) & 0x08, 0, "phase mismatch: STATUS");
        c.devsel(2, Some(0), 0);
        c.devsel(1, Some(0), 0);
        assert!(c.dirty(3));
        let saved = c.save(3).unwrap().unwrap();
        assert!(!c.dirty(3));
        let want: Vec<u8> = (0..BLOCK).map(|i| i as u8 ^ 0x3C).collect();
        assert_eq!(&saved[9 * BLOCK..10 * BLOCK], &want[..]);
        assert_eq!(&saved[..9 * BLOCK], &vol[..9 * BLOCK]);
        assert!(c.detach(3).is_err(), "never while running (#54.1), mid-command least of all");
        c.devsel(3, Some(Phase::Status as u8), 0);
        assert_eq!(c.devsel(4, None, 0) & cbs::REQ, 0, "STATUS waits for the media write");
        let t = crate::timing::TICKS_PER_SECOND;
        assert_eq!(pio_in_at(&mut c, t), 0, "GOOD");
        c.devsel(3, Some(Phase::MsgIn as u8), t);
        pio_in_at(&mut c, t);
        assert!(c.detach(3).unwrap_err().contains("power off"), "#54.1 (the BSY refusal: ncr5380's own pin)");
    }

    #[test]
    fn scsi_card_reports_the_mechanisms_seeks() {
        let mut c = card();
        c.attach(2, crate::prodos::build(&[], "SEEK", 1600).unwrap()).unwrap();
        // Block 3 + 300: past the first cylinder's 105 blocks.
        command(&mut c, 2, &[0x08, 0, (303u32 >> 8) as u8, 303u32 as u8, 1, 0]);
        c.devsel(3, Some(Phase::DataIn as u8), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(7, Some(0), 0);
        wait_drq(&mut c);
        let ev = c.drain_events();
        assert!(ev.iter().any(|(id, e)| *id == 2 && matches!(e, crate::scsi::mech::Event::Seek(s) if s.cylinders == 2)), "{ev:?}");
        assert!(c.drain_events().is_empty(), "drained");
    }

    /// The drives' volume, 0-100%: 50 (the default) is the level the
    /// sound was tuned at, 100 twice its amplitude, 0 silence.
    #[test]
    fn scsi_card_drive_volume_scales_the_drives_sound() {
        let rms = |pct: Option<u8>| {
            let mut c = card();
            // The bare drive: the level it was tuned at (the places are
            // loudness-matched to it, scsi::acoustic).
            c.set_drive_place(crate::scsi::room::Place::Bare);
            if let Some(p) = pct { c.set_drive_volume(p); }
            let mut out = vec![0.0f32; 24_000];
            c.mix_sound(&mut out, 0.0);
            (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt()
        };
        let idle = crate::scsi::acoustic::IDLE_RMS;
        assert!((rms(None) - idle).abs() < 0.15 * idle, "default: the tuned level");
        assert!((rms(Some(50)) - rms(None)).abs() < 1e-9, "50% is the default");
        assert!((rms(Some(100)) / rms(Some(50)) - 2.0).abs() < 1e-3);
        assert!((rms(Some(25)) / rms(Some(50)) - 0.5).abs() < 1e-3);
        assert_eq!(rms(Some(0)), 0.0, "0% is off");
        assert_eq!(card().drive_volume(), DEFAULT_DRIVE_VOLUME);
        let mut c = card();
        c.set_drive_volume(150);
        assert_eq!(c.drive_volume(), 100, "clamped");
    }

    /// Where the drives are heard from (scsi::room): the 40SC under the
    /// desk by default.
    #[test]
    fn scsi_card_drive_place_defaults_to_under_the_desk_and_can_change() {
        use crate::scsi::room::Place;
        let mut c = card();
        assert_eq!(c.drive_place(), Place::UnderDesk);
        c.set_drive_place(Place::Bare);
        assert_eq!(c.drive_place(), Place::Bare);
        let mut out = vec![0.0f32; 24_000];
        c.mix_sound(&mut out, 0.0);
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let idle = crate::scsi::acoustic::IDLE_RMS;
        assert!((rms - idle).abs() < 0.15 * idle, "{rms}");
    }

    /// A headless run's view of the mechanism (the seek demo's check):
    /// while asked, the seeks' lengths in cylinders, as the frame end's
    /// mix takes them, sound on or off.
    #[test]
    fn scsi_card_logs_the_seeks_it_mixes_while_asked() {
        let mut c = card();
        c.attach(2, crate::prodos::build(&[], "SEEK", 1600).unwrap()).unwrap();
        c.set_drive_volume(0);
        c.log_seeks(true);
        command(&mut c, 2, &[0x08, 0, (303u32 >> 8) as u8, 303u32 as u8, 1, 0]);
        c.devsel(3, Some(Phase::DataIn as u8), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(7, Some(0), 0);
        wait_drq(&mut c);
        c.mix_sound(&mut [0.0; 16], 0.0);
        assert_eq!(c.seek_log().first(), Some(&2), "{:?} (then the prefetch's own)", c.seek_log());
        c.log_seeks(false);
        assert!(c.seek_log().is_empty());
    }

    /// The drive-sound renderer's view (examples/drivesound): while asked,
    /// every mechanism event the mix takes, with its own ticks, so the
    /// sound can be rendered again offline, sound on or off.
    #[test]
    fn scsi_card_logs_the_events_it_mixes_while_asked() {
        let mut c = card();
        c.attach(2, crate::prodos::build(&[], "SEEK", 1600).unwrap()).unwrap();
        c.set_drive_volume(0);
        c.log_events(true);
        command(&mut c, 2, &[0x08, 0, (303u32 >> 8) as u8, 303u32 as u8, 1, 0]);
        c.devsel(3, Some(Phase::DataIn as u8), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(7, Some(0), 0);
        wait_drq(&mut c);
        c.mix_sound(&mut [0.0; 16], 0.0);
        assert!(matches!(c.event_log().first(), Some(crate::scsi::mech::Event::Seek(s)) if s.cylinders == 2), "{:?}", c.event_log());
        c.log_events(false);
        assert!(c.event_log().is_empty());
    }

    /// [QPM] §2.4.6 p.2-8: the ProDrive's faceplate LED "illuminates
    /// when the drive is executing a command. It lights at the beginning
    /// of a command and does not go off until the command is completed or
    /// aborted." Each frame takes whether it was lit at any time since.
    #[test]
    fn scsi_card_the_drive_light_is_lit_while_a_command_runs() {
        let mut c = card();
        let vol = crate::prodos::build(&[], "LED", 280).unwrap();
        c.attach(2, vol).unwrap();
        assert_eq!(c.take_leds(), 0, "dark");
        // READ(6) of one block: the mechanism has to seek first.
        command(&mut c, 2, &[0x08, 0, 0, 200, 1, 0]);
        assert_eq!(c.take_leds(), 1 << 2, "lit from the command");
        c.devsel(3, Some(Phase::DataIn as u8), 0);
        c.devsel(0xD, Some(2), 0);
        c.devsel(2, Some(mode::DMA), 0);
        c.devsel(7, Some(0), 0);
        let t = wait_drq(&mut c);
        assert_eq!(c.take_leds(), 1 << 2, "still lit while the drive works");
        for _ in 0..BLOCK { c.devsel(8, None, t); }
        c.devsel(2, Some(0), t);
        c.devsel(3, Some(Phase::Status as u8), t);
        pio_in_at(&mut c, t);
        assert_eq!(c.take_leds(), 1 << 2, "STATUS: not done yet");
        c.devsel(3, Some(Phase::MsgIn as u8), t);
        pio_in_at(&mut c, t);
        assert_eq!(c.take_leds(), 1 << 2, "done this frame: it was lit");
        assert_eq!(c.take_leds(), 0, "and out after");
        // A short command lights it within one frame.
        command(&mut c, 2, &[0x00, 0, 0, 0, 0, 0]);
        c.devsel(3, Some(Phase::Status as u8), t);
        pio_in_at(&mut c, t);
        c.devsel(3, Some(Phase::MsgIn as u8), t);
        pio_in_at(&mut c, t);
        assert_eq!(c.take_leds(), 1 << 2, "a flicker");
        assert_eq!(c.take_leds(), 0);
    }
}

//! The ZipGS family (ZipChipGS 1500, Plus 1525, ZipGSX 1600): a 65816, a
//! cache and an ASIC, no ROM (docs/research/accelerators.md §2). Every
//! rule is from the register sheet ("ZipChip GS Special Registers", Zip
//! Technology 12 Oct 1990, FAQ Q10), the ZipGS Instruction Manual v1.04, or
//! the FAQ, tagged [DOC]; what no source gives is [INF] and
//! NOT-FROM-SCHEMATIC.

use super::{Access, Accelerator, BusState, Clock, Kind, Spend};
use crate::mem::Target;
use crate::timing::TICKS_PER_SECOND;

/// Power-up defaults from the ZipGSX's DIP switches (Instruction Manual
/// v1.04 pp. 3-4; the socket-only models have the same defaults [DOC]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dips {
    /// SW1/1: Cxxx/Dxxx (language card) cache disable. Default off.
    pub lc_cache_disable: bool,
    /// SW1/2: joystick (paddle) delay. Default on.
    pub paddle: bool,
    /// SW1/3: AppleTalk ("external") delay. Default off.
    pub external: bool,
    /// SW1/4: counter delay. Default on ("allows test 05 to pass").
    pub counter: bool,
    /// SW1/5: CPS follow. Default on.
    pub cps_follow: bool,
    /// SW1/6: power up disabled. Default off.
    pub disabled: bool,
    /// SW2/1-7 as $C05C bits 7-1 (slot 7..1 delay). Default: slots 2 and 6.
    pub slots: u8,
    /// SW2/8: speaker delay ($C05C bit 0). Default on.
    pub speaker: bool,
}

impl Default for Dips {
    fn default() -> Self {
        Dips { lc_cache_disable: false, paddle: true, external: false, counter: true, cps_follow: true, disabled: false, slots: 1 << 2 | 1 << 6, speaker: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZipConfig {
    /// CPU clock (oscillator / 4) [DOC, FAQ Q14].
    pub hz: u64,
    /// Cache size as sold: 8, 16, 32 or 64 KB, half tag, half data [DOC].
    pub cache_kb: u32,
    /// The DMA kit or a slot card is present ($C059 bit 1).
    pub dma: bool,
    pub dips: Dips,
    /// [INF] posted-write buffer depth: "the assumed single-entry write
    /// buffer of the ZipGS" (iigs-doom README: emulator-adjacent, not a
    /// primary source).
    pub write_buffer: usize,
}

impl ZipConfig {
    pub fn new(hz: u64, cache_kb: u32) -> Self {
        assert!(matches!(cache_kb, 8 | 16 | 32 | 64), "ZipGS caches are 8, 16, 32 or 64 KB");
        ZipConfig { hz, cache_kb, dma: false, dips: Dips::default(), write_buffer: 1 }
    }
}

/// $C059 bits 7-3 [DOC, register sheet].
mod c059 {
    pub const LC_CACHE_DISABLE: u8 = 0x80;
    pub const PADDLE: u8 = 0x40;
    pub const EXTERNAL: u8 = 0x20;
    pub const COUNTER: u8 = 0x10;
    pub const CPS_FOLLOW: u8 = 0x08;
    pub const WARM: u8 = 0x04;
    pub const DMA: u8 = 0x02;
    pub const GS: u8 = 0x01;
}

pub struct Zip {
    cfg: ZipConfig,
    clock: Clock,
    /// $C059 bits 7-3.
    options: u8,
    /// $C05C: slot 7..1 delay enables, bit 0 speaker.
    slot_delays: u8,
    /// $C05B bit 4.
    disabled: bool,
    unlocked: bool,
    /// $5x writes to $C05A in a row while locked.
    unlock_count: u8,
    /// The last reset was warm ($C059 bit 2).
    warm: bool,
    /// $C058 was written: the next reset is cold.
    force_cold: bool,
    /// Built and not reset yet: the next reset is the power-on one.
    fresh: bool,
    /// A delay runs until this tick.
    delay_until: u64,
    /// $C05E/$C05F: the last tag written; $C05B bit 6.
    last_tag: u8,
    tag_updated: bool,
    /// The bank of the previous cycle, for $C05D.
    bank: u8,
}

impl Zip {
    pub fn new(cfg: ZipConfig) -> Self {
        let mut z = Zip { cfg, clock: Clock::new(cfg.hz), options: 0, slot_delays: 0, disabled: false, unlocked: false, unlock_count: 0,
                          warm: false, force_cold: false, fresh: true, delay_until: 0, last_tag: 0, tag_updated: false, bank: 0 };
        z.power_up();
        z
    }

    pub fn config(&self) -> &ZipConfig { &self.cfg }

    /// DIP defaults, as at power on or a reset after $C058.
    fn power_up(&mut self) {
        let d = self.cfg.dips;
        let bit = |b: bool, m: u8| if b { m } else { 0 };
        self.options = bit(d.lc_cache_disable, c059::LC_CACHE_DISABLE) | bit(d.paddle, c059::PADDLE) | bit(d.external, c059::EXTERNAL)
            | bit(d.counter, c059::COUNTER) | bit(d.cps_follow, c059::CPS_FOLLOW);
        self.slot_delays = (d.slots & 0xFE) | d.speaker as u8;
        self.disabled = d.disabled;
        self.clock.set_step(0, 0);
        self.warm = false;
        self.force_cold = false;
    }

    /// Start (or extend) a delay of `ticks` at `now`.
    pub fn start_delay(&mut self, now: u64, ticks: u64) {
        self.delay_until = self.delay_until.max(now + ticks);
    }

    /// A delay is running at `now` ($C05B bit 3).
    pub fn delaying(&self, now: u64) -> bool { now < self.delay_until }

    fn c059(&self) -> u8 {
        self.options | if self.warm { c059::WARM } else { 0 } | if self.cfg.dma { c059::DMA } else { 0 } | c059::GS
    }

    fn c05b(&self, now: u64) -> u8 {
        // [INF] the "1 ms-period clock": a square wave of period 1 ms on
        // the motherboard's time; the sheet doesn't say what it's
        // synchronized to.
        let ms = (now * 2000 / TICKS_PER_SECOND) & 1;
        let size = match self.cfg.cache_kb { 8 => 0, 16 => 1, 32 => 2, _ => 3 };
        (ms as u8) << 7 | (self.tag_updated as u8) << 6 | (self.disabled as u8) << 4 | (self.delaying(now) as u8) << 3 | size
    }

    /// Writes to $C05A, locked or not: the unlock count, lock, disable.
    fn c05a_write(&mut self, v: u8) {
        match v & 0xF0 {
            0x50 => {
                if !self.unlocked {
                    self.unlock_count += 1;
                    if self.unlock_count >= 4 { self.unlocked = true; self.unlock_count = 0; }
                }
            }
            0xA0 => { self.unlocked = false; self.unlock_count = 0; }
            _ => {
                // [INF] locked, any other value starts the count again; the
                // sheet doesn't say.
                self.unlock_count = 0;
                if self.unlocked { self.disabled = true; }
            }
        }
    }
}

impl Accelerator for Zip {
    fn cycle(&mut self, a: Access, _bus: &BusState) -> Spend {
        if a.kind != Kind::Idle { self.bank = (a.addr >> 16) as u8; }
        Spend::Transparent
    }

    fn resync(&mut self, now: u64) -> u64 { self.clock.resync(now) }

    fn read(&mut self, _addr: u32, t: &Target, _kind: Kind, now: u64) -> Option<u8> {
        let Target::Io(a @ 0xC058..=0xC05F) = *t else { return None };
        if !self.unlocked { return None; }
        Some(match a {
            0xC059 => self.c059(),
            0xC05A => self.clock.step() << 4 | 0x0F,
            0xC05B => self.c05b(now),
            0xC05C => self.slot_delays,
            0xC05D => self.bank,
            0xC05E => self.last_tag,
            0xC05F => { self.tag_updated = false; self.last_tag }
            // [INF] $C058 reads are a no-op on the sheet: the value isn't given.
            _ => 0,
        })
    }

    fn write(&mut self, _addr: u32, t: &Target, v: u8, now: u64) -> bool {
        let Target::Io(a @ 0xC058..=0xC05F) = *t else { return false };
        // [DOC] Any write to $C058-$C05F, locked or not, ends a delay.
        self.delay_until = 0;
        let was_unlocked = self.unlocked;
        if a == 0xC05A { self.c05a_write(v); }
        if !was_unlocked { return false; }
        match a {
            0xC058 => self.force_cold = true,
            0xC059 => self.options = v & 0xF8,
            0xC05B => self.disabled = false,
            0xC05C => self.slot_delays = v,
            0xC05D => self.clock.set_step(v >> 4, now),
            _ => {}
        }
        true
    }

    fn reset(&mut self, cold: bool) {
        if cold || self.force_cold || self.fresh {
            self.fresh = false;
            self.power_up();
        } else {
            self.warm = true;
        }
        // [INF] A reset locks the registers and ends a delay.
        self.unlocked = false;
        self.unlock_count = 0;
        self.delay_until = 0;
    }

    fn describe(&self) -> String {
        format!("ZipGS {} MHz {}K", self.cfg.hz / 1_000_000, self.cfg.cache_kb)
    }

    fn as_any(&mut self) -> &mut dyn std::any::Any { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::system::System;

    fn sys_with(cfg: ZipConfig) -> System {
        let mut s = System::new(vec![0; 0x2_0000], 2);
        s.reset();
        s.accel = Some(Box::new(Zip::new(cfg)));
        s.reset(); // power on, as Machine does after fitting the card
        s
    }

    fn zip() -> System { sys_with(ZipConfig::new(8_000_000, 8)) }

    fn unlock(s: &mut System) {
        for _ in 0..4 { s.write(0x00_C05A, 0x5A); }
    }

    #[test]
    fn zip_registers_answer_only_after_four_5x_writes() {
        let mut s = zip();
        s.write(0x00_C05E, 0); // locked: AN3 low turns DHIRES on
        assert!(s.video.dhires);
        s.write(0x00_C05F, 0);
        for _ in 0..3 { s.write(0x00_C05A, 0x50); }
        s.read(0x00_C05E); // three isn't enough: the read still reaches AN3
        assert!(s.video.dhires);
        s.read(0x00_C05F);
        s.write(0x00_C05A, 0x5F);
        // Unlocked: $C05A's low nibble reads $F, speed 100% in the high one.
        assert_eq!(s.read(0x00_C05A), 0x0F);
        s.read(0x00_C05E);
        s.write(0x00_C05E, 0);
        assert!(!s.video.dhires, "unlocked: the annunciators don't see $C05E");
    }

    #[test]
    fn zip_another_value_mid_sequence_starts_the_count_again() {
        let mut s = zip();
        for _ in 0..3 { s.write(0x00_C05A, 0x50); }
        s.write(0x00_C05A, 0x00); // [INF] any other value resets the count
        s.write(0x00_C05A, 0x50);
        s.read(0x00_C05E);
        assert!(s.video.dhires, "still locked after 1 more");
        for _ in 0..3 { s.write(0x00_C05A, 0x50); }
        s.read(0x00_C05F);
        assert!(s.video.dhires, "unlocked after 4 in a row: $C05F didn't reach AN3");
    }

    #[test]
    fn zip_lock_gives_the_range_back_to_the_annunciators() {
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C05A, 0xA0);
        s.read(0x00_C05E);
        assert!(s.video.dhires, "a read of $C05E reaches AN3");
        s.read(0x00_C05F);
        assert!(!s.video.dhires);
        s.write(0x00_C05E, 0);
        assert!(s.video.dhires, "and a write");
    }

    #[test]
    fn zip_c059_reads_the_dips_and_the_fixed_bits() {
        // Manual v1.04 pp. 3-4 defaults: C/D cache on (b7 = 0), paddle
        // delay on (b6), AppleTalk delay off (b5 = 0), counter delay on
        // (b4), CPS follow on (b3). b0 = 1 (GS); b1 = DMA hardware present.
        let mut s = zip();
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059), 0b0101_1001);
        let mut s = sys_with(ZipConfig { dma: true, ..ZipConfig::new(8_000_000, 8) });
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059), 0b0101_1011);
        // Bits 7-3 are R/W; 2-0 are read-only.
        s.write(0x00_C059, 0xFF);
        assert_eq!(s.read(0x00_C059), 0b1111_1011);
        s.write(0x00_C059, 0x00);
        assert_eq!(s.read(0x00_C059), 0b0000_0011);
    }

    #[test]
    fn zip_c05b_cache_size_bits() {
        for (kb, bits) in [(8, 0), (16, 1), (32, 2), (64, 3)] {
            let mut s = sys_with(ZipConfig::new(8_000_000, kb));
            unlock(&mut s);
            assert_eq!(s.read(0x00_C05B) & 0x03, bits, "{kb}K");
            assert_eq!(s.read(0x00_C05B) & 0x18, 0, "{kb}K: enabled, no delay");
        }
    }

    #[test]
    fn zip_c05d_sets_the_speed_c05a_reads_it() {
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C05D, 0x70);
        assert_eq!(s.read(0x00_C05A), 0x7F);
        s.write(0x00_C05D, 0xF3);
        assert_eq!(s.read(0x00_C05A), 0xFF, "the low nibble is ignored");
    }

    #[test]
    fn zip_c05d_reads_the_current_bank() {
        // [INF] the bank of the cycle before the read: for LDA $C05D,
        // the operand fetch from the program bank.
        let mut s = zip();
        unlock(&mut s);
        s.read(0x05_1234);
        assert_eq!(s.read(0x00_C05D), 0x05);
    }

    #[test]
    fn zip_c05a_other_disables_c05b_enables() {
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C05A, 0x00);
        assert_eq!(s.read(0x00_C05B) & 0x10, 0x10, "board disabled");
        s.write(0x00_C05B, 0x00);
        assert_eq!(s.read(0x00_C05B) & 0x10, 0, "enabled at the current speed");
        // The FAQ's "off" sequence: unlock, STZ $C05A, lock.
        s.write(0x00_C05A, 0x00);
        s.write(0x00_C05A, 0xA0);
        unlock(&mut s);
        assert_eq!(s.read(0x00_C05B) & 0x10, 0x10, "disabled survives lock/unlock");
    }

    #[test]
    fn zip_any_write_in_the_range_ends_a_delay_locked_or_not() {
        let mut s = zip();
        unlock(&mut s);
        let t = s.ticks;
        zip_of(&mut s).start_delay(t, 10_000);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0x08, "delay in effect; a read doesn't end it");
        s.write(0x00_C05C, 0x00);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0, "an unlocked write ends it");
        s.write(0x00_C05A, 0xA0); // lock
        let t = s.ticks;
        zip_of(&mut s).start_delay(t, 10_000);
        s.write(0x00_C05E, 0); // locked: AN3 sees it, and the delay ends
        assert!(s.video.dhires);
        let t = s.ticks;
        assert!(!zip_of(&mut s).delaying(t));
    }

    #[test]
    fn zip_c058_forces_the_next_reset_cold() {
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C059, 0x00);
        s.write(0x00_C05D, 0x80);
        s.reset(); // warm: state kept, b2 set; the reset locks [INF]
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059), 0b0000_0101);
        assert_eq!(s.read(0x00_C05A), 0x8F);
        s.write(0x00_C058, 0x00);
        s.reset(); // cold: DIP defaults, b2 clear
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059), 0b0101_1001);
        assert_eq!(s.read(0x00_C05A), 0x0F);
    }

    #[test]
    fn zip_the_first_reset_after_power_on_is_cold() {
        // A machine plugs the card in and then resets (Machine::reset):
        // that is the power-on reset, so $C059 bit 2 reads 0.
        let mut s = System::new(vec![0; 0x2_0000], 2);
        s.accel = Some(Box::new(Zip::new(ZipConfig::new(8_000_000, 8))));
        s.reset();
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059) & 0x04, 0);
        s.reset();
        unlock(&mut s);
        assert_eq!(s.read(0x00_C059) & 0x04, 0x04, "the next one is warm");
    }

    fn zip_of(s: &mut System) -> &mut Zip {
        let a: &mut dyn std::any::Any = s.accel.as_mut().unwrap().as_any();
        a.downcast_mut::<Zip>().unwrap()
    }
}

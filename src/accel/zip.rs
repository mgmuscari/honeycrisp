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

impl Dips {
    /// One switch by name (#36, U8): `nolc`, `nopaddle`, `ext`/`noext`,
    /// `nocounter`, `nocps`, `slotN`/`noslotN` (N 1-7), `nospeaker`, and
    /// each one's opposite (`lc`, `paddle`, `counter`, `cps`, `speaker`).
    pub fn set(&mut self, name: &str) -> Result<(), String> {
        let (on, bare) = match name.strip_prefix("no") { Some(b) => (false, b), None => (true, name) };
        self.put(bare, on).map_err(|_| format!("unknown ZipGS switch {name} (nolc nopaddle ext nocounter nocps noslotN slotN nospeaker)"))
    }

    /// A switch by its bare name (`catalog::SWITCHES`): on or off, None if
    /// there's no such switch.
    pub fn get(&self, bare: &str) -> Option<bool> {
        Some(match bare {
            "lc" => !self.lc_cache_disable,
            "paddle" => self.paddle,
            "ext" => self.external,
            "counter" => self.counter,
            "cps" => self.cps_follow,
            "speaker" => self.speaker,
            _ => return Self::slot(bare).map(|n| self.slots & 1 << n != 0),
        })
    }

    /// Set a switch by its bare name; Err(()) if there's no such switch.
    pub fn put(&mut self, bare: &str, on: bool) -> Result<(), ()> {
        match bare {
            "lc" => self.lc_cache_disable = !on,
            "paddle" => self.paddle = on,
            "ext" => self.external = on,
            "counter" => self.counter = on,
            "cps" => self.cps_follow = on,
            "speaker" => self.speaker = on,
            _ => {
                let n = Self::slot(bare).ok_or(())?;
                if on { self.slots |= 1 << n } else { self.slots &= !(1 << n) }
            }
        }
        Ok(())
    }

    fn slot(bare: &str) -> Option<u8> {
        bare.strip_prefix("slot").and_then(|n| n.parse().ok()).filter(|n| (1..=7).contains(n))
    }

    /// The switches set differently from the manual's defaults, by name, in
    /// $C059/$C05C bit order: for the status line.
    pub fn names(&self) -> Vec<String> {
        let d = Dips::default();
        let mut out = Vec::new();
        let mut flag = |cur: bool, def: bool, name: &str| if cur != def { out.push(if cur { name.to_string() } else { format!("no{name}") }) };
        flag(!self.lc_cache_disable, !d.lc_cache_disable, "lc");
        flag(self.paddle, d.paddle, "paddle");
        flag(self.external, d.external, "ext");
        flag(self.counter, d.counter, "counter");
        flag(self.cps_follow, d.cps_follow, "cps");
        for n in 1..=7 { flag(self.slots & 1 << n != 0, d.slots & 1 << n != 0, &format!("slot{n}")); }
        flag(self.speaker, d.speaker, "speaker");
        out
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
    /// The 1500's 1501 DMA kit is fitted (the status line says `dma`).
    pub dma_kit: bool,
    /// The model, for the status line (`catalog::Model::label`).
    pub label: &'static str,
    pub dips: Dips,
    /// [INF] posted-write buffer depth; 0 = every write waits for its FPI
    /// cycle. Default 0: FAQ Q18's period BenchMark times match synchronous
    /// writes (5 of 6 within 3.5% at 14 and 16 MHz); the iigs-doom README's
    /// single-entry buffer (emulator-adjacent, not a primary source) runs
    /// 8-26% fast (mailbox #22, #24).
    pub write_buffer: usize,
}

impl ZipConfig {
    pub fn new(hz: u64, cache_kb: u32) -> Self {
        assert!(matches!(cache_kb, 8 | 16 | 32 | 64), "ZipGS caches are 8, 16, 32 or 64 KB");
        ZipConfig { hz, cache_kb, dma: false, dma_kit: false, label: "ZipGS", dips: Dips::default(), write_buffer: 0 }
    }
}

/// [DOC] Paddle, counter, speaker and external delays: 5 ms (register
/// sheet; FAQ Q2, Whitesel).
pub const DELAY: u64 = TICKS_PER_SECOND * 5 / 1000;
/// [DOC] Slot delays: "all slots 52-54 ms" (register sheet); the middle.
pub const SLOT_DELAY: u64 = TICKS_PER_SECOND * 53 / 1000;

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
    /// $C05E read: the next write fills a trash tag [DOC].
    trash_next: bool,
    /// The card answered this cycle's register access itself (`read` or
    /// `write` took it): the cycle is the card's.
    answered: bool,
    /// The tag RAM: per line, the stored tag + 1 (0 = empty). Tags only:
    /// data always comes from the motherboard's storage (#3, #7).
    tags: Vec<u32>,
}

impl Zip {
    pub fn new(cfg: ZipConfig) -> Self {
        let mut z = Zip { cfg, clock: Clock::new(cfg.hz), options: 0, slot_delays: 0, disabled: false, unlocked: false, unlock_count: 0,
                          warm: false, force_cold: false, fresh: true, delay_until: 0, last_tag: 0, tag_updated: false, bank: 0,
                          trash_next: false, answered: false, tags: vec![0; cfg.cache_kb as usize * 1024 / 2] };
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

impl Zip {
    /// The cache key for a cycle, if it is cacheable.
    ///
    /// NOT-FROM-SCHEMATIC [INF]: direct mapped, one-byte lines, unified, on
    /// the FPI's decode (`Target`), not the CPU's address: the real card
    /// sees only the pins and must track bank, language-card and aux
    /// switching itself; this assumes it does so perfectly.
    fn key(&self, a: &Access) -> Option<u32> {
        let k = match a.target {
            Target::Fast(o) => o,
            Target::Slow(o) => 1 << 24 | o,
            Target::Rom(o) => 2 << 24 | o,
            Target::Io(_) | Target::Slot(..) | Target::None => return None,
        };
        // [DOC] SW1/1 "Cxxx/Dxxx cache disable" (manual p. 3).
        if self.options & c059::LC_CACHE_DISABLE != 0 && (0xC000..0xE000).contains(&(a.addr & 0xFFFF)) { return None; }
        Some(k)
    }

    fn line(&self, k: u32) -> (usize, u32) {
        let n = self.tags.len() as u32;
        ((k % n) as usize, k / n + 1)
    }

    fn hit(&self, k: u32) -> bool {
        let (i, t) = self.line(k);
        self.tags[i] == t
    }

    fn fill(&mut self, k: u32, write: bool) {
        let (i, t) = self.line(k);
        if write {
            self.last_tag = (t - 1) as u8;
            self.tag_updated = true;
            if std::mem::take(&mut self.trash_next) { self.tags[i] = 0; return; }
        }
        self.tags[i] = t;
    }

    /// The addresses that start a delay (whether or not the cache is on).
    fn watch(&mut self, a: &Access, now: u64) {
        let lo = (a.addr & 0xFFFF) as u16;
        let io_bank = matches!(a.addr >> 16, 0x00 | 0x01 | 0xE0 | 0xE1);
        let on = |m: u8| self.options & m != 0;
        let len = match (a.kind, a.target) {
            (Kind::Vector, _) if on(c059::EXTERNAL) && matches!(lo, 0xFFFE | 0xFFEE) => DELAY,
            (Kind::Read | Kind::Write, Target::Io(io)) => match io {
                0xC070 | 0xC020 if on(c059::PADDLE) => DELAY,
                0xC02E | 0xC07E if on(c059::COUNTER) => DELAY,
                0xC030 if self.slot_delays & 1 != 0 => DELAY,
                0xC090..=0xC0FF if self.slot_delays & 1 << ((io >> 4) & 7) != 0 => SLOT_DELAY,
                _ => return,
            },
            // [INF] a slot's $Cn00 page, whichever ROM answers it.
            (Kind::Read | Kind::Write, Target::Slot(..) | Target::Rom(_)) if io_bank && (0xC100..0xC800).contains(&lo)
                && self.slot_delays & 1 << (lo >> 8 & 7) != 0 => SLOT_DELAY,
            _ => return,
        };
        self.start_delay(now, len);
    }
}

impl Accelerator for Zip {
    fn cycle(&mut self, a: Access, bus: &BusState) -> Spend {
        let now = bus.now;
        if a.kind != Kind::Idle { self.bank = (a.addr >> 16) as u8; }
        self.watch(&a, now);
        let answered = std::mem::take(&mut self.answered);
        // Off the clock: disabled, following the system's slow speed (CPS
        // follow, `!fast_mode`), or in a delay ("board disabled": uncached,
        // at bus speed [DOC, Whitesel; INF: the CPU runs on the
        // motherboard's clock]; #32: the alternative, a delay that stops
        // only cache reads, failed self-test 05 at 16 MHz). The CPU runs
        // on the motherboard's clock, so even a register the card answers
        // is a stock cycle (#30).
        if self.disabled || (self.options & c059::CPS_FOLLOW != 0 && !bus.fpi_fast) || self.delaying(now) {
            return Spend::Transparent;
        }
        // [INF] Unlocked and on its clock, the Zip answers its own
        // registers inside the card: no motherboard cycle. Its utility's
        // speed loop (ZIPGS.SYS16) reads 8.20 MHz for an 8 MHz card this
        // way, 5.41 with a 1 MHz cycle per access.
        if answered { return Spend::Card { until: self.clock.cycle(now) }; }
        match a.kind {
            Kind::Idle => Spend::Card { until: self.clock.cycle(now) },
            Kind::Read | Kind::Vector => match self.key(&a) {
                Some(k) if self.hit(k) => Spend::Card { until: self.clock.cycle(now) },
                Some(k) => { self.fill(k, false); Spend::Motherboard { slow: a.slow } }
                None => Spend::Motherboard { slow: a.slow },
            },
            Kind::Write => {
                if let Some(k) = self.key(&a) { self.fill(k, true); }
                match a.target {
                    // [INF] posted writes: RAM only (#4); a full buffer
                    // waits for its oldest entry.
                    Target::Fast(_) | Target::Slow(_) | Target::Rom(_) | Target::None if self.cfg.write_buffer > 0 => {
                        let start = if bus.posted >= self.cfg.write_buffer { bus.oldest_posted } else { now };
                        Spend::Posted { slow: a.slow, until: self.clock.cycle(start) }
                    }
                    _ => Spend::Motherboard { slow: a.slow },
                }
            }
        }
    }

    fn resync(&mut self, now: u64) -> u64 { self.clock.resync(now) }

    fn read(&mut self, _addr: u32, t: &Target, _kind: Kind, now: u64) -> Option<u8> {
        let Target::Io(a @ 0xC058..=0xC05F) = *t else { return None };
        if !self.unlocked { return None; }
        self.answered = true;
        Some(match a {
            0xC059 => self.c059(),
            0xC05A => self.clock.step() << 4 | 0x0F,
            0xC05B => self.c05b(now),
            0xC05C => self.slot_delays,
            0xC05D => self.bank,
            0xC05E => { self.trash_next = true; self.last_tag }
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
        self.answered = true;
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
        let mut s = format!("{} {} MHz {}K", self.cfg.label, self.cfg.hz / 1_000_000, self.cfg.cache_kb);
        if self.cfg.dma_kit { s.push_str(" dma"); }
        for n in self.cfg.dips.names() { s.push(' '); s.push_str(&n); }
        s
    }

    fn as_any(&mut self) -> &mut dyn std::any::Any { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::system::System;
    use crate::timing::TICKS_PER_SECOND;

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
    fn zip_its_own_registers_answer_on_the_card_clock() {
        // [INF] Unlocked, the Zip answers $C058-$C05F inside the card: no
        // motherboard cycle (the annunciators don't see them). Its own
        // utility's speed loop reads $C05A/$C05B: with a 1 MHz cycle each,
        // it showed 5.41 MHz for an 8 MHz card; on the card clock, 8.20.
        let mut s = zip();
        unlock(&mut s);
        s.read(0x00_0300);
        let c = cost(&mut s, |s| { s.read(0x00_C05B); });
        assert!(c <= 2, "a register read is one card cycle: {c}");
        let c = cost(&mut s, |s| s.write(0x00_C05C, 0x45));
        assert!(c <= 2, "and a register write: {c}");
        // Locked, the same addresses are the motherboard's annunciators.
        s.write(0x00_C05A, 0xA0);
        let c = cost(&mut s, |s| { s.read(0x00_C05B); });
        assert!(c >= crate::system::TICKS_SLOW, "locked: a 1 MHz I/O cycle: {c}");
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

    // ---- U4: the cache, posted writes, slowdowns ----

    /// Ticks `f` took.
    fn cost(s: &mut System, f: impl FnOnce(&mut System)) -> u64 {
        let t = s.ticks;
        f(s);
        s.ticks - t
    }

    /// 8 MHz: one card cycle is 1.79 ticks.
    const CARD8: f64 = TICKS_PER_SECOND as f64 / 8_000_000.0;
    const MS5: u64 = TICKS_PER_SECOND * 5 / 1000;

    #[test]
    fn zip_a_tight_loop_runs_from_the_cache_after_the_first_pass() {
        let mut s = zip();
        let pass = |s: &mut System| for a in 0x1000..0x1010u32 { s.read(a); };
        let first = cost(&mut s, pass);
        assert!(first >= 16 * crate::system::TICKS_FAST, "16 misses: {first}");
        for _ in 0..10 {
            let c = cost(&mut s, pass);
            assert!((c as f64 - 16.0 * CARD8).abs() <= 1.0, "16 hits = 16 card cycles: {c}");
        }
    }

    #[test]
    fn zip_a_loop_over_twice_the_cache_misses_every_access() {
        // 8K = 4K tag + 4K data: 4096 one-byte lines, direct mapped.
        let mut s = zip();
        let pass = |s: &mut System| for a in 0x1_0000..0x1_2000u32 { s.read(a); };
        pass(&mut s);
        let c = cost(&mut s, pass);
        assert!(c >= 8192 * crate::system::TICKS_FAST, "every one a motherboard cycle: {c}");
        // And the cache really is 4096 lines: half the loop fits.
        let half = |s: &mut System| for a in 0x1_0000..0x1_1000u32 { s.read(a); };
        half(&mut s);
        let c = cost(&mut s, half);
        assert!((c as f64 - 4096.0 * CARD8).abs() <= 1.0, "{c}");
    }

    #[test]
    fn zip_the_cache_keys_on_the_decoded_target() {
        // $00:0400 and $01:0400 are different bytes of RAM, the same
        // address bits below the bank. Reading one doesn't hit the other.
        let mut s = zip();
        s.read(0x00_0400);
        let c = cost(&mut s, |s| { s.read(0x01_0400); });
        assert!(c >= crate::system::TICKS_FAST, "a miss: {c}");
    }

    #[test]
    fn zip_writes_are_synchronous_by_default() {
        // #24: the CPU waits out each write's FPI cycle (no posting).
        let mut s = zip();
        s.read(0x00_0300);
        let c = cost(&mut s, |s| s.write(0x00_0400, 0xC1));
        assert!(c >= crate::system::TICKS_SLOW, "a shadowed write waits for its 1 MHz cycle: {c}");
        let c = cost(&mut s, |s| s.write(0x00_0300, 1));
        assert!(c >= crate::system::TICKS_FAST, "a fast-RAM write waits for its FPI cycle: {c}");
        assert_eq!(s.mem.slow[0x400], 0xC1);
    }

    #[test]
    fn zip_a_shadowed_video_write_reaches_the_mega2_at_once_and_is_posted() {
        // With the posting buffer configured (write_buffer 1, the
        // iigs-doom README's model).
        let mut s = sys_with(ZipConfig { write_buffer: 1, ..ZipConfig::new(8_000_000, 8) });
        let c = cost(&mut s, |s| s.write(0x00_0400, 0xC1));
        assert_eq!(s.mem.slow[0x400], 0xC1);
        assert!(c < crate::system::TICKS_SLOW, "posted: the CPU didn't wait for the 1 MHz cycle: {c}");
        // A second write waits for the first (one-entry buffer).
        let c = cost(&mut s, |s| s.write(0x00_0401, 0xC2));
        assert!(c >= crate::system::TICKS_SLOW - 3, "the buffer was full: {c}");
        // The written byte is in the cache: reading it back is a hit.
        for _ in 0..30 { s.idle(0); }
        let c = cost(&mut s, |s| { assert_eq!(s.read(0x00_0400), 0xC1); });
        assert!(c <= 2, "{c}");
    }

    /// Lead ruling on #15 (2) [INF]: the FPI refreshes on its own while
    /// the CPU runs from the cache, so a miss after a long cached run pays
    /// no backlog: it costs what a miss costs in steady state.
    #[test]
    fn zip_a_miss_after_a_long_cached_run_pays_no_refresh_backlog() {
        let mut s = zip();
        s.read(0x00_0300);
        // Steady state: misses a few hits apart (well under REFRESH_TICKS).
        let mut steady = 0;
        for i in 0..40u32 {
            for _ in 0..4 { s.read(0x00_0300); }
            steady = steady.max(cost(&mut s, |s| { s.read(0x00_4000 + i); }));
        }
        // A long run from the cache (many refresh periods), then one miss.
        for _ in 0..5000 { s.read(0x00_0300); }
        let long = cost(&mut s, |s| { s.read(0x00_5000); });
        assert!(long <= steady, "after a long run {long} vs steady state at most {steady}");
        assert!(long < 2 * crate::system::TICKS_FAST, "no refresh paid: {long}");
    }

    #[test]
    fn zip_a_dma_write_updates_a_cached_byte() {
        let mut s = zip();
        s.read(0x00_2000);
        s.dma_write(0x00_2000, 0x5A);
        let c = cost(&mut s, |s| { assert_eq!(s.read(0x00_2000), 0x5A); });
        assert!(c <= 2, "still a hit: {c}");
    }

    fn mixed(s: &mut System) {
        for i in 0..5000u32 {
            s.read(0x00_0300 + (i & 0xFF));
            if i % 7 == 0 { s.read(0xE0_2000); }
            if i % 11 == 0 { s.write(0x00_0400, i as u8); }
            if i % 13 == 0 { s.idle(0); }
            if i % 17 == 0 { s.read(0x00_C000); }
            // A slot DMA cycle (Pythia's): the FPI's, back to back (#18).
            if i % 5 == 0 { s.dma_write(0x00_2000 + (i & 0xFF), i as u8); }
        }
    }

    #[test]
    fn zip_cps_follow_with_the_system_slow_is_stock_exactly() {
        let mut stock = System::new(vec![0; 0x2_0000], 2);
        stock.reset();
        let mut z = zip();
        for s in [&mut stock, &mut z] {
            s.cyareg = 0x00;
            mixed(s);
        }
        assert_eq!(z.ticks, stock.ticks);
        assert_eq!(z.mega2_cycles(), stock.mega2_cycles());
    }

    #[test]
    fn zip_disabled_is_stock_exactly() {
        let mut stock = System::new(vec![0; 0x2_0000], 2);
        stock.reset();
        let mut z = sys_with(ZipConfig { dips: Dips { disabled: true, ..Dips::default() }, ..ZipConfig::new(8_000_000, 8) });
        for s in [&mut stock, &mut z] { mixed(s); }
        assert_eq!(z.ticks, stock.ticks);
        assert_eq!(z.mega2_cycles(), stock.mega2_cycles());
    }

    /// #30: unlocked but off the clock (disabled, or CPS follow with the
    /// system slow), the register cycles are the motherboard's too: the
    /// machine stays stock.
    #[test]
    fn zip_unlocked_off_the_clock_registers_keep_stock_timing() {
        let run = |s: &mut System| for i in 0..2000u32 {
            s.read(0x00_C05B);
            s.read(0x00_0300);
            s.read(0xE0_2000);
            s.dma_write(0x00_2000 + (i & 0xFF), 1);
            s.read(0x00_C05B);
            s.idle(0);
        };
        for (what, cps) in [("disabled", false), ("CPS follow, system slow", true)] {
            // The same history from reset on both: the Zip off the clock
            // from the start (SW1/6, or the system slow), then unlocked.
            let mut stock = System::new(vec![0; 0x2_0000], 2);
            stock.reset();
            let dips = Dips { disabled: !cps, ..Dips::default() };
            let mut z = sys_with(ZipConfig { dips, ..ZipConfig::new(8_000_000, 8) });
            for s in [&mut stock, &mut z] {
                if cps { s.cyareg = 0; }
                unlock(s);
                run(s);
            }
            assert_eq!(z.ticks, stock.ticks, "{what}");
            assert_eq!(z.mega2_cycles(), stock.mega2_cycles(), "{what}");
            assert_eq!(z.read(0x00_C05B) & 0x03, 0, "{what}: the Zip answered (unlocked)");
        }
    }

    /// #18's loop: DMA cycles between slow and fast reads.
    #[test]
    fn zip_off_the_clock_dma_keeps_stock_timing() {
        let run = |s: &mut System| for i in 0..2000u32 {
            s.read(0xE0_2000);
            s.dma_write(0x00_2000 + (i & 0xFF), 1);
            s.read(0xE0_2001);
            s.read(0x00_0300);
            s.dma_write(0x00_2100, 2);
            s.read(0x00_0301);
            s.idle(0);
        };
        for (what, cps) in [("disabled", false), ("CPS follow, system slow", true)] {
            let mut stock = System::new(vec![0; 0x2_0000], 2);
            stock.reset();
            let dips = if cps { Dips::default() } else { Dips { disabled: true, ..Dips::default() } };
            let mut z = sys_with(ZipConfig { dips, ..ZipConfig::new(8_000_000, 8) });
            if cps { stock.cyareg = 0; z.cyareg = 0; }
            run(&mut stock);
            run(&mut z);
            assert_eq!(z.ticks, stock.ticks, "{what}");
            assert_eq!(z.mega2_cycles(), stock.mega2_cycles(), "{what}");
        }
    }

    #[test]
    fn zip_without_cps_follow_runs_fast_while_the_system_is_slow() {
        let mut z = sys_with(ZipConfig { dips: Dips { cps_follow: false, ..Dips::default() }, ..ZipConfig::new(8_000_000, 8) });
        z.cyareg = 0x00;
        z.read(0x00_0300);
        let c = cost(&mut z, |s| { s.read(0x00_0300); });
        assert!(c <= 2, "a hit at card speed: {c}");
    }

    /// Run fast-RAM hits until `ticks` passes `until`.
    fn run_until(s: &mut System, until: u64) {
        while s.ticks < until { s.read(0x00_0300); }
    }

    /// `trigger` starts a delay of `len` ticks: the card runs at bus speed,
    /// $C05B bit 3 reads 1, then both clear.
    fn delays(mut s: System, trigger: impl Fn(&mut System), len: u64, what: &str) {
        unlock(&mut s);
        s.read(0x00_0300);
        let t0 = s.ticks;
        trigger(&mut s);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0x08, "{what}: delay in effect");
        let c = cost(&mut s, |s| { s.read(0x00_0300); });
        assert!(c >= crate::system::TICKS_FAST, "{what}: at bus speed: {c}");
        run_until(&mut s, t0 + len - 200);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0x08, "{what}: still in effect near the end");
        run_until(&mut s, t0 + len + 200);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0, "{what}: over");
        let c = cost(&mut s, |s| { s.read(0x00_0300); });
        assert!(c <= 2, "{what}: card speed again: {c}");
    }

    #[test]
    fn zip_each_delay_trigger_slows_the_card_then_releases() {
        // [DOC] register sheet: paddle $C070/$C020, counter $C02E/$C07E,
        // speaker $C030; 5 ms. Slots: 52-54 ms.
        for a in [0x00_C070u32, 0x00_C020, 0x00_C02E, 0x00_C07E, 0x00_C030] {
            delays(zip(), move |s| { s.read(a); }, MS5, &format!("{a:06X}"));
        }
        // Slot 6's delay is on by default: its I/O and its ROM page.
        delays(zip(), |s| { s.read(0x00_C0E0); }, SLOT_DELAY, "slot 6 I/O");
        delays(zip(), |s| { s.read(0x00_C600); }, SLOT_DELAY, "slot 6 ROM");
        // [INF] external: an IRQ taken (its vector pulled) while enabled.
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C059, 0x7B); // + external delay
        delays(s, |s| { s.read_vector(0x00_FFFE); }, MS5, "IRQ");
    }

    #[test]
    fn zip_a_delay_runs_every_cycle_at_bus_speed() {
        // #32: (c) is refuted (self-test 05 fails at 16 MHz with it). A
        // delay is "board disabled" in full: every cycle the motherboard's,
        // an internal one too.
        let mut s = zip();
        s.read(0x00_0300);
        s.read(0x00_C070); // paddle delay, on by default
        let c = cost(&mut s, |s| s.idle(0));
        assert_eq!(c, crate::system::TICKS_FAST, "an internal cycle at FPI speed");
        let c = cost(&mut s, |s| { s.read(0x00_0300); });
        assert!(c >= crate::system::TICKS_FAST, "a cached byte from the motherboard: {c}");
    }

    #[test]
    fn zip_a_slot_delay_runs_the_cpu_at_bus_speed() {
        // [INF] (d): a slot delay (slot 6, the disk port, on by default)
        // is "board disabled" in full: every cycle the motherboard's, so
        // the 3.5" driver's cycle-counted write loops run at stock timing.
        let mut s = zip();
        s.read(0x00_0300);
        s.read(0x00_C0EC); // IWM, slot 6 I/O
        let c = cost(&mut s, |s| s.idle(0));
        assert_eq!(c, crate::system::TICKS_FAST, "an internal cycle at FPI speed");
    }

    #[test]
    fn zip_a_disabled_delay_doesnt_trigger() {
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C059, 0x08); // only CPS follow: no paddle, counter delays
        s.write(0x00_C05C, 0x00); // no slot or speaker delays
        for a in [0x00_C070u32, 0x00_C02E, 0x00_C030, 0x00_C0E0, 0x00_C600] {
            s.read(a);
            assert_eq!(s.read(0x00_C05B) & 0x08, 0, "{a:06X}");
        }
        s.read_vector(0x00_FFFE);
        assert_eq!(s.read(0x00_C05B) & 0x08, 0, "IRQ");
    }

    #[test]
    fn zip_the_cd_cache_bit_keeps_cxxx_dxxx_out_of_the_cache() {
        // SW1/1 / $C059 bit 7, "Cxxx/Dxxx cache disable" [DOC manual p. 3].
        let mut s = zip();
        unlock(&mut s);
        s.write(0x00_C059, 0xD8);
        s.read(0x00_D000);
        let c = cost(&mut s, |s| { s.read(0x00_D000); });
        assert!(c >= crate::system::TICKS_FAST, "uncached: {c}");
        s.read(0x00_E000);
        let c = cost(&mut s, |s| { s.read(0x00_E000); });
        assert!(c <= 2, "$E000 is still cached: {c}");
    }

    /// A machine running from the card's cache with VBL interrupts on: the
    /// lines still end, so it takes one IRQ a frame (#4, #7).
    #[test]
    fn zip_a_fully_cached_loop_still_takes_its_vbl_irqs() {
        let mut rom = vec![0u8; 0x2_0000];
        let code: &[u8] = &[
            0xA9, 0x08, 0x8D, 0x41, 0xC0, // E000 LDA #$08; STA $C041 (VBL IRQ on)
            0x58, 0x80, 0xFE, // E005 CLI; E006 BRA E006
            0x48, 0x8D, 0x47, 0xC0, 0xE6, 0x10, 0x68, 0x40, // E008 PHA; STA $C047; INC $10; PLA; RTI
        ];
        rom[0x1_E000..0x1_E000 + code.len()].copy_from_slice(code);
        rom[0x1_FFFC..0x1_FFFE].copy_from_slice(&[0x00, 0xE0]);
        rom[0x1_FFFE..0x2_0000].copy_from_slice(&[0x08, 0xE0]);
        let mut m = crate::machine::Machine::new(rom, 2);
        m.sys.accel = Some(Box::new(Zip::new(ZipConfig::new(8_000_000, 8))));
        m.reset();
        m.run_frame();
        let (n0, f0) = (m.sys.mem.fast[0x10], m.sys.frame);
        for _ in 0..3 { m.run_frame(); }
        assert_eq!(m.sys.frame - f0, 3);
        assert_eq!(m.sys.mem.fast[0x10].wrapping_sub(n0), 3, "one VBL IRQ a frame");
        // And the loop ran from the cache: far more cycles than stock's.
        assert!(m.cpu.cycles > 3 * 50_000, "{}", m.cpu.cycles);
    }

    #[test]
    fn zip_fitted_to_a_machine_powers_up_with_it() {
        let mut m = crate::machine::Machine::new(vec![0; 0x2_0000], 2);
        assert_eq!(m.accel_status(), None);
        m.set_accel(crate::accel::from_spec("zip:16:32").unwrap());
        assert_eq!(m.accel_status().as_deref(), Some("ZipGSX 16 MHz 32K"));
        unlock(&mut m.sys);
        assert_eq!(m.sys.read(0x00_C059) & 0x04, 0, "a power-on reset, not a warm one");
        assert_eq!(m.sys.read(0x00_C05B) & 0x03, 2, "32K");
        m.set_accel(None);
        assert_eq!(m.accel_status(), None);
    }

    fn zip_of(s: &mut System) -> &mut Zip {
        let a: &mut dyn std::any::Any = s.accel.as_mut().unwrap().as_any();
        a.downcast_mut::<Zip>().unwrap()
    }
}

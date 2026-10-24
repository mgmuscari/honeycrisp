//! Accelerator cards: the seam between the 65816's pins and the FPI
//! (docs/design/accelerators.md). A card sees every CPU cycle before the
//! motherboard does and decides how it is spent: on the card's own clock,
//! or as a real FPI cycle the CPU waits out.
//!
//! With no card (`System::accel` = None) nothing here runs and every cycle
//! is `System::charge`, exactly as before the seam.

use crate::mem::Target;

pub mod catalog;
pub mod zip;

/// What kind of cycle the CPU is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
    /// An internal operation (VDA=VPA=0): no bus access.
    Idle,
    /// A read with /VP low (an interrupt or reset vector).
    Vector,
}

/// One CPU cycle as the pins show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub kind: Kind,
    /// 24-bit address.
    pub addr: u32,
    /// The FPI's decode of it (`Memory::decode`), with the offset into the
    /// storage it lands on. A cache keys on this, not on `addr`: bank,
    /// language-card and aux switching remap the same address.
    pub target: Target,
    /// The FPI would make this a 1 MHz cycle (Mega II RAM, I/O, slots, a
    /// shadowed write): the `slow` argument stock passes to `charge`.
    pub slow: bool,
}

/// Motherboard state a card may look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusState {
    /// `System::ticks` at the start of the cycle.
    pub now: u64,
    /// The FPI is running fast: $C036 bit 7 set and no slot 4-7 drive
    /// slowdown (`System::fast_mode`).
    pub fpi_fast: bool,
    /// Posted writes still on the motherboard bus, and when the oldest
    /// ends (`now` if none).
    pub posted: usize,
    pub oldest_posted: u64,
}

/// How a cycle is spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spend {
    /// On the card's own clock, ending at tick `until`. The motherboard bus
    /// isn't used: FPI refresh and 1 MHz sync state don't move.
    Card { until: u64 },
    /// A write the card posts: the CPU goes on with a card cycle ending at
    /// `until` while the motherboard runs the write's FPI cycle (`slow`) in
    /// the background, as soon as the bus is free. The next motherboard
    /// cycle waits for it. Only RAM writes are posted; a device must see
    /// its write at the real time (#4).
    Posted { slow: bool, until: u64 },
    /// The CPU stalls for a real FPI cycle (`charge(slow)`), then waits for
    /// the card's next clock edge (`Accelerator::resync`).
    Motherboard { slow: bool },
    /// The card is off the clock (disabled, or following the FPI's slow
    /// speed): exactly stock's `charge(slow)`, with no resync. The CPU runs
    /// on the motherboard's clock, so cycle counts are stock's.
    Transparent,
}

/// The card a spec names: `none` (or empty), or
/// `MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]`, MODEL a `catalog::MODELS` name
/// (`zipgs`, `zipplus`, `zipgsx`; `zip` is the ZipGSX). MHz 1-20, cache one
/// of the model's sizes (defaults the model's); SWITCHES comma-separated
/// DIP names (`zip::Dips::set`, default the manual's), and `dma` for a
/// model with a DMA kit. The desktop's `--accel`, the launcher and the
/// web's Preferences all speak it.
pub fn from_spec(spec: &str) -> Result<Option<Box<dyn Accelerator>>, String> {
    let mut parts = spec.trim().split(':');
    let name = parts.next().unwrap_or("");
    if matches!(name, "" | "none") { return Ok(None); }
    let names = catalog::MODELS.iter().map(|m| m.name).collect::<Vec<_>>().join(", ");
    let model = catalog::model(name).ok_or(format!("unknown accelerator {name} (none, {names})"))?;
    let mut num = |what: &str, default: u32, ok: &dyn Fn(u32) -> bool| -> Result<u32, String> {
        match parts.next() {
            None => Ok(default),
            Some(v) => v.parse().ok().filter(|n| ok(*n)).ok_or(format!("accelerator {spec}: bad {what} {v}")),
        }
    };
    let mhz = num("MHz (1-20)", model.default_mhz, &|n| (1..=20).contains(&n))?;
    let sizes = model.cache_kb.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    let kb = num(&format!("cache size for the {} ({sizes} KB)", model.label), model.default_kb, &|n| model.cache_kb.contains(&n))?;
    let mut cfg = zip::ZipConfig::new(mhz as u64 * 1_000_000, kb);
    cfg.label = model.label;
    cfg.dma = model.dma;
    for sw in parts.next().unwrap_or("").split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if sw == "dma" {
            model.dma_kit.ok_or(format!("accelerator {spec}: the {} has no DMA kit", model.label))?;
            cfg.dma = true;
            cfg.dma_kit = true;
            continue;
        }
        cfg.dips.set(sw).map_err(|e| format!("accelerator {spec}: {e}"))?;
    }
    if parts.next().is_some() { return Err(format!("accelerator {spec}: MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]")); }
    Ok(Some(Box::new(zip::Zip::new(cfg))))
}

/// A card's CPU clock, in 14M ticks. Card clocks (oscillator ÷ 4) don't
/// divide 14M, so the clock keeps an exact rational edge time: `base +
/// frac / den` ticks, `den` = hz × (16 − step), one cycle = 16 ×
/// TICKS_PER_SECOND in those units. No drift, ever: N cycles at hz take
/// exactly N / hz seconds.
///
/// NOT-FROM-SCHEMATIC [INF]: two rules no source gives.
/// - After a motherboard cycle the CPU waits for the card's next clock
///   edge (`resync`). The CPU's integer tick is the ceiling of that edge
///   (lead ruling: it waits for the edge, never resumes early).
/// - The Zip's 16 speed steps of 6.25% gate the card clock, so step n runs
///   at hz × (16 − n) / 16 (research §2.2: "how a speed step is produced
///   is undocumented").
#[derive(Clone, Debug)]
pub struct Clock {
    hz: u64,
    step: u8,
    base: u64,
    frac: u64,
}

impl Clock {
    pub fn new(hz: u64) -> Self {
        assert!(hz > 0);
        Clock { hz, step: 0, base: 0, frac: 0 }
    }

    pub fn hz(&self) -> u64 { self.hz }
    pub fn step(&self) -> u8 { self.step }

    fn den(&self) -> u64 { self.hz * (16 - self.step as u64) }
    const PERIOD: u64 = 16 * crate::timing::TICKS_PER_SECOND;

    /// Speed step `n` (0 = 100% … 15 = 6.25%) from tick `now` on. The new
    /// rate starts at the next whole tick on or after the current edge.
    pub fn set_step(&mut self, n: u8, now: u64) {
        let n = n & 0x0F;
        if n == self.step { return; }
        self.sync(now);
        if self.frac != 0 { self.base += 1; self.frac = 0; }
        self.step = n;
    }

    /// The edge sits exactly on a whole tick.
    pub fn on_edge(&self) -> bool { self.frac == 0 }

    /// The CPU's integer tick for the current edge: the floor of it.
    fn tick(&self) -> u64 { self.base }

    /// Move the edge to the first one at or after `now`. `now` up to the
    /// edge's own tick means nothing happened in between (the CPU is still
    /// on that edge); the exact edge carries on, so there's no drift.
    fn sync(&mut self, now: u64) {
        if now <= self.tick() { return; }
        let den = self.den() as u128;
        let behind = (now - self.base) as u128 * den;
        if behind <= self.frac as u128 { return; }
        let k = (behind - self.frac as u128).div_ceil(Self::PERIOD as u128);
        let f = self.frac as u128 + k * Self::PERIOD as u128;
        self.base += (f / den) as u64;
        self.frac = (f % den) as u64;
    }

    /// One card cycle starting at `now` (or the next edge after it): the
    /// tick it ends on.
    pub fn cycle(&mut self, now: u64) -> u64 {
        self.sync(now);
        let f = self.frac + Self::PERIOD;
        let den = self.den();
        self.base += f / den;
        self.frac = f % den;
        self.tick()
    }

    /// The CPU, free of the motherboard at `now`, starts its next cycle on
    /// the card's next edge: that edge's tick (rounded up, so never before
    /// the motherboard cycle ends).
    pub fn resync(&mut self, now: u64) -> u64 {
        self.sync(now);
        self.tick()
    }
}

pub trait Accelerator {
    /// One CPU cycle: how it is spent.
    fn cycle(&mut self, access: Access, bus: &BusState) -> Spend;
    /// After a `Motherboard` cycle ended at `now`: when the CPU's next cycle
    /// can start on the card's clock (its next edge at or after `now`).
    fn resync(&mut self, now: u64) -> u64 {
        now
    }
    /// The card answers a read itself (its registers, its ROM): Some(value),
    /// and the motherboard's storage isn't read. Called before the FPI's
    /// decode is acted on, for reads, fetches and vector pulls. The cycle is
    /// still spent through `cycle`.
    fn read(&mut self, _addr: u32, _target: &Target, _kind: Kind, _now: u64) -> Option<u8> {
        None
    }
    /// The card takes a write itself: true, and the motherboard doesn't see
    /// it. False lets it through (a card may still watch it).
    fn write(&mut self, _addr: u32, _target: &Target, _val: u8, _now: u64) -> bool {
        false
    }
    /// A slot DMA write went by (cache snoop), with the FPI's decode of it
    /// so a cache keys it as it keys the CPU's cycles.
    fn dma_write(&mut self, _addr: u32, _target: &Target, _val: u8) {}
    /// /RESET. `cold` = power on.
    fn reset(&mut self, _cold: bool) {}
    /// For the status line ("ZipGS 8 MHz 8K").
    fn describe(&self) -> String;
    /// The concrete card, for a front end's settings and for tests.
    fn as_any(&mut self) -> &mut dyn std::any::Any;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::TICKS_PER_SECOND;

    #[test]
    fn accel_specs_name_a_card() {
        assert!(from_spec("none").unwrap().is_none());
        assert!(from_spec("").unwrap().is_none());
        let d = |spec: &str| from_spec(spec).unwrap().unwrap().describe();
        assert_eq!(d("zip"), "ZipGSX 8 MHz 8K");
        assert_eq!(d("zip:16"), "ZipGSX 16 MHz 8K");
        assert_eq!(d("zip:12:64"), "ZipGSX 12 MHz 64K");
        for bad in ["zip:16:12", "zip:0", "zip:x", "zip:8:8:1", "turbo", "zip:8:8:nocounter:x", "zip:8:8:noslot9"] {
            assert!(from_spec(bad).is_err(), "{bad}");
        }
    }

    /// U8 (#36): the DIP switches by name, after the cache size. The
    /// status line names the switches that differ from the manual's.
    #[test]
    fn accel_specs_set_the_zips_switches() {
        use zip::{Dips, Zip};
        let dips = |spec: &str| {
            let mut c = from_spec(spec).unwrap().unwrap();
            c.as_any().downcast_mut::<Zip>().unwrap().config().dips
        };
        assert_eq!(dips("zip:8:8"), Dips::default());
        assert_eq!(dips("zip:8:8:"), Dips::default());
        let d = dips("zip:16:64:nocounter,nocps,nopaddle,nospeaker,noslot6,nolc,ext,slot5");
        assert!(!d.counter && !d.cps_follow && !d.paddle && !d.speaker && d.lc_cache_disable && d.external);
        assert_eq!(d.slots, 1 << 2 | 1 << 5, "slot 6 off, slot 5 on, slot 2 as shipped");
        let s = from_spec("zip:16:64:nocps,nocounter").unwrap().unwrap().describe();
        assert_eq!(s, "ZipGSX 16 MHz 64K nocounter nocps", "canonical order");
        assert_eq!(from_spec("zip:16:64:noext").unwrap().unwrap().describe(), "ZipGSX 16 MHz 64K", "the default named");
    }

    /// The three ZipGS models (research §2.1): each its own name, its
    /// caches as shipped, and $C059 bit 1 (DMA hardware) as it came.
    /// `zip` is the ZipGSX, the one model sold with all four caches.
    #[test]
    fn accel_specs_name_a_zip_model() {
        use zip::Zip;
        let d = |spec: &str| from_spec(spec).unwrap().unwrap().describe();
        let dma = |spec: &str| {
            let mut c = from_spec(spec).unwrap().unwrap();
            c.as_any().downcast_mut::<Zip>().unwrap().config().dma
        };
        assert_eq!(d("zipgs"), "ZipChip GS 8 MHz 8K");
        assert_eq!(d("zipplus:10"), "ZipChip GS Plus 10 MHz 16K");
        assert_eq!(d("zipgsx:16:64"), "ZipGSX 16 MHz 64K");
        assert_eq!(d("zip:16:64"), "ZipGSX 16 MHz 64K", "zip: the ZipGSX");
        assert_eq!(d("zipgs:8:8:dma,nocounter"), "ZipChip GS 8 MHz 8K dma nocounter", "the 1501 kit");
        assert!(!dma("zipgs") && dma("zipgs:8:8:dma") && dma("zipplus") && dma("zipgsx") && dma("zip"));
        for bad in ["zipgs:8:16", "zipplus:8:8", "zipplus:8:16:dma", "zipgsx:8:8:dma", "zip:8:8:dma"] {
            assert!(from_spec(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn accel_clock_8mhz_for_a_second_lands_on_a_second() {
        let mut c = Clock::new(8_000_000);
        let mut t = 0u64;
        for _ in 0..8_000_000 { t = c.cycle(t); }
        assert!(t.abs_diff(TICKS_PER_SECOND) <= 1, "{t}");
    }

    #[test]
    fn accel_clock_each_speed_step_is_exact() {
        // Step n gates the clock to (16 - n)/16: 8 MHz at step n runs
        // (16 - n) * 500,000 cycles in exactly one second.
        for n in 0..16u8 {
            let mut c = Clock::new(8_000_000);
            c.set_step(n, 0);
            let mut t = 0;
            for _ in 0..(16 - n as u64) * 500_000 { t = c.cycle(t); }
            assert_eq!(t, TICKS_PER_SECOND, "step {n}");
            assert!(c.on_edge(), "step {n}: no remainder left");
        }
    }

    #[test]
    fn accel_clock_resyncs_to_its_next_edge() {
        // 7.15909 MHz = 14M / 2: an edge every 2 ticks, exactly.
        let mut c = Clock::new(TICKS_PER_SECOND / 2);
        assert_eq!(c.cycle(0), 2);
        assert_eq!(c.cycle(2), 4);
        // The motherboard held the CPU until tick 9: the next edge is 10.
        assert_eq!(c.resync(9), 10);
        assert_eq!(c.cycle(10), 12);
        // A stall that ends on an edge waits for nothing.
        assert_eq!(c.resync(14), 14);
        // A card cycle that starts late starts on the next edge.
        assert_eq!(c.cycle(15), 18);
    }

    #[test]
    fn accel_clock_keeps_the_remainder() {
        // 8 MHz: 1.7898 ticks a cycle. 4 cycles = 7.159 ticks, floor 7.
        let mut c = Clock::new(8_000_000);
        let mut t = 0;
        let got: Vec<u64> = (0..4).map(|_| { t = c.cycle(t); t }).collect();
        assert_eq!(got, vec![1, 3, 5, 7]);
        // The next edge after tick 7 is 7.159: resync to 7 waits for nothing
        // (the CPU's integer tick is the floor of the edge).
        assert_eq!(c.resync(7), 7);
        assert_eq!(c.resync(8), 8, "8 is past 7.159: the next edge is 8.949 -> 8");
    }

    /// Lead ruling: the CPU waits for the card's edge, so it can never
    /// resume before the motherboard cycle ends, nor wait a whole period
    /// more than the edge needs.
    #[test]
    fn accel_clock_never_hands_off_early() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut rnd = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
        for hz in [7_000_000, 8_000_000, 12_500_000, 16_000_000] {
            let mut c = Clock::new(hz);
            let period = (crate::timing::TICKS_PER_SECOND as f64 / hz as f64).ceil() as u64;
            let mut t = 0;
            for _ in 0..100_000 {
                t = c.cycle(t);
                if rnd(4) == 0 {
                    let end = t + 5 + rnd(30); // a motherboard cycle
                    let r = c.resync(end);
                    assert!(r >= end && r <= end + period, "{hz}: resync({end}) = {r}");
                    t = r;
                }
            }
        }
    }
}

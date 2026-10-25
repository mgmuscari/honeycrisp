//! The drive's mechanism: when the media can deliver or take a block.
//!
//! The Quantum ProDrive 40S, the mechanism in Apple's Hard Disk 40SC
//! (docs/research/harddisk-drive.md, mailbox #20). Tags: [QPM] the
//! ProDrive 40S/80S Product Manual (Rev A, 6/88; "PDF p.N"), [FIT] the
//! research's fit to [QPM]'s four seek points, [INF] inferred here.
//!
//! Time is in ticks of 14M (`timing::TICKS_PER_SECOND`), as everywhere.
//! The model answers "when": a read's per-block availability, a write's
//! completion, spin-up. The bytes live in `Disk`.

use crate::timing::TICKS_PER_SECOND;

fn ms(v: f64) -> u64 {
    (v * TICKS_PER_SECOND as f64 / 1000.0).round() as u64
}

/// [QPM] PDF p.16: 3,662 rpm, 16.38 ms a revolution.
pub const REV_TICKS: u64 = TICKS_PER_SECOND * 60 / 3662;
/// [QPM] PDF p.15: head switch 3.0 ms.
pub fn head_switch() -> u64 { ms(3.0) }
/// [QPM] PDF p.115: "a few hundred microseconds" of command overhead.
/// [INF] 0.3 ms.
pub fn overhead() -> u64 { ms(0.3) }
/// [QPM] PDF p.15: ready 15 s after power-up (the 30 s figure for START
/// UNIT conflicts; the research takes 15 s).
pub fn spin_up() -> u64 { 15 * TICKS_PER_SECOND }
/// [QPM] PDF p.113: 4 segments of 16 KB; prefetch up to 16 blocks.
pub const SEGMENTS: usize = 4;
pub const SEGMENT_BLOCKS: u32 = 32;
pub const PREFETCH: u32 = 16;

/// [FIT] t(d) = 5.1 + 0.893·√d ms below 273 cylinders; above, a coast at
/// the velocity cap. It passes [QPM] PDF p.15's 6 / 20 / 35 ms (1, 278 and
/// 833 cylinders) and averages 19.26 ms over random seeks (manual: 19).
pub fn seek_ms(d: u32) -> f64 {
    const TS: f64 = 5.1;
    const B: f64 = 0.893;
    const DC: f64 = 273.0;
    if d == 0 { return 0.0; }
    let d = d as f64;
    if d < DC { TS + B * d.sqrt() } else { TS + B * DC.sqrt() + (d - DC) * B / (2.0 * DC.sqrt()) }
}

/// Where a block lives: cylinder, head, sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chs {
    pub cyl: u32,
    pub head: u32,
    pub sector: u32,
}

/// [QPM] PDF p.16, p.117: 834 cylinders, 3 heads; 35 sectors a track on
/// cylinders 0-589, 28 on 590-833. [INF] spares (one sector per 6 tracks)
/// aren't mapped: logical blocks run straight through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub cylinders: u32,
    pub heads: u32,
    /// The first cylinder of the inner zone.
    pub inner: u32,
    pub spt_outer: u32,
    pub spt_inner: u32,
}

impl Geometry {
    pub const PRODRIVE_40S: Geometry = Geometry { cylinders: 834, heads: 3, inner: 590, spt_outer: 35, spt_inner: 28 };
    /// [QPM] PDF p.15: 82,029 blocks.
    pub const PRODRIVE_40S_BLOCKS: u32 = 82_029;

    /// The ProDrive's mechanism for an image of `blocks`: the same heads,
    /// zones and rates, the cylinder count scaled to the image. [INF]
    pub fn for_blocks(blocks: u32) -> Geometry {
        let g = Self::PRODRIVE_40S;
        if blocks == 0 { return g; }
        let mut c = ((blocks as u64 * g.cylinders as u64).div_ceil(Self::PRODRIVE_40S_BLOCKS as u64) as u32).max(1);
        loop {
            let geo = Geometry { cylinders: c, inner: (c * g.inner + g.cylinders / 2) / g.cylinders, ..g };
            if geo.capacity() >= blocks { return geo; }
            c += 1;
        }
    }

    pub fn spt(&self, cyl: u32) -> u32 {
        if cyl < self.inner { self.spt_outer } else { self.spt_inner }
    }

    pub fn capacity(&self) -> u32 {
        self.inner * self.heads * self.spt_outer + (self.cylinders - self.inner) * self.heads * self.spt_inner
    }

    pub fn locate(&self, lba: u32) -> Chs {
        let outer = self.inner * self.heads * self.spt_outer;
        let (base, first, spt) = if lba < outer { (0, 0, self.spt_outer) } else { (outer, self.inner, self.spt_inner) };
        let r = lba - base;
        let per_cyl = self.heads * spt;
        Chs { cyl: first + r / per_cyl, head: r % per_cyl / spt, sector: r % spt }
    }

    /// [QPM] PDF p.89, p.117: track skew 7 sectors, cylinder skew 15: the
    /// slot on the track where logical sector 0 of (cyl, head) starts.
    /// [INF] the skews accumulate track by track from cylinder 0, head 0.
    fn skew(&self, cyl: u32, head: u32) -> u32 {
        let spt = self.spt(cyl);
        ((cyl as u64 * ((self.heads - 1) as u64 * 7 + 15) + head as u64 * 7) % spt as u64) as u32
    }
}

/// A seek, as the actuator's current sees it (for U7b's sound): the
/// accelerate impulse at `start`, the reversal (or the coast's end) at
/// `decel`, and the stop and settle at `stop`; `done` is on track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    pub start: u64,
    pub decel: u64,
    pub stop: u64,
    pub done: u64,
    pub cylinders: u32,
    /// Toward the higher cylinders (the spindle, on the ProDrive [INF]).
    pub inward: bool,
}

/// [FIT] A seek of `d` cylinders from `t`: bang-bang, settle ts = 5.1 ms
/// after the stop; below 273 cylinders the reversal is half way through
/// the moving time; above, the accelerate (and later the decelerate) takes
/// b·√273/2 = 7.38 ms, with a coast between.
pub fn seek_event(t: u64, d: u32) -> Seek {
    let total = ms(seek_ms(d));
    let moving = total - ms(5.1);
    let decel = if d < 273 { t + moving / 2 } else { t + moving - accel_time() };
    Seek { start: t, decel, stop: t + moving, done: t + total, cylinders: d, inward: true }
}

/// [FIT] The accelerate phase at the velocity cap: b·√273/2 ms.
pub fn accel_time() -> u64 {
    ms(0.893 * 273f64.sqrt() / 2.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Seek(Seek),
    /// A head switch at this tick.
    HeadSwitch(u64),
    /// Spin-up starts at the first tick, is ready at the second.
    SpinUp(u64, u64),
}

#[derive(Clone, Debug)]
struct Segment {
    start: u32,
    /// When each block of the run is in the buffer.
    avail: Vec<u64>,
    used: u64,
}

pub struct Mech {
    pub geo: Geometry,
    cyl: u32,
    head: u32,
    /// The actuator and the media are busy until here.
    free_at: u64,
    ready_at: u64,
    cache: Vec<Segment>,
    lru: u64,
    /// What moved, for the sound (U7b); the host drains it.
    pub events: Vec<Event>,
}

impl Mech {
    /// A drive already spinning (Apple's manuals: turn the hard disk on
    /// before the computer), heads at cylinder 0.
    pub fn new(blocks: u32) -> Mech {
        Mech { geo: Geometry::for_blocks(blocks), cyl: 0, head: 0, free_at: 0, ready_at: 0, cache: Vec::new(), lru: 0, events: Vec::new() }
    }

    /// Power on at `now`: ready after the spin-up. [QPM] PDF p.29: the
    /// wedge tracks at both ends are read to calibrate. [INF] that's a
    /// full-stroke seek out and back as the spin-up ends.
    pub fn power_on(&mut self, now: u64) {
        let ready = now + spin_up();
        self.events.push(Event::SpinUp(now, ready));
        self.cache.clear();
        self.cyl = 0;
        self.head = 0;
        let last = self.geo.cylinders - 1;
        let t = ready - ms(2.0 * seek_ms(last));
        let t = self.seek(t, last);
        self.seek(t, 0);
        self.ready_at = ready;
        self.free_at = ready;
    }

    pub fn ready(&self, now: u64) -> bool {
        now >= self.ready_at
    }

    fn seek(&mut self, t: u64, cyl: u32) -> u64 {
        let d = self.cyl.abs_diff(cyl);
        if d == 0 { return t; }
        let s = Seek { inward: cyl > self.cyl, ..seek_event(t, d) };
        self.events.push(Event::Seek(s));
        self.cyl = cyl;
        s.done
    }

    /// Put the heads on `c`, `h` from time `t`: seek or switch heads.
    fn position(&mut self, t: u64, c: Chs) -> u64 {
        let t = if c.cyl != self.cyl {
            self.seek(t, c.cyl)
        } else if c.head != self.head {
            self.events.push(Event::HeadSwitch(t));
            t + head_switch()
        } else {
            t
        };
        self.head = c.head;
        t
    }

    /// The tick at which sector `c` has passed under the head, starting no
    /// earlier than `t`.
    fn sector_done(&self, t: u64, c: Chs) -> u64 {
        let spt = self.geo.spt(c.cyl) as u64;
        let slot = (c.sector + self.geo.skew(c.cyl, c.head)) as u64 % spt;
        let rev_start = t / REV_TICKS * REV_TICKS;
        let mut at = rev_start + slot * REV_TICKS / spt;
        if at < t { at += REV_TICKS; }
        at + REV_TICKS / spt
    }

    /// The media passes blocks `lba..lba+n` from `t`: when each is done.
    fn media(&mut self, mut t: u64, lba: u32, n: u32) -> Vec<u64> {
        let mut out = Vec::with_capacity(n as usize);
        for b in lba..lba + n {
            let c = self.geo.locate(b);
            t = self.position(t, c);
            t = self.sector_done(t, c);
            out.push(t);
        }
        out
    }

    fn cached(&self, b: u32) -> Option<u64> {
        self.cache.iter().find_map(|s| (b >= s.start && b < s.start + s.avail.len() as u32).then(|| s.avail[(b - s.start) as usize]))
    }

    fn remember(&mut self, start: u32, avail: Vec<u64>) {
        self.lru += 1;
        let seg = Segment { start, avail, used: self.lru };
        if self.cache.len() < SEGMENTS {
            self.cache.push(seg);
        } else {
            let i = (0..self.cache.len()).min_by_key(|&i| self.cache[i].used).unwrap();
            self.cache[i] = seg;
        }
    }

    /// A READ of `n` blocks at `lba` arriving at `now`: when each block is
    /// in the buffer, ready to go out on the bus. [QPM] PDF pp.113-115:
    /// DisCache hits come from the buffer; a miss reads from the first
    /// missing block, then prefetches up to 16 more.
    pub fn read(&mut self, now: u64, lba: u32, n: u32) -> Vec<u64> {
        let t0 = now.max(self.ready_at) + overhead();
        let mut out: Vec<u64> = (lba..lba + n).map(|b| self.cached(b).map_or(u64::MAX, |a| a.max(t0))).collect();
        if let Some(first) = out.iter().position(|&a| a == u64::MAX) {
            let start = lba + first as u32;
            let max = self.geo.capacity().min(start + (n - first as u32) + PREFETCH);
            let t = t0.max(self.free_at);
            let times = self.media(t, start, max - start);
            out[first..].copy_from_slice(&times[..n as usize - first]);
            self.free_at = times[n as usize - first - 1];
            let keep = (times.len() as u32).min(SEGMENT_BLOCKS) as usize;
            self.remember(start, times[..keep].to_vec());
            // The prefetch leaves the heads at its end. [INF] it isn't
            // preempted by the next command.
        }
        for s in &mut self.cache {
            if lba >= s.start && lba < s.start + s.avail.len() as u32 { self.lru += 1; s.used = self.lru; }
        }
        out
    }

    /// A WRITE of `n` blocks at `lba`, its data all in at `now`: when the
    /// last is on the media. [QPM] PDF p.113: writes go straight through.
    /// Cached copies of the blocks are current from then on.
    pub fn write(&mut self, now: u64, lba: u32, n: u32) -> u64 {
        let t = (now.max(self.ready_at) + overhead()).max(self.free_at);
        let times = self.media(t, lba, n);
        let done = *times.last().unwrap_or(&t);
        self.free_at = done;
        for s in &mut self.cache {
            for (i, a) in s.avail.iter_mut().enumerate() {
                let b = s.start + i as u32;
                if b >= lba && b < lba + n { *a = done; }
            }
        }
        done
    }

    /// A command that doesn't touch the media: answered after the overhead.
    pub fn idle_command(&self, now: u64) -> u64 {
        now + overhead()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_ms(t: u64) -> f64 {
        t as f64 * 1000.0 / TICKS_PER_SECOND as f64
    }

    #[test]
    fn mech_seek_passes_the_manuals_points() {
        // [QPM] PDF p.15: single track 6, 1/3 stroke 20, full stroke 35 ms.
        for (d, want) in [(1, 6.0), (278, 20.0), (833, 35.0)] {
            assert!((seek_ms(d) - want).abs() < 0.05, "{d}: {}", seek_ms(d));
        }
        // The average over random seeks, which wasn't fitted: 19 ms.
        let n = 834u32;
        let mut sum = 0.0;
        for a in 0..n { for b in 0..n { sum += seek_ms(a.abs_diff(b)); } }
        let avg = sum / (n * n) as f64;
        assert!((avg - 19.26).abs() < 0.1, "{avg}");
        assert_eq!(seek_ms(0), 0.0);
    }

    #[test]
    fn mech_the_40s_geometry_has_its_zones() {
        let g = Geometry::PRODRIVE_40S;
        assert_eq!(g.capacity(), 590 * 105 + 244 * 84);
        assert!(g.capacity() >= Geometry::PRODRIVE_40S_BLOCKS);
        assert_eq!(g.locate(0), Chs { cyl: 0, head: 0, sector: 0 });
        assert_eq!(g.locate(34), Chs { cyl: 0, head: 0, sector: 34 });
        assert_eq!(g.locate(35), Chs { cyl: 0, head: 1, sector: 0 });
        assert_eq!(g.locate(105), Chs { cyl: 1, head: 0, sector: 0 });
        assert_eq!(g.locate(590 * 105), Chs { cyl: 590, head: 0, sector: 0 });
        assert_eq!(g.spt(590), 28);
        assert_eq!(Geometry::for_blocks(Geometry::PRODRIVE_40S_BLOCKS), g, "the 40 MB image is the drive");
        let small = Geometry::for_blocks(40_960);
        assert!(small.capacity() >= 40_960 && small.cylinders < 834);
        assert_eq!((small.heads, small.spt_outer, small.spt_inner), (3, 35, 28));
    }

    #[test]
    fn mech_a_read_waits_for_seek_and_rotation() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        let lba = 278 * 105; // cylinder 278, head 0, sector 0
        let t = m.read(0, lba, 1)[0];
        let floor = overhead() + ms(seek_ms(278));
        assert!(t >= floor && t <= floor + REV_TICKS + REV_TICKS / 35 + 1, "{} ms", to_ms(t));
        assert!(matches!(m.events[0], Event::Seek(Seek { cylinders: 278, .. })));
    }

    /// A seek knows its direction (the sound's backlash: which face of
    /// the actuator's play the parts end up against).
    #[test]
    fn mech_a_seek_knows_its_direction() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        m.read(0, 278 * 105, 1);
        let t = m.read(1_000_000_000, 0, 1)[0];
        m.read(t + 1, 500 * 105, 1);
        let dirs: Vec<bool> = m.events.iter().filter_map(|e| match e { Event::Seek(s) => Some(s.inward), _ => None }).collect();
        assert_eq!(dirs[..3], [true, false, true], "{dirs:?}");
        assert!(seek_event(0, 5).inward, "a bare seek_event goes inward");
    }

    #[test]
    fn mech_sequential_blocks_stream_at_the_media_rate() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        let t = m.read(0, 0, 35);
        // [QPM] 1:1 interleave: a track's sectors pass one per 1/35 rev.
        for w in t.windows(2) {
            assert!((w[1] - w[0]).abs_diff(REV_TICKS / 35) <= 1, "{}", w[1] - w[0]);
        }
        // Onto the next head: the switch (3 ms) fits inside the 7-sector
        // track skew, so no revolution is lost.
        let t2 = m.read(t[34], 35, 1)[0];
        assert!(t2 - t[34] <= ms(3.0) + 8 * REV_TICKS / 35 + overhead() + REV_TICKS / 35, "{} ms", to_ms(t2 - t[34]));
    }

    #[test]
    fn mech_the_cache_answers_a_reread_and_the_prefetch_the_next_block() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        let first = m.read(0, 5000, 1)[0];
        let now = first + ms(50.0);
        let again = m.read(now, 5000, 1)[0];
        assert_eq!(again, now + overhead(), "a DisCache hit");
        let next = m.read(now, 5001, 1)[0];
        assert_eq!(next, now + overhead(), "prefetched");
        let far = m.read(now, 60_000, 1)[0];
        assert!(far > now + ms(6.0), "a miss seeks");
    }

    #[test]
    fn mech_a_write_goes_through_to_the_media() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        let done = m.write(0, 20_000, 2);
        let c = Geometry::PRODRIVE_40S.locate(20_000).cyl;
        assert!(done >= overhead() + ms(seek_ms(c)), "{} ms", to_ms(done));
        // A read right behind it waits for the actuator.
        assert!(m.read(0, 70_000, 1)[0] > done);
    }

    #[test]
    fn mech_power_on_is_15_seconds_and_calibrates() {
        let mut m = Mech::new(Geometry::PRODRIVE_40S_BLOCKS);
        m.power_on(1000);
        assert!(!m.ready(1000 + spin_up() - 1));
        assert!(m.ready(1000 + spin_up()));
        let seeks: Vec<u32> = m.events.iter().filter_map(|e| match e { Event::Seek(s) => Some(s.cylinders), _ => None }).collect();
        assert_eq!(seeks, [833, 833], "out to the far wedge and back");
        assert!(m.read(0, 0, 1)[0] > 1000 + spin_up());
    }
}

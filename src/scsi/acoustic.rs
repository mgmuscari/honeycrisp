//! What the drive sounds like: the ProDrive 40S's seeks and spindle, from
//! the mechanism's events (scsi::mech), at the host's sample rate.
//!
//! docs/research/harddisk-drive.md §3, mailbox #20 and #39 (the
//! predictions this is measured against). Tags: [QPM] the ProDrive manual,
//! [R] the research's sources (Roush's acoustics primer; IBM's and
//! Seagate's patents), [INF] a free parameter, chosen here.
//!
//! - **Seeks** ([R]): a fixed bank of damped resonators (the actuator, arm
//!   and housing modes) kicked at each step of the voice coil's current:
//!   the start (0 → +I), the reversal (+I → −I, twice the step) or, on a
//!   coasting seek, the accelerate's end and the decelerate's start, and
//!   the stop. The pitch never moves with seek length; only the kicks'
//!   spacing and strength do. A one-cylinder seek is position mode: one
//!   soft tick. Each kick also carries a fraction of a millisecond of
//!   band-passed noise (the impact), and no two seeks are alike: each
//!   kick's strength and each seek's tuning vary by a percent or so [INF],
//!   from a seeded generator (the same bits on every target).
//! - **Spindle** ([QPM] 3,662 rpm = 61.03 Hz): the rotation rate and its
//!   harmonics (imbalance), a ball-bearing tone, the motor's torque
//!   ripple, a little air noise and the bearings' broadband rolling noise,
//!   all following the rotation rate as it spins up. The geometry behind the bearing and motor tones isn't in
//!   the manual: [INF].
//!
//! The drive is a box beside the computer, so this is mixed into the
//! host's output after the IIgs's own audio stage, not through it. It is
//! heard from a place (scsi::room: the 40SC's case, the air, the room;
//! by default the case on the desk); the bank and its pins are the
//! source's, heard bare.

use super::mech::{accel_time, Event, Seek};
use super::room::{Path, Place};
use crate::fmath;
use crate::sound::OUT_RATE;
use crate::timing::TICKS_PER_SECOND;

const FS: f64 = OUT_RATE as f64;
const TICKS_PER_SAMPLE: f64 = TICKS_PER_SECOND as f64 / FS;
/// [QPM] PDF p.16.
pub const SPINDLE_HZ: f64 = 3662.0 / 60.0;
/// [QPM] PDF p.23: the 12 V start current settles after about 4 s; the
/// rotation rate is taken to rise linearly over it [INF].
const SPIN_UP_S: f64 = 4.0;

/// [INF] The actuator/housing modes: (Hz, Q, weight). The tones are fixed
/// ([R] Roush); IBM saw activity from 100 Hz to 1 kHz and a resonance
/// near 2 kHz. The 6.2 kHz mode is a short, bright tick.
const MODES: [(f64, f64, f64); 4] = [(900.0, 8.0, 0.6), (2100.0, 20.0, 1.0), (3400.0, 25.0, 0.5), (6200.0, 10.0, 0.35)];
/// [INF] A click's scale: a 100-cylinder seek's reversal peaks near
/// -17.5 dBFS (0.05 first peaked at 0.68 of full scale in a real boot,
/// louder than the IIgs). Independent of IDLE_RMS.
const CLICK_GAIN: f64 = 0.0075;
/// [INF] A position-mode (one-cylinder) seek's tick, against a full step.
const TICK: f64 = 0.2;
/// The idle spindle's RMS (about -52 dBFS, 34 dB under a reversal): 45 dBA
/// at a foot has no digital equivalent, so this is a setting. It was 0.01
/// (-40 dBFS); 12 dB lower [INF: Maddy's ear, 2026-10-25: the hum was "an
/// interesting vibe but a bit much"].
pub const IDLE_RMS: f64 = 0.0025;
/// [INF] Spindle components as multiples of the rotation rate, with
/// relative amplitudes: 1x, 2x, 3x (imbalance); a bearing's outer-race
/// tone, BPFO = (Nb/2)(1 - Bd/Pd) with 8 balls and Bd/Pd = 0.25, so 3x;
/// the motor's ripple at 12x (4 pole pairs, 3 phases).
const SPINDLE: [(f64, f64); 5] = [(1.0, 1.0), (2.0, 0.4), (3.0, 0.2), (3.0 * 1.0001, 0.15), (12.0, 0.1)];
/// [INF] Air noise, against the 1x tone.
const AIR: f64 = 0.05;
/// [INF] Bearing noise (the balls' rolling, broadband and bright, Roush's
/// "imperfections in the bearing"), against the 1x tone: band-passed
/// white noise around BEARING_HZ. With AIR it puts 2-8 kHz about 27 dB
/// under the idle RMS: quiet, but it is what the ear hears of an idle
/// drive (A-weighting takes 26 dB off the 61 Hz hum).
const BEARING: f64 = 0.12;
const BEARING_HZ: (f64, f64) = (4000.0, 0.8);
/// [INF] The impact in each kick ([R] Roush: arm modes are "excited
/// whenever the rotary actuated arm comes to a sudden stop"; the dense
/// high modes the bank doesn't hold): band-passed noise (BURST_HZ: centre,
/// Q) whose envelope jumps by BURST x the kick's strength and decays with
/// BURST_TAU, so it is over (-30 dB) before half a millisecond.
const BURST: f64 = 4.0;
const BURST_HZ: (f64, f64) = (7000.0, 0.7);
const BURST_TAU: f64 = 0.00012;
/// [INF] No two seeks alike: each kick's strength varies by up to
/// +-JITTER, and each seek retunes every mode by up to +-DETUNE (the
/// arm's position and temperature move them a little).
const JITTER: f64 = 0.015;
const DETUNE: f64 = 0.01;
/// The generators' seeds: fixed, so every target renders the same bits.
const SEED: u32 = 0x2545_F491;

struct Mode {
    a1: f64,
    a2: f64,
    w: f64,
    y1: f64,
    y2: f64,
}

impl Mode {
    /// A resonator at `f` Hz with quality `q`, weight `w`.
    fn new(f: f64, q: f64, w: f64) -> Mode {
        let mut m = Mode { a1: 0.0, a2: 0.0, w, y1: 0.0, y2: 0.0 };
        m.tune(f, q);
        m
    }

    /// Move the resonance, keeping the ring's state.
    fn tune(&mut self, f: f64, q: f64) {
        let r = fmath::exp64(-std::f64::consts::PI * f / (q * FS));
        self.a1 = 2.0 * r * fmath::cos64(std::f64::consts::TAU * f / FS);
        self.a2 = -r * r;
    }

    fn step(&mut self, x: f64) -> f64 {
        let y = self.a1 * self.y1 + self.a2 * self.y2 + x;
        self.y2 = self.y1;
        self.y1 = y;
        self.w * y
    }
}

/// A seeded xorshift32: the same numbers on every target.
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(seed: u32) -> Rng {
        Rng(seed.max(1))
    }

    /// Uniform in [-1, 1).
    pub(crate) fn next(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f64 / (1u32 << 23) as f64 - 1.0
    }
}

/// An RBJ band-pass biquad (constant 0 dB peak gain), direct form I.
pub(crate) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    pub(crate) fn band_pass(f: f64, q: f64) -> Biquad {
        let w = std::f64::consts::TAU * f / FS;
        let al = fmath::sin64(w) / (2.0 * q);
        let a0 = 1.0 + al;
        Biquad { b: [al / a0, 0.0, -al / a0], a: [-2.0 * fmath::cos64(w) / a0, (1.0 - al) / a0], x: [0.0; 2], y: [0.0; 2] }
    }

    pub(crate) fn step(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// A kick: its tick, strength, and the seek's mode tuning when it is a
/// seek's first.
type Kick = (u64, f64, Option<[f64; MODES.len()]>);

pub struct Acoustic {
    /// Kicks not yet rendered.
    kicks: Vec<Kick>,
    modes: Vec<Mode>,
    /// Per-seek variation (strength and tuning).
    vary: Rng,
    /// The impact's noise, its band, its envelope and the envelope's
    /// decay per sample.
    burst: (Rng, Biquad, f64, f64),
    /// The bearings' noise and its band.
    bearing: (Rng, Biquad),
    /// Spin-up starts here (None: spinning since before time began).
    spin_from: Option<u64>,
    phases: [f64; 5],
    noise: (u32, f64),
    spindle_on: bool,
    /// The spindle's 1x amplitude for IDLE_RMS.
    a1: f64,
    /// Where it's heard from, the path there, and the path's gain (the
    /// idle drive at IDLE_RMS in every place).
    place: Place,
    path: Path,
    path_gain: f64,
    pub gain: f64,
}

impl Default for Acoustic {
    fn default() -> Self {
        Self::new()
    }
}

impl Acoustic {
    /// The drive, heard from the default place (the 40SC on the desk).
    pub fn new() -> Acoustic {
        Acoustic::with_place(Place::default())
    }

    /// The drive, heard from `place`.
    pub fn with_place(place: Place) -> Acoustic {
        let mut a = Acoustic::bare();
        a.set_place(place);
        a
    }

    /// Hear the drive from `place` from now on (the path starts quiet).
    pub fn set_place(&mut self, place: Place) {
        self.place = place;
        self.path_gain = path_gain(place);
        self.path = Path::new(place);
    }

    pub fn place(&self) -> Place {
        self.place
    }

    /// The source alone, heard bare.
    fn bare() -> Acoustic {
        let modes = MODES.iter().map(|&(f, q, w)| Mode::new(f, q, w)).collect();
        // RMS of the sines plus the noises': sqrt(sum a^2/2 + n^2/3 +
        // the bearing's: white's 1/3 through the band, about pi f/(Q FS)).
        let bearing = BEARING * BEARING / 3.0 * std::f64::consts::PI * BEARING_HZ.0 / (BEARING_HZ.1 * FS);
        let p: f64 = SPINDLE.iter().map(|(_, a)| a * a / 2.0).sum::<f64>() + AIR * AIR / 3.0 + bearing;
        Acoustic {
            kicks: Vec::new(), modes, vary: Rng::new(SEED),
            burst: (Rng::new(SEED ^ 0x9E37_79B9), Biquad::band_pass(BURST_HZ.0, BURST_HZ.1), 0.0, fmath::exp64(-1.0 / (BURST_TAU * FS))),
            bearing: (Rng::new(SEED ^ 0x85EB_CA6B), Biquad::band_pass(BEARING_HZ.0, BEARING_HZ.1)),
            spin_from: None, phases: [0.0; 5], noise: (0x1234_5678, 0.0), spindle_on: true, a1: IDLE_RMS / p.sqrt(), place: Place::Bare, path: Path::new(Place::Bare), path_gain: 1.0, gain: 1.0 }
    }

    /// The spindle on or off (its tones and noise); seeks are unaffected.
    pub fn set_spindle(&mut self, on: bool) {
        self.spindle_on = on;
    }

    /// A mechanism event, to be heard at its time.
    pub fn push(&mut self, e: Event) {
        match e {
            Event::Seek(s) => {
                let tune = std::array::from_fn(|_| 1.0 + DETUNE * self.vary.next());
                for (n, (t, k)) in kicks(&s).into_iter().enumerate() {
                    let k = k * (1.0 + JITTER * self.vary.next());
                    self.kicks.push((t, k, (n == 0).then_some(tune)));
                }
            }
            Event::SpinUp(from, _) => self.spin_from = Some(from),
            Event::HeadSwitch(_) => {} // electronic: silent
        }
    }

    /// The rotation rate at tick `t`.
    pub fn spindle_hz(&self, t: f64) -> f64 {
        match self.spin_from {
            Some(s) if t < s as f64 => 0.0,
            Some(s) => SPINDLE_HZ * ((t - s as f64) / (SPIN_UP_S * TICKS_PER_SECOND as f64)).min(1.0),
            None => SPINDLE_HZ,
        }
    }

    /// Add the drive's sound to `out`, whose sample i is at tick
    /// t0 + i x (ticks a sample).
    pub fn render(&mut self, out: &mut [f32], t0: f64) {
        self.kicks.sort_by_key(|k| k.0);
        let mut k = 0;
        for (i, o) in out.iter_mut().enumerate() {
            let t = t0 + i as f64 * TICKS_PER_SAMPLE;
            // Kicks due by this sample's tick (to the nearest sample).
            let mut x = 0.0;
            while k < self.kicks.len() && (self.kicks[k].0 as f64) < t + TICKS_PER_SAMPLE / 2.0 {
                let (_, strength, tune) = self.kicks[k];
                if let Some(tune) = tune {
                    for ((m, &(f, q, _)), d) in self.modes.iter_mut().zip(&MODES).zip(tune) { m.tune(f * d, q); }
                }
                x += strength;
                self.burst.2 += BURST * strength;
                k += 1;
            }
            let mut v: f64 = self.modes.iter_mut().map(|m| m.step(x)).sum();
            // The impact: noise under its envelope, straight to the air.
            let noise = self.burst.0.next();
            v += self.burst.2 * self.burst.1.step(noise);
            self.burst.2 *= self.burst.3;
            v *= CLICK_GAIN * self.a1 / IDLE_RMS; // = CLICK_GAIN / sqrt(p): not IDLE_RMS's
            if self.spindle_on {
                let fr = self.spindle_hz(t);
                let scale = fr / SPINDLE_HZ;
                for (n, &(mult, a)) in SPINDLE.iter().enumerate() {
                    self.phases[n] = (self.phases[n] + std::f64::consts::TAU * mult * fr / FS) % std::f64::consts::TAU;
                    v += self.a1 * a * scale * fmath::sin64(self.phases[n]);
                }
                // Air: white noise through a one-pole low-pass, at speed.
                self.noise.0 = self.noise.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = (self.noise.0 >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0;
                self.noise.1 += 0.2 * (white - self.noise.1);
                v += self.a1 * AIR * scale * self.noise.1 * 1.7;
                let b = self.bearing.0.next();
                v += self.a1 * BEARING * scale * self.bearing.1.step(b);
            }
            *o += (self.path.process(v) * self.path_gain * self.gain) as f32;
        }
        self.kicks.drain(..k);
    }
}

/// The gain that brings the idle drive heard from `place` to the bare
/// drive's level: the RMS of a second of the idle source through the path
/// against the source's own (the first 0.3 s skipped, while the reverb
/// fills).
fn path_gain(place: Place) -> f64 {
    if place == Place::Bare {
        return 1.0;
    }
    let mut src = vec![0.0f32; FS as usize];
    Acoustic::bare().render(&mut src, 0.0);
    let mut path = Path::new(place);
    let heard: Vec<f64> = src.iter().map(|&v| path.process(v as f64)).collect();
    let skip = (FS * 0.3) as usize;
    let rms = |x: &mut dyn Iterator<Item = f64>| x.map(|v| v * v).sum::<f64>();
    let (a, b) = (rms(&mut src[skip..].iter().map(|&v| v as f64)), rms(&mut heard[skip..].iter().copied()));
    (a / b).sqrt()
}

/// [R] A seek's current steps and their sizes (the jerk excites the
/// modes): the start, the reversal (twice the step) or, coasting, the
/// accelerate's end and the decelerate's start, and the stop. One cylinder
/// is position mode: a soft tick.
fn kicks(s: &Seek) -> Vec<(u64, f64)> {
    if s.cylinders <= 1 {
        return vec![(s.start, TICK)];
    }
    if s.cylinders < 273 {
        vec![(s.start, 1.0), (s.decel, 2.0), (s.stop, 1.0)]
    } else {
        vec![(s.start, 1.0), (s.start + accel_time(), 1.0), (s.decel, 1.0), (s.stop, 1.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scsi::mech::seek_event;
    use crate::scsi::room::Place;

    const T0: u64 = 1_000_000;

    /// The sound of one seek of `d` from T0, the spindle off: 60 ms from
    /// T0 - 1 ms, and the tick of sample 0.
    fn seek_sound(d: u32) -> (Vec<f32>, f64) {
        let mut a = Acoustic::with_place(Place::Bare);
        a.set_spindle(false);
        a.push(Event::Seek(seek_event(T0, d)));
        let t0 = T0 as f64 - TICKS_PER_SECOND as f64 / 1000.0;
        let mut out = vec![0.0; (FS * 0.06) as usize];
        a.render(&mut out, t0);
        (out, t0)
    }

    /// Onsets, in ms from T0 (mailbox #40's rule, fixed before it ran):
    /// the band is the third difference (so the short 6.2 kHz tick
    /// dominates); its energy in 0.1 ms windows; an onset is a window with
    /// at least twice the previous window's energy and at least 2% of the
    /// peak window's, then 0.3 ms refractory. The time is the window's
    /// first sample above half the window's own peak.
    fn onsets(out: &[f32], t0: f64) -> Vec<f64> {
        let band: Vec<f64> = out.windows(4).map(|w| (w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]) as f64).collect();
        let win = (FS * 0.0001).round() as usize;
        let energy: Vec<f64> = band.chunks(win).map(|c| c.iter().map(|v| v * v).sum()).collect();
        let peak = energy.iter().cloned().fold(0.0, f64::max);
        let refractory = (0.0003 / 0.0001) as usize;
        let mut found = Vec::new();
        let mut hold = 0;
        for i in 1..energy.len() {
            if hold > 0 { hold -= 1; continue; }
            if energy[i] >= 2.0 * energy[i - 1] && energy[i] >= 0.02 * peak {
                let c = &band[i * win..((i + 1) * win).min(band.len())];
                let top = c.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                let j = c.iter().position(|v| v.abs() >= 0.5 * top).unwrap_or(0);
                let t = t0 + (i * win + j + 2) as f64 * TICKS_PER_SAMPLE;
                found.push((t - T0 as f64) * 1000.0 / TICKS_PER_SECOND as f64);
                hold = refractory;
            }
        }
        found
    }

    fn assert_near(got: &[f64], want: &[f64], d: u32) {
        assert_eq!(got.len(), want.len(), "d={d}: {got:?} vs {want:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() <= 0.1, "d={d}: {got:?} vs {want:?}");
        }
    }

    #[test]
    fn acoustic_clicks_land_at_the_current_steps() {
        // #39.1
        let (o, t) = seek_sound(100);
        assert_near(&onsets(&o, t), &[0.0, 4.47, 8.93], 100);
        let (o, t) = seek_sound(10);
        assert_near(&onsets(&o, t), &[0.0, 1.41, 2.82], 10);
        let (o, t) = seek_sound(833);
        assert_near(&onsets(&o, t), &[0.0, 7.38, 22.51, 29.89], 833);
        let (o, t) = seek_sound(1);
        assert_near(&onsets(&o, t), &[0.0], 1);
        let peak = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
        let (one, _) = seek_sound(1);
        let (hundred, _) = seek_sound(100);
        let first = &hundred[..(FS * 0.004) as usize]; // before the reversal
        assert!(20.0 * (peak(first) / peak(&one)).log10() >= 12.0, "a position-mode tick is soft");
    }

    /// The frequency of the strongest spectral peak (a DFT over 200 Hz to
    /// 10 kHz in 10 Hz steps).
    fn peak_hz(x: &[f32]) -> f64 {
        (20..1000).map(|k| {
            let f = k as f64 * 10.0;
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &v) in x.iter().enumerate() {
                let p = std::f64::consts::TAU * f * n as f64 / FS;
                re += v as f64 * p.cos();
                im += v as f64 * p.sin();
            }
            (f, re * re + im * im)
        }).fold((0.0, 0.0), |m, c| if c.1 > m.1 { c } else { m }).0
    }

    /// A regression pin, not a claim about the sound (lead's ruling on
    /// #39.2: dropped as a prediction; the verifier showed this is true by
    /// construction of a fixed linear bank). Every peak of a seek's free
    /// ring after the stop within 20 dB of the strongest lies within 2% of
    /// one of the bank's modes, for every length: the bank stays linear
    /// with fixed modes. (Which mode is loudest isn't fixed, and was #39.2's
    /// failed proxy: 2,100 vs 820 Hz over the seek, 2,100 vs 900 Hz after
    /// the stop; mailbox #39-#41.)
    #[test]
    fn acoustic_regression_pin_the_bank_rings_only_at_its_modes() {
        for d in [2, 10, 100, 272, 273, 500, 833] {
            let (o, t0) = seek_sound(d);
            let stop = seek_event(T0, d).stop as f64;
            let at = |ms: f64| ((stop + ms * TICKS_PER_SECOND as f64 / 1000.0 - t0) / TICKS_PER_SAMPLE) as usize;
            let x = &o[at(0.5)..at(12.0)];
            // (A Hann window: a rectangle's -13 dB sidelobes would read as
            // peaks inside the 20 dB band.)
            let len = x.len() as f64;
            let spec: Vec<(f64, f64)> = (20..1000).map(|k| {
                let f = k as f64 * 10.0;
                let (mut re, mut im) = (0.0, 0.0);
                for (n, &v) in x.iter().enumerate() {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / len).cos();
                    let p = std::f64::consts::TAU * f * n as f64 / FS;
                    re += w * v as f64 * p.cos();
                    im += w * v as f64 * p.sin();
                }
                (f, re * re + im * im)
            }).collect();
            let top = spec.iter().fold(0.0f64, |m, c| m.max(c.1));
            for w in spec.windows(3) {
                let (f, p) = w[1];
                if p > w[0].1 && p >= w[2].1 && p >= top / 100.0 {
                    assert!(MODES.iter().any(|&(m, _, _)| (f - m).abs() <= 0.02 * m), "d={d}: a peak at {f} Hz");
                }
            }
        }
    }

    #[test]
    fn acoustic_the_reversal_is_louder_than_the_start() {
        // #39.3
        let (o, _) = seek_sound(100);
        let ms = |m: f64| ((m + 1.0) * FS / 1000.0) as usize;
        let peak = |r: std::ops::Range<usize>| o[r].iter().fold(0f32, |m, x| m.max(x.abs()));
        let start = peak(ms(0.0)..ms(4.4));
        let rev = peak(ms(4.47)..ms(8.9));
        assert!(20.0 * (rev / start).log10() >= 3.0, "{start} {rev}");
    }

    fn fundamental(x: &[f32]) -> f64 {
        // Strongest component 20-200 Hz, 0.05 Hz steps.
        (400..4000).map(|k| {
            let f = k as f64 * 0.05;
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &v) in x.iter().enumerate().step_by(4) {
                let p = std::f64::consts::TAU * f * n as f64 / FS;
                re += v as f64 * p.cos();
                im += v as f64 * p.sin();
            }
            (f, re * re + im * im)
        }).fold((0.0, 0.0), |m, c| if c.1 > m.1 { c } else { m }).0
    }

    #[test]
    fn acoustic_the_spindle_sits_at_the_rotation_rate_and_its_idle_level() {
        // #39.4, #39.6
        let mut a = Acoustic::new();
        let mut out = vec![0.0; (FS * 1.0) as usize];
        a.render(&mut out, 0.0);
        let f = fundamental(&out);
        assert!((f - 61.03).abs() <= 0.5, "{f}");
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        assert!((rms - IDLE_RMS).abs() <= 0.15 * IDLE_RMS, "{rms}");
    }

    #[test]
    fn acoustic_spin_up_reaches_speed_in_four_seconds() {
        // #39.5: the detected fundamental first reaches 59 Hz at 4 s +- 0.5.
        let mut a = Acoustic::new();
        a.push(Event::SpinUp(0, 15 * TICKS_PER_SECOND));
        let window = (FS * 0.5) as usize;
        let mut reached = None;
        for w in 0..16 {
            let mut out = vec![0.0; window];
            a.render(&mut out, w as f64 * 0.5 * TICKS_PER_SECOND as f64);
            if reached.is_none() && fundamental(&out) >= 59.0 { reached = Some((w + 1) as f64 * 0.5); }
        }
        let s = reached.expect("never reached 59 Hz");
        assert!((s - 4.0).abs() <= 0.5, "{s} s");
    }

    /// Maddy, 2026-10-25: the hum was "a bit much". A 100-cylinder
    /// seek's reversal stands 34 dB over the idle hum (22 dB before).
    /// The click's peak was 0.134 (the bank alone); the impact burst
    /// (BURST) lands on the start and the reversal and lifts it to 0.142
    /// (+0.5 dB), so the gap is 34.9 dB. (The per-seek jitter alone moves
    /// it under 0.002: this seed's first seek.)
    #[test]
    fn acoustic_the_hum_sits_34_db_under_a_reversal_and_the_click_is_unchanged() {
        let (o, _) = seek_sound(100);
        let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
        let mut a = Acoustic::new();
        let mut out = vec![0.0; FS as usize];
        a.render(&mut out, 0.0);
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let db = 20.0 * (peak / rms).log10();
        assert!((peak - 0.142).abs() <= 0.002, "click level: {peak}");
        assert!((db - 34.9).abs() <= 0.5, "reversal over hum: {db} dB");
    }

    /// The sound of `seeks` (start tick, cylinders), the spindle off,
    /// `secs` long from T0 - 1 ms.
    fn seeks_sound(seeks: &[(u64, u32)], secs: f64) -> Vec<f32> {
        let mut a = Acoustic::with_place(Place::Bare);
        a.set_spindle(false);
        for &(t, d) in seeks { a.push(Event::Seek(seek_event(t, d))); }
        let mut out = vec![0.0; (FS * secs) as usize];
        a.render(&mut out, T0 as f64 - TICKS_PER_SECOND as f64 / 1000.0);
        out
    }

    /// Same events, same samples: no state outside the events and a
    /// seeded integer generator (desktop and web agree bit for bit).
    #[test]
    fn acoustic_is_deterministic() {
        let seeks = [(T0, 100), (T0 + TICKS_PER_SECOND / 5, 100), (T0 + TICKS_PER_SECOND / 2, 833)];
        let (a, b) = (seeks_sound(&seeks, 1.0), seeks_sound(&seeks, 1.0));
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
        let idle = [Acoustic::new(), Acoustic::new()].map(|mut a| { let mut o = vec![0.0; 4410]; a.render(&mut o, 0.0); o });
        assert!(idle[0].iter().zip(&idle[1]).all(|(x, y)| x.to_bits() == y.to_bits()));
    }

    /// Two identical seeks don't sound identical (tiny per-seek amplitude
    /// and mode-tuning variation), but nearly so.
    #[test]
    fn acoustic_repeated_seeks_vary_a_little() {
        let gap = TICKS_PER_SECOND / 5;
        let o = seeks_sound(&[(T0, 100), (T0 + gap, 100)], 0.3);
        let n = (FS * 0.04) as usize;
        let at = (FS / 5.0) as usize;
        let (x, y) = (&o[..n], &o[at..at + n]);
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(p, q)| *p as f64 * *q as f64).sum::<f64>();
        let corr = dot(x, y) / (dot(x, x) * dot(y, y)).sqrt();
        assert!(corr < 0.999, "identical: {corr}");
        assert!(corr > 0.8, "not the same seek any more: {corr}");
    }

    /// Each kick carries a short band-limited noise burst (the impact):
    /// energy where no mode rings (9-14 kHz) in the kick's first
    /// millisecond, gone by the time the ring is measured (0.5 ms).
    #[test]
    fn acoustic_kicks_carry_a_short_noise_burst() {
        let (o, _) = seek_sound(100);
        let band = |x: &[f32]| {
            let len = x.len() as f64;
            (90..140).map(|k| {
                let f = k as f64 * 100.0;
                let (mut re, mut im) = (0.0, 0.0);
                for (n, &v) in x.iter().enumerate() {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / len).cos();
                    let p = std::f64::consts::TAU * f * n as f64 / FS;
                    re += w * v as f64 * p.cos();
                    im += w * v as f64 * p.sin();
                }
                re * re + im * im
            }).sum::<f64>()
        };
        let ms = |m: f64| ((m + 1.0) * FS / 1000.0) as usize;
        let attack = band(&o[ms(-0.2)..ms(0.8)]);
        let later = band(&o[ms(1.0)..ms(2.0)]);
        let total: f64 = o[ms(-0.2)..ms(0.8)].iter().map(|v| (*v as f64).powi(2)).sum();
        // The bank's impulse alone puts 0.021 of the attack here (its
        // own first sample is broadband); the burst at least doubles it.
        assert!(attack / total >= 0.05, "the burst is missing: {:e}", attack / total);
        assert!(attack > 30.0 * later, "the burst outlasts the attack: {attack:e} vs {later:e}");
    }

    /// The RMS of `x` between `lo` and `hi` Hz (Hann-windowed DFT, 50 Hz
    /// bins, Parseval-scaled).
    fn band_rms(x: &[f32], lo: f64, hi: f64) -> f64 {
        let len = x.len() as f64;
        let mut p = 0.0;
        let mut f = lo;
        while f < hi {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &v) in x.iter().enumerate() {
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / len).cos();
                let ph = std::f64::consts::TAU * f * n as f64 / FS;
                re += w * v as f64 * ph.cos();
                im += w * v as f64 * ph.sin();
            }
            // |X|^2 per bin -> power: 2|X|^2 / (N^2 * 0.375) per FS/N Hz.
            p += 2.0 * (re * re + im * im) / (len * len * 0.375) * (50.0 / (FS / len));
            f += 50.0;
        }
        p.sqrt()
    }

    /// Under the hum, the bare spindle's broadband noise (the platters'
    /// air and the bearings): 2-8 kHz sits 20-35 dB under the idle RMS.
    /// (In the 40SC on the desk, the case takes it to about -47 dB.)
    #[test]
    fn acoustic_the_spindle_has_broadband_air_and_bearing_noise_under_the_hum() {
        let mut a = Acoustic::with_place(Place::Bare);
        let mut out = vec![0.0; (FS * 0.25) as usize];
        a.render(&mut out, 0.0);
        let db = 20.0 * (band_rms(&out, 2000.0, 8000.0) / IDLE_RMS).log10();
        assert!((-35.0..=-20.0).contains(&db), "2-8 kHz at {db:.1} dB re the idle RMS");
    }

    /// Every place hears the idle drive at IDLE_RMS (Maddy's level for
    /// the hum is the level at her ear, wherever the box is); the clicks
    /// follow the path. The default place is the 40SC on the desk.
    #[test]
    fn acoustic_every_place_hears_the_idle_drive_at_the_idle_level() {
        assert_eq!(Acoustic::new().place(), Place::Desk);
        for place in Place::ALL {
            let mut a = Acoustic::with_place(place);
            let mut out = vec![0.0; FS as usize];
            a.render(&mut out, 0.0);
            let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
            assert!((rms - IDLE_RMS).abs() <= 0.1 * IDLE_RMS, "{place:?}: {rms}");
        }
    }

    /// Through a place, a seek is still deterministic, and its sound
    /// lasts longer than the bare drive's (the room answers).
    #[test]
    fn acoustic_a_place_carries_the_seek_and_rings_after_it() {
        let render = |place| {
            let mut a = Acoustic::with_place(place);
            a.set_spindle(false);
            a.push(Event::Seek(seek_event(T0, 100)));
            let mut out = vec![0.0; (FS * 0.3) as usize];
            a.render(&mut out, T0 as f64);
            out
        };
        let late = |o: &[f32]| o[(FS * 0.06) as usize..].iter().map(|&v| (v as f64).powi(2)).sum::<f64>();
        let (bare, desk) = (render(Place::Bare), render(Place::Desk));
        assert!(desk.iter().zip(render(Place::Desk)).all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(late(&desk) > 100.0 * late(&bare), "desk {:e} bare {:e}", late(&desk), late(&bare));
    }
}

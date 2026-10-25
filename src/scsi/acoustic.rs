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
//!   soft tick.
//! - **Spindle** ([QPM] 3,662 rpm = 61.03 Hz): the rotation rate and its
//!   harmonics (imbalance), a ball-bearing tone, the motor's torque
//!   ripple and a little air noise, all following the rotation rate as it
//!   spins up. The geometry behind the bearing and motor tones isn't in
//!   the manual: [INF].
//!
//! The drive is a box beside the computer, so this is mixed into the
//! host's output after the IIgs's own audio stage, not through it.

use super::mech::{accel_time, Event, Seek};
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

struct Mode {
    a1: f64,
    a2: f64,
    w: f64,
    y1: f64,
    y2: f64,
}

pub struct Acoustic {
    /// Kicks not yet rendered: (tick, strength).
    kicks: Vec<(u64, f64)>,
    modes: Vec<Mode>,
    /// Spin-up starts here (None: spinning since before time began).
    spin_from: Option<u64>,
    phases: [f64; 5],
    noise: (u32, f64),
    spindle_on: bool,
    /// The spindle's 1x amplitude for IDLE_RMS.
    a1: f64,
    pub gain: f64,
}

impl Default for Acoustic {
    fn default() -> Self {
        Self::new()
    }
}

impl Acoustic {
    pub fn new() -> Acoustic {
        let modes = MODES.iter().map(|&(f, q, w)| {
            let r = fmath::exp64(-std::f64::consts::PI * f / (q * FS));
            let th = std::f64::consts::TAU * f / FS;
            Mode { a1: 2.0 * r * fmath::cos64(th), a2: -r * r, w, y1: 0.0, y2: 0.0 }
        }).collect();
        // RMS of the sines plus the noise's: sqrt(sum a^2/2 + n^2/3).
        let p: f64 = SPINDLE.iter().map(|(_, a)| a * a / 2.0).sum::<f64>() + AIR * AIR / 3.0;
        Acoustic { kicks: Vec::new(), modes, spin_from: None, phases: [0.0; 5], noise: (0x1234_5678, 0.0), spindle_on: true, a1: IDLE_RMS / p.sqrt(), gain: 1.0 }
    }

    /// The spindle on or off (its tones and noise); seeks are unaffected.
    pub fn set_spindle(&mut self, on: bool) {
        self.spindle_on = on;
    }

    /// A mechanism event, to be heard at its time.
    pub fn push(&mut self, e: Event) {
        match e {
            Event::Seek(s) => self.kicks.extend(kicks(&s)),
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
                x += self.kicks[k].1;
                k += 1;
            }
            let mut v = 0.0;
            for m in &mut self.modes {
                let y = m.a1 * m.y1 + m.a2 * m.y2 + x;
                m.y2 = m.y1;
                m.y1 = y;
                v += m.w * y;
            }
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
            }
            *o += (v * self.gain) as f32;
        }
        self.kicks.drain(..k);
    }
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

    const T0: u64 = 1_000_000;

    /// The sound of one seek of `d` from T0, the spindle off: 60 ms from
    /// T0 - 1 ms, and the tick of sample 0.
    fn seek_sound(d: u32) -> (Vec<f32>, f64) {
        let mut a = Acoustic::new();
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
    /// seek's reversal stands 34 dB over the idle hum (22 dB before),
    /// and the click itself is where it was (peak 0.134).
    #[test]
    fn acoustic_the_hum_sits_34_db_under_a_reversal_and_the_click_is_unchanged() {
        let (o, _) = seek_sound(100);
        let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
        assert!((peak - 0.1337).abs() <= 0.002, "click level: {peak}");
        let mut a = Acoustic::new();
        let mut out = vec![0.0; FS as usize];
        a.render(&mut out, 0.0);
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let db = 20.0 * (peak / rms).log10();
        assert!((db - 34.3).abs() <= 0.5, "reversal over hum: {db} dB");
    }
}

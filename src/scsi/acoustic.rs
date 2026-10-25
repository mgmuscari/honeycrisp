//! What the drive sounds like: the ProDrive 40S's seeks and spindle, from
//! the mechanism's events (scsi::mech), at the host's sample rate.
//!
//! docs/research/harddisk-drive.md §3, mailbox #20 and #39 (the
//! predictions this is measured against). Tags: [QPM] the ProDrive manual,
//! [R] the research's sources (Roush's acoustics primer; IBM's and
//! Seagate's patents), [INF] a free parameter, chosen here.
//!
//! - **Seeks, the force steps** ([R]): a fixed bank of damped resonators
//!   (the actuator, arm and housing modes) kicked at each step of the
//!   voice coil's current: the start (0 → +I), the reversal (+I → −I,
//!   twice the step) or, on a coasting seek, the accelerate's end and the
//!   decelerate's start, and the stop. The pitch never moves with seek
//!   length; only the kicks' spacing and strength do. A one-cylinder seek
//!   is position mode: one soft tick. Each step also carries a fraction
//!   of a millisecond of band-passed noise. The bank's decays are short
//!   (0.5-1.2 ms), so close steps fuse into one tick, not a tone.
//! - **Seeks, the play** [INF: Maddy's ear, 2026-10-25: "a geiger counter
//!   full of rocks", "slop in the armatures... they click and clunk more
//!   than they buzz"]: the head stack has free play on the arm (`Slop`).
//!   Each seek's current profile (accelerate, coast, decelerate, the
//!   settle's push back) drives the arm, and the stack, free in the play,
//!   crosses to the other face whenever the force reverses: it lags at
//!   the start, runs on at the reversal, and is pulled back at the
//!   settle. Where it meets a face is a contact, its strength the closing
//!   speed (1 for a full crossing under full current), its rebound a
//!   smaller contact (a rattle). Each contact is a click (bright
//!   band-passed noise, its band moved a little each time) and a clunk
//!   (the stack's mass, a low body at 320 Hz dying in a few ms). Short
//!   seeks don't cross the play (one tick from their steps); seeks of
//!   ten cylinders and more clunk, hardest after a reversal; whether a
//!   seek's start clunks depends on which face the last seek left the
//!   stack against, so a wandering head ticks irregularly.
//! - No two seeks are alike: each kick's strength and each seek's tuning
//!   vary by a percent or so [INF], from a seeded generator (the same bits
//!   on every target).
//! - **Spindle** ([QPM] 3,662 rpm = 61.03 Hz): the rotation rate and its
//!   harmonics (imbalance), a ball-bearing tone, the motor's torque
//!   ripple, a little air noise and the bearings' broadband rolling noise,
//!   all following the rotation rate as it spins up. The geometry behind
//!   the bearing and motor tones isn't in the manual: [INF].
//!
//! The drive is a box beside the computer, so this is mixed into the
//! host's output after the IIgs's own audio stage, not through it. It is
//! heard from a place (scsi::room: the 40SC's case, the air, the room;
//! by default the case under the desk), each trimmed to the bare drive's
//! loudness; the bank and its pins are the source's, heard bare.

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
/// near 2 kHz. The 6.2 kHz mode is a short, bright tick. The decays are
/// short, tau = Q/(pi f) of 0.5-1.2 ms [INF: Maddy's ear, 2026-10-25: a
/// busy drive is "a geiger counter full of rocks", not a buzz; with the
/// old Q of 8-25 (2.3-3 ms) close kicks merged into a tone]: Q 3.4, 6.6,
/// 8.5, 9.7 at the same frequencies.
const MODES: [(f64, f64, f64); 4] = [(900.0, 3.4, 0.6), (2100.0, 6.6, 1.0), (3400.0, 8.5, 0.5), (6200.0, 9.7, 0.35)];
/// [INF] The force steps' own share of a click (the coil's reaction
/// through the casting, ringing the bank), against the contacts'.
const ELASTIC: f64 = 0.1;
/// [INF] A click's scale: a 100-cylinder seek's loudest moment peaks near
/// -17 dBFS (0.05 first peaked at 0.68 of full scale in a real boot,
/// louder than the IIgs). Independent of IDLE_RMS. (0.0075 before the
/// play: raised so the loudest moment, now the reversal's clunk, stays
/// where Maddy set it, 0.142.)
const CLICK_GAIN: f64 = 0.0115;
/// [INF] A position-mode (one-cylinder) seek's tick, against a full step.
const TICK: f64 = 0.4;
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
/// [INF] The click: band-passed noise (BURST_HZ: centre, Q; the centre
/// moved +-BURST_SPREAD per contact, so each is a little different) whose
/// envelope jumps by BURST x the force step's strength, or CLICK x a
/// contact's, and decays with BURST_TAU: over (-30 dB) before half a
/// millisecond. ([R] Roush: arm modes are "excited whenever the rotary
/// actuated arm comes to a sudden stop"; these are the dense high modes
/// the bank doesn't hold.)
const BURST: f64 = 3.0;
const CLICK: f64 = 30.0;
const BURST_HZ: (f64, f64) = (5000.0, 0.6);
const BURST_SPREAD: f64 = 0.25;
const BURST_TAU: f64 = 0.00015;
/// [INF] The clunk: the head stack's mass on the pivot's play, a low-mid
/// body (Hz, Q: tau = Q/(pi f) = 3 ms) struck by each contact at CLUNK x
/// its strength.
const CLUNK_HZ: (f64, f64) = (320.0, 1.5);
const CLUNK: f64 = 0.35;
/// [INF: Maddy's ear, 2026-10-25: "there's slop in the armatures... they
/// click and clunk more than they buzz"] The actuator's backlash: free
/// play between the coil's arm and the head stack (pivot, flex). Free in
/// the play, the stack keeps its speed while the arm's acceleration
/// changes, so a force reversal sends it across the play to the other
/// face. In units where the full current accelerates the arm at 1 per
/// ms^2, the play takes T_CROSS_MS to cross from rest under it; a
/// contact's strength is the closing speed over T_CROSS_MS (1: a full
/// crossing under full force). The stack loses DAMP_PER_MS of its speed
/// in the play each ms (squeeze film, the flex) and leaves a face at
/// RESTITUTION of its speed (rattles, "full of rocks"); slower than
/// STICK it stays. After the stop the servo's settle pushes back
/// SETTLE of full current for SETTLE_MS (the arm's overshoot caught), so
/// arrivals tick softly. Position mode (one cylinder) runs at
/// POSITION_FORCE.
pub(crate) const T_CROSS_MS: f64 = 1.5;
const DAMP_PER_MS: f64 = 0.2;
const RESTITUTION: f64 = 0.35;
const STICK: f64 = 0.05;
const SETTLE: (f64, f64) = (0.5, 0.8);
const POSITION_FORCE: f64 = 0.3;
/// The play's simulation step, ms.
const DT_MS: f64 = 0.005;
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

    /// Take `other`'s coefficients, keeping this one's state.
    fn retune(&mut self, other: &Biquad) {
        self.b = other.b;
        self.a = other.a;
    }

    pub(crate) fn step(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Something that sounds: a force step (elastic: rings the bank) or a
/// contact across the play (click and clunk), at its tick, with the
/// seek's mode tuning when it is a seek's first.
#[derive(Clone, Copy, Debug)]
struct Kick {
    t: u64,
    elastic: f64,
    contact: f64,
    tune: Option<[f64; MODES.len()]>,
}

/// The head stack in the actuator's play: where it is (from -half to
/// +half, + toward the higher cylinders) and its speed, ms units.
pub(crate) struct Slop {
    x: f64,
    u: f64,
}

impl Default for Slop {
    fn default() -> Self {
        Self::new()
    }
}

impl Slop {
    /// At rest against the outer face [INF: parked at the outer stop].
    pub(crate) fn new() -> Slop {
        Slop { x: -Slop::half(), u: 0.0 }
    }

    fn half() -> f64 {
        T_CROSS_MS * T_CROSS_MS / 4.0
    }

    /// The force on the arm during `s`, `ms` after its start, in full
    /// currents, + toward the higher cylinders.
    fn force(s: &Seek, at: f64) -> f64 {
        let ms = |t: u64| (t - s.start) as f64 * 1000.0 / TICKS_PER_SECOND as f64;
        let (decel, stop) = (ms(s.decel), ms(s.stop));
        let accel_end = if s.cylinders < 273 { decel } else { ms(s.start + accel_time()) };
        let f = if at < accel_end {
            1.0
        } else if at < decel {
            0.0
        } else if at < stop {
            -1.0
        } else if at < stop + SETTLE.1 {
            SETTLE.0
        } else {
            0.0
        };
        let f = if s.cylinders <= 1 { f * POSITION_FORCE } else { f };
        if s.inward { f } else { -f }
    }

    /// Run the play through `s` (from its start until on track) and say
    /// where the stack met a face: (tick, strength).
    pub(crate) fn contacts(&mut self, s: &Seek) -> Vec<(u64, f64)> {
        let half = Slop::half();
        let end = (s.done - s.start) as f64 * 1000.0 / TICKS_PER_SECOND as f64;
        let mut out = Vec::new();
        let mut at = 0.0;
        while at < end {
            // In the arm's frame the free stack accelerates against it.
            let a = -Slop::force(s, at);
            self.u += a * DT_MS - DAMP_PER_MS * self.u * DT_MS;
            self.x += self.u * DT_MS;
            at += DT_MS;
            let face = if self.x >= half { 1.0 } else if self.x <= -half { -1.0 } else { continue };
            self.x = face * half;
            if self.u * face <= 0.0 { continue; } // leaving the face
            let speed = self.u.abs();
            if speed >= STICK * T_CROSS_MS {
                let tick = s.start + (at * TICKS_PER_SECOND as f64 / 1000.0) as u64;
                out.push((tick, speed / T_CROSS_MS));
            }
            self.u = if speed * RESTITUTION >= STICK * T_CROSS_MS { -self.u * RESTITUTION } else { 0.0 };
        }
        out
    }
}

pub struct Acoustic {
    /// Kicks not yet rendered.
    kicks: Vec<Kick>,
    modes: Vec<Mode>,
    /// Per-seek variation (strength and tuning).
    vary: Rng,
    /// The click's noise, its band, its envelope and the envelope's
    /// decay per sample.
    burst: (Rng, Biquad, f64, f64),
    /// The clunk.
    clunk: Mode,
    /// The actuator's play.
    slop: Slop,
    /// The bearings' noise and its band.
    bearing: (Rng, Biquad),
    /// Spin-up starts here (None: spinning since before time began).
    spin_from: Option<u64>,
    phases: [f64; 5],
    noise: (u32, f64),
    spindle_on: bool,
    /// The spindle's 1x amplitude for IDLE_RMS.
    a1: f64,
    /// Where it's heard from, the path there, and the path's gain (its
    /// loudness trim).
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
            clunk: Mode::new(CLUNK_HZ.0, CLUNK_HZ.1, 1.0), slop: Slop::new(),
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
                    self.kicks.push(Kick { t, elastic: k, contact: 0.0, tune: (n == 0).then_some(tune) });
                }
                for (t, u) in self.slop.contacts(&s) {
                    let u = u * (1.0 + JITTER * self.vary.next());
                    self.kicks.push(Kick { t, elastic: 0.0, contact: u, tune: None });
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
        self.kicks.sort_by_key(|k| k.t);
        let mut k = 0;
        for (i, o) in out.iter_mut().enumerate() {
            let t = t0 + i as f64 * TICKS_PER_SAMPLE;
            // Kicks due by this sample's tick (to the nearest sample).
            let (mut x, mut hit) = (0.0, 0.0);
            while k < self.kicks.len() && (self.kicks[k].t as f64) < t + TICKS_PER_SAMPLE / 2.0 {
                let kick = self.kicks[k];
                if let Some(tune) = kick.tune {
                    for ((m, &(f, q, _)), d) in self.modes.iter_mut().zip(&MODES).zip(tune) { m.tune(f * d, q); }
                }
                x += ELASTIC * kick.elastic;
                hit += kick.contact;
                self.burst.2 += BURST * kick.elastic + CLICK * kick.contact;
                if kick.contact > 0.0 {
                    let f = BURST_HZ.0 * (1.0 + BURST_SPREAD * self.vary.next());
                    let b = Biquad::band_pass(f, BURST_HZ.1);
                    self.burst.1.retune(&b);
                }
                k += 1;
            }
            let mut v: f64 = self.modes.iter_mut().map(|m| m.step(x)).sum();
            v += CLUNK * self.clunk.step(hit);
            // The click: noise under its envelope, straight to the air.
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

/// Each place's level trim, dB [INF: loudness-matched to bare,
/// 2026-10-25]: at one volume setting a busy drive (spindle on) measures
/// the same RMS above 150 Hz in every place as bare, within 1 dB
/// (acoustic_every_place_is_as_loud_as_the_bare_drive). The case and the
/// room change the sound, not its level. (Before, the places were matched
/// on the idle hum, which left the clicks under the desk ~23 dB quieter.)
fn trim_db(place: Place) -> f64 {
    match place {
        Place::Bare => 0.0,
        Place::Desk => -5.7,
        Place::Room => -5.7,
        Place::UnderDesk => -0.2,
    }
}

fn path_gain(place: Place) -> f64 {
    fmath::exp64(trim_db(place) * std::f64::consts::LN_10 / 20.0)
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

    /// What a seek of `d` from T0 should sound at, in ms: its current
    /// steps and its contacts across the play (from rest at the outer face).
    fn events_ms(d: u32) -> (Vec<f64>, Vec<(f64, f64)>) {
        let s = seek_event(T0, d);
        let steps = kicks(&s).iter().map(|k| ms_of(k.0, T0)).collect();
        let contacts = Slop::new().contacts(&s).iter().map(|&(t, u)| (ms_of(t, T0), u)).collect();
        (steps, contacts)
    }

    /// #39.1, restated for the play (Maddy, 2026-10-25): every onset is
    /// at a current step or a contact, and the strongest
    /// contact is heard where the play puts it. Before, the onsets were
    /// exactly the steps ([0, 4.47, 8.93] for 100 cylinders); the steps'
    /// own ticks are now quieter than the clunk that follows a reversal
    /// (a crossing of the play later), and some fall under the onset
    /// rule's 2%. A position-mode seek is one soft tick at its start.
    #[test]
    fn acoustic_clicks_land_at_the_current_steps_and_the_contacts() {
        for d in [1, 2, 10, 100, 273, 833] {
            let (o, t) = seek_sound(d);
            let found = onsets(&o, t);
            let (steps, contacts) = events_ms(d);
            // (A weak contact's first 0.1 ms window can fall under the
            // rule's 2% and its second pass: up to 0.25 ms late.)
            for f in &found {
                assert!(steps.iter().chain(contacts.iter().map(|c| &c.0)).any(|e| (-0.1..=0.25).contains(&(f - e))), "d={d}: onset at {f:.2} ms; steps {steps:?}, contacts {contacts:?}");
            }
            if let Some(&(at, _)) = contacts.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()) {
                assert!(found.iter().any(|f| (f - at).abs() <= 0.1), "d={d}: the clunk at {at:.2} ms unheard: {found:?}");
            }
        }
        let (o, t) = seek_sound(1);
        assert_near(&onsets(&o, t), &[0.0], 1);
        let peak = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
        let (one, _) = seek_sound(1);
        let (hundred, _) = seek_sound(100);
        assert!(20.0 * (peak(&hundred) / peak(&one)).log10() >= 12.0, "a position-mode tick is soft");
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
    /// the stop; mailbox #39-#41.) Since the play (2026-10-25) the source
    /// also clicks with noise after the stop (the settle's contact), so
    /// the pin holds the bank itself, struck at the seek's current steps.
    #[test]
    fn acoustic_regression_pin_the_bank_rings_only_at_its_modes() {
        for d in [2, 10, 100, 272, 273, 500, 833] {
            // The bank alone, struck at the seek's current steps (the
            // play's clicks are noise by design: they'd read as peaks).
            let s = seek_event(T0, d);
            let t0 = T0 as f64 - TICKS_PER_SECOND as f64 / 1000.0;
            let mut bank: Vec<Mode> = MODES.iter().map(|&(f, q, w)| Mode::new(f, q, w)).collect();
            let ks = kicks(&s);
            let o: Vec<f32> = (0..(FS * 0.06) as usize).map(|n| {
                let x: f64 = ks.iter().filter(|k| ((k.0 as f64 - t0) / TICKS_PER_SAMPLE).round() as usize == n).map(|k| k.1).sum();
                bank.iter_mut().map(|m| m.step(x)).sum::<f64>() as f32
            }).collect();
            let stop = s.stop as f64;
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
        // #39.4, #39.6 (the source: bare)
        let mut a = Acoustic::with_place(Place::Bare);
        let mut out = vec![0.0; (FS * 1.0) as usize];
        a.render(&mut out, 0.0);
        let f = fundamental(&out);
        assert!((f - 61.03).abs() <= 0.5, "{f}");
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        assert!((rms - IDLE_RMS).abs() <= 0.15 * IDLE_RMS, "{rms}");
    }

    /// A regression pin on a consequence, not a choice: matched to the
    /// bare drive's clicks, the 40SC under the desk hums about 5 dB over
    /// IDLE_RMS (0.0044): the case and the floor keep the low end the
    /// occlusion takes off the clicks. (Before the loudness match the
    /// places were matched on the hum instead.)
    #[test]
    fn acoustic_under_the_desk_the_hum_sits_5_db_over_the_bare_drives() {
        let mut a = Acoustic::with_place(Place::UnderDesk);
        let mut out = vec![0.0; (FS * 1.0) as usize];
        a.render(&mut out, 0.0);
        let rms = (out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let db = 20.0 * (rms / IDLE_RMS).log10();
        assert!((db - 5.0).abs() <= 1.0, "{db:+.1} dB ({rms})");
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
        let mut a = Acoustic::with_place(Place::Bare);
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

    /// Two identical seeks don't sound identical (per-seek strength and
    /// tuning, the click's noise and band), but their shapes match: the
    /// 1 ms envelopes correlate, the samples don't repeat.
    #[test]
    fn acoustic_repeated_seeks_vary_a_little() {
        let gap = TICKS_PER_SECOND / 5;
        let first = seek_event(T0, 100);
        let second = seek_event(T0 + gap, 100);
        let mut a = Acoustic::with_place(Place::Bare);
        a.set_spindle(false);
        a.push(Event::Seek(first));
        // The second from the same rest as the first (the play's state
        // is the same one, so only the variation differs).
        a.slop = Slop::new();
        a.push(Event::Seek(second));
        let mut o = vec![0.0; (FS * 0.3) as usize];
        a.render(&mut o, T0 as f64);
        let n = (FS * 0.04) as usize;
        let at = (FS / 5.0) as usize;
        let (x, y) = (&o[..n], &o[at..at + n]);
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(p, q)| p * q).sum::<f64>();
        let corr = |a: &[f64], b: &[f64]| dot(a, b) / (dot(a, a) * dot(b, b)).sqrt();
        let (xs, ys): (Vec<f64>, Vec<f64>) = (x.iter().map(|&v| v as f64).collect(), y.iter().map(|&v| v as f64).collect());
        assert!(corr(&xs, &ys) < 0.99, "identical samples: {}", corr(&xs, &ys));
        let env = |v: &[f64]| v.chunks((FS / 1000.0) as usize).map(|c| c.iter().map(|s| s * s).sum::<f64>().sqrt()).collect::<Vec<f64>>();
        let e = corr(&env(&xs), &env(&ys));
        assert!(e > 0.9, "not the same seek any more: envelopes {e}");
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
        // The bank's impulse alone put 0.021 of the attack here (its own
        // first sample is broadband); the burst at least doubles it.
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

    /// RMS above 150 Hz (a second-order high-pass): the loudness the
    /// places are matched on (examples/drivesound's).
    fn loudness(x: &[f32]) -> f64 {
        let w = std::f64::consts::TAU * 150.0 / FS;
        let (c, sn) = (w.cos(), w.sin());
        let al = sn / std::f64::consts::SQRT_2;
        let (b0, b1, b2) = ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0);
        let (a0, a1, a2) = (1.0 + al, -2.0 * c, 1.0 - al);
        let (mut x1, mut x2, mut y1, mut y2, mut sum) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &v in x {
            let v = v as f64;
            let y = (b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2) / a0;
            (x2, x1, y2, y1) = (x1, v, y1, y);
            sum += y * y;
        }
        (sum / x.len() as f64).sqrt()
    }

    /// At one volume setting every place is as loud as the bare drive
    /// (a busy drive, spindle on, RMS above 150 Hz), within 1 dB: the
    /// case and the room change the sound, not its level [INF:
    /// loudness-matched to bare, 2026-10-25]. The default place is under
    /// the desk (Maddy's pick, 2026-10-25).
    #[test]
    fn acoustic_every_place_is_as_loud_as_the_bare_drive() {
        assert_eq!(Acoustic::new().place(), Place::UnderDesk);
        let loud = |place| {
            let mut a = Acoustic::with_place(place);
            for s in busy(150, 11) { a.push(Event::Seek(s)); }
            let mut out = vec![0.0; (FS * 3.0) as usize];
            a.render(&mut out, T0 as f64);
            loudness(&out)
        };
        let bare = loud(Place::Bare);
        let dbs = [Place::Desk, Place::Room, Place::UnderDesk].map(|p| (p, 20.0 * (loud(p) / bare).log10()));
        eprintln!("MEASURE {dbs:?}");
        for (place, db) in dbs {
            assert!(db.abs() <= 1.0, "{place:?}: {db:+.2} dB re the bare drive");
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

    /// A busy drive (a copy, a boot): `n` seeks from a seeded draw, each
    /// after the last is on track plus rotational latency and a few
    /// blocks' transfer: mostly short (1-8 cylinders), some medium, a
    /// few long; directions as the head wanders.
    fn busy(n: usize, seed: u32) -> Vec<Seek> {
        let mut r = Rng::new(seed);
        let u = |r: &mut Rng| (r.next() + 1.0) / 2.0;
        let ms = |m: f64| (m * TICKS_PER_SECOND as f64 / 1000.0) as u64;
        let (mut t, mut cyl) = (T0, 400i64);
        (0..n).map(|_| {
            let p = u(&mut r);
            let d = if p < 0.6 { 1 + (u(&mut r) * 8.0) as i64 } else if p < 0.9 { 9 + (u(&mut r) * 110.0) as i64 } else { 120 + (u(&mut r) * 600.0) as i64 };
            let to = if (cyl + d < 834 && u(&mut r) < 0.5) || cyl - d < 0 { cyl + d } else { cyl - d };
            let s = Seek { inward: to > cyl, ..seek_event(t, d as u32) };
            cyl = to;
            t = s.done + ms(u(&mut r) * 16.4 + (1.0 + u(&mut r) * 7.0) * 0.47);
            s
        }).collect()
    }

    fn render_seeks(place: Place, seeks: &[Seek], secs: f64) -> Vec<f32> {
        let mut a = Acoustic::with_place(place);
        a.set_spindle(false);
        for &s in seeks { a.push(Event::Seek(s)); }
        let mut out = vec![0.0; (FS * secs) as usize];
        a.render(&mut out, T0 as f64);
        out
    }

    /// How far the most prominent spectral line between 200 Hz and 8 kHz
    /// stands over its neighbourhood (the median within +-25% of its
    /// frequency), in dB (Welch, 10 Hz steps), among lines within 30 dB
    /// of the loudest (a buzz must be heard): a buzz is a line; a broad
    /// body (a damped mode, the clunk) is not.
    fn tonality(x: &[f32]) -> (f64, f64) {
        // Welch: the power of 4096-sample Hann segments, averaged (one
        // segment's bins scatter too much: pure noise would show a 10 dB
        // "line" somewhere among 800 bins).
        let seg = 4096;
        let mut p = vec![0.0; 890];
        for c in x.chunks_exact(seg) {
            let w: Vec<f64> = c.iter().enumerate().map(|(n, &v)| v as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / seg as f64).cos())).collect();
            for (k, pk) in p.iter_mut().enumerate() {
                let f = (k + 10) as f64 * 10.0;
                let (mut re, mut im) = (0.0, 0.0);
                for (n, v) in w.iter().enumerate() {
                    let ph = std::f64::consts::TAU * f * n as f64 / FS;
                    re += v * ph.cos();
                    im += v * ph.sin();
                }
                *pk += re * re + im * im;
            }
        }
        let f = |i: usize| (i + 10) as f64 * 10.0;
        let loudest = p.iter().cloned().fold(0.0, f64::max);
        (0..p.len()).filter(|&i| (200.0..=8000.0).contains(&f(i)) && p[i] >= loudest * 1e-3).map(|i| {
            let mut near: Vec<f64> = (0..p.len()).filter(|&j| (f(j) - f(i)).abs() <= 0.25 * f(i) && j != i).map(|j| p[j]).collect();
            near.sort_by(|a, b| a.partial_cmp(b).unwrap());
            (10.0 * (p[i] / near[near.len() / 2]).log10(), f(i))
        }).fold((f64::MIN, 0.0), |m, c| if c.0 > m.0 { c } else { m })
    }

    /// The share of 1 ms windows within 30 dB of the loudest.
    fn busy_share(x: &[f32]) -> f64 {
        let win = (FS / 1000.0) as usize;
        let e: Vec<f64> = x.chunks(win).map(|c| c.iter().map(|&v| (v as f64).powi(2)).sum()).collect();
        let top = e.iter().cloned().fold(0.0, f64::max);
        e.iter().filter(|&&v| v > top * 1e-3).count() as f64 / e.len() as f64
    }

    /// Maddy, 2026-10-25: "a hard disk seeking quickly usually sounds
    /// more like a geiger counter full of rocks than buzzy". A busy
    /// drive is discrete ticks with near-silence between, and no line in
    /// its spectrum.
    #[test]
    fn acoustic_a_busy_drive_ticks_like_a_geiger_counter_not_a_buzz() {
        // Before (the bank at Q 8-25, no play): lines 16-17 dB over their
        // neighbourhood at 2.1 and 3.4 kHz, 0.64-0.68 of the time within
        // 30 dB of the loudest (seeds 7-9). After: lines 3-4 dB (none),
        // 0.40-0.47 (fifty seeks a second leave little room between; the
        // bound sits between the two, set after measuring both).
        for seed in [7, 8, 9] {
            let o = render_seeks(Place::Bare, &busy(60, seed), 1.0);
            let ((tone, at), share) = (tonality(&o), busy_share(&o));
            eprintln!("MEASURE seed {seed} tonality {tone:.1} dB at {at} Hz, busy share {share:.2}");
            assert!(tone <= 8.0, "seed {seed}: a line at {at} Hz {tone:.1} dB over its neighbourhood: a buzz");
            assert!(share <= 0.5, "seed {seed}: {share:.2} of the time within 30 dB of the loudest: no silence between ticks");
        }
    }

    /// The click is mostly the impact (broadband), not the ring: under
    /// a third of a long seek's energy lies within 10% of the bank's modes.
    #[test]
    fn acoustic_the_impact_dominates_the_ring() {
        let (o, _) = seek_sound(833);
        let len = o.len() as f64;
        let (mut modal, mut all) = (0.0, 0.0);
        for k in 20..1200 {
            let f = k as f64 * 10.0;
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &v) in o.iter().enumerate() {
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / len).cos();
                let ph = std::f64::consts::TAU * f * n as f64 / FS;
                re += w * v as f64 * ph.cos();
                im += w * v as f64 * ph.sin();
            }
            let p = re * re + im * im;
            all += p;
            if MODES.iter().any(|&(m, _, _)| (f - m).abs() <= 0.1 * m) { modal += p; }
        }
        eprintln!("MEASURE modal share {:.2}", modal / all);
        assert!(modal / all < 0.33, "the ring is {:.2} of the click", modal / all);
    }

    /// Short decays: 8 ms after a seek's last event (step or contact) the
    /// sound is 40 dB under its loudest millisecond (before: -30 dB for a
    /// two-cylinder seek; the bank rang 2-3 ms per e-fold).
    #[test]
    fn acoustic_a_click_dies_in_a_few_milliseconds() {
        for d in [2, 100, 833] {
            let (o, t0) = seek_sound(d);
            let (steps, contacts) = events_ms(d);
            let last = steps.iter().chain(contacts.iter().map(|c| &c.0)).cloned().fold(0.0, f64::max);
            let _ = t0;
            let at = |m: f64| ((m + 1.0) * FS / 1000.0) as usize;
            let win = (FS / 1000.0) as usize;
            let rms = |a: usize| o[a..a + win].iter().map(|&v| (v as f64).powi(2)).sum::<f64>();
            let top = (0..o.len() - win).step_by(win / 4).map(rms).fold(0.0, f64::max);
            let late = rms(at(last + 8.0));
            eprintln!("MEASURE d={d} last event {last:.2} ms, 8 ms later {:.1} dB", 10.0 * (late / top).log10());
            assert!(late < top * 1e-4, "d={d}: {:.1} dB 8 ms after the last event", 10.0 * (late / top).log10());
        }
    }

    fn ms_of(tick: u64, from: u64) -> f64 {
        (tick as f64 - from as f64) * 1000.0 / TICKS_PER_SECOND as f64
    }

    /// Maddy, 2026-10-25: "there's slop in the armatures... they click
    /// and clunk more than they buzz." The play is crossed when the force
    /// reverses, and the parts meet harder the longer the force has had
    /// to drive them across: a long seek's reversal is a full-strength
    /// contact, a two-cylinder seek's at most half of it.
    #[test]
    fn acoustic_backlash_long_seeks_clunk_harder_than_short_ones() {
        let strongest = |d| Slop::new().contacts(&seek_event(T0, d)).iter().fold(0.0f64, |m, c| m.max(c.1));
        let (short, long) = (strongest(2), strongest(833));
        assert!(long >= 0.9, "a long seek's reversal: {long}");
        assert!(short <= 0.5 * long, "short {short} long {long}");
        let s = seek_event(T0, 833);
        let c = Slop::new().contacts(&s);
        assert!(c.iter().all(|&(t, _)| t >= s.start && t <= s.done), "{c:?}");
        assert!(c.iter().any(|&(t, u)| u >= 0.9 && t > s.decel && ms_of(t, s.decel) <= T_CROSS_MS + 0.5), "the reversal's clunk: {c:?}");
    }

    /// Where the stack rests depends on the last seek (the settle leaves
    /// it against one face), so whether a seek's start crosses the play
    /// depends on its direction: one way it does (a contact before the
    /// reversal), the other it doesn't. So a wandering head ticks
    /// irregularly.
    #[test]
    fn acoustic_backlash_depends_on_the_last_seeks_direction() {
        let first = seek_event(T0, 100);
        let early = |inward| {
            let mut slop = Slop::new();
            slop.contacts(&first);
            let s = Seek { inward, ..seek_event(first.done + TICKS_PER_SECOND / 100, 100) };
            slop.contacts(&s).iter().any(|&(t, _)| t < s.decel)
        };
        assert_ne!(early(true), early(false));
    }



    /// The places keep the ticks discrete: the case's thock is short and
    /// the room doesn't smear a busy drive into a wash (no line, and the
    /// gaps survive).
    #[test]
    fn acoustic_the_places_keep_a_busy_drive_ticking() {
        for place in [Place::Desk, Place::Room, Place::UnderDesk] {
            let o = render_seeks(place, &busy(60, 7), 1.0);
            let ((tone, at), share) = (tonality(&o), busy_share(&o));
            eprintln!("MEASURE {place:?} tonality {tone:.1} dB at {at} Hz, busy share {share:.2}");
            assert!(tone <= 8.0, "{place:?}: a line at {at} Hz {tone:.1} dB");
            assert!(share <= 0.7, "{place:?}: {share:.2}");
        }
    }
}

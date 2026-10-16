//! The analog audio stage as it ages. Not synthesized noise: the faults let
//! through what the healthy circuit keeps out. Dried decoupling lets the
//! machine's own video timing bleed in (the vertical refresh buzz and the
//! 15.7 kHz line whine, louder on a bright screen, which draws more current);
//! a dried SC2 thins the bass (`sound` asks `coupling` for its time
//! constant); tired parts after the volume stage hiss, clip, muffle and
//! crackle. With every fault at 0 samples pass through untouched.
//!
//! NOT-FROM-SCHEMATIC: the faults are impressions, not models.

use crate::fmath;
use serde::{Deserialize, Serialize};

use crate::noise::{drift, hash};
use crate::timing::{LINES, TICKS_LINE};

const RATE: f32 = crate::sound::OUT_RATE as f32;

/// Something worn in the audio path. Each has a strength: 0 is off, 1 the
/// calibrated sound, 2 twice as bad.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioFault {
    /// SC2 dried out: its corner climbs from under 1 Hz into the hundreds.
    Bass,
    /// Dried decoupling: the vertical refresh and line rate bleed in.
    Buzz,
    /// A dried cap in the output filter: the treble rolls off.
    Muffle,
    /// Tired transistors: a noise floor.
    Hiss,
    /// An oxidized jack or a cold joint: dropouts and pops.
    Crackle,
    /// Sagging rails: loud passages clip.
    Distortion,
    /// Not a wear fault: the DOC's output held for a whole scan line, as
    /// Honeycrisp sampled it before 2026-10-16. Tones above half the line
    /// rate (~7.9 kHz) fold back down; bright waves turn clangy.
    Alias,
}

impl AudioFault {
    pub const ALL: [AudioFault; 7] = [AudioFault::Bass, AudioFault::Buzz, AudioFault::Muffle, AudioFault::Hiss, AudioFault::Crackle, AudioFault::Distortion, AudioFault::Alias];

    /// The `--audio-faults` name.
    pub fn name(self) -> &'static str {
        match self {
            AudioFault::Bass => "bass",
            AudioFault::Buzz => "buzz",
            AudioFault::Muffle => "muffle",
            AudioFault::Hiss => "hiss",
            AudioFault::Crackle => "crackle",
            AudioFault::Distortion => "distort",
            AudioFault::Alias => "alias",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AudioFault::Bass => "Dried coupling cap (thin, no bass)",
            AudioFault::Buzz => "Dried decoupling (video buzz, line whine)",
            AudioFault::Muffle => "Dried filter cap (muffled)",
            AudioFault::Hiss => "Noisy amp (hiss)",
            AudioFault::Crackle => "Oxidized jack (crackle)",
            AudioFault::Distortion => "Sagging rails (clipping)",
            AudioFault::Alias => "Line-rate sample and hold (aliasing)",
        }
    }

    pub fn from_name(s: &str) -> Option<AudioFault> {
        AudioFault::ALL.into_iter().find(|f| f.name() == s)
    }
}

/// `buzz=0.5,crackle`: faults and strengths (a bare name is strength 1).
pub fn parse_faults(s: &str) -> Result<Vec<(AudioFault, f32)>, String> {
    s.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|item| {
        let (name, level) = item.split_once('=').unwrap_or((item, "1"));
        let f = AudioFault::from_name(name.trim()).ok_or_else(|| format!("unknown fault {name}"))?;
        let l: f32 = level.trim().parse().map_err(|_| format!("{name}: strength {level} is not a number"))?;
        Ok((f, l))
    }).collect()
}

pub fn format_faults(faults: &[(AudioFault, f32)]) -> String {
    faults.iter().map(|(f, l)| format!("{}={l:.2}", f.name())).collect::<Vec<_>>().join(",")
}

#[derive(Clone, Default)]
pub struct Amp {
    /// Strength of each fault, indexed by `AudioFault as usize`.
    levels: [f32; AudioFault::ALL.len()],
    /// Samples produced so far: the clock for drift and noise.
    n: u64,
    /// The muffling filter's two poles.
    lp: [f32; 2],
    /// Samples left in the current crackle, and whether it drops out or pops.
    crackle_left: u32,
    dropout: bool,
}

impl Amp {
    pub fn new(faults: &[(AudioFault, f32)]) -> Self {
        let mut a = Amp::default();
        for &(f, s) in faults { a.levels[f as usize] = s.clamp(0.0, 2.0); }
        a
    }

    /// The faults switched on, with their strengths.
    pub fn faults(&self) -> Vec<(AudioFault, f32)> {
        AudioFault::ALL.into_iter().map(|f| (f, self.levels[f as usize])).filter(|&(_, s)| s > 0.0).collect()
    }

    /// Whether `output` wants the screen's brightness (the supply's load).
    pub fn wants_load(&self) -> bool {
        self.levels[AudioFault::Buzz as usize] > 0.0
    }

    /// How strongly the DOC's output is held a scan line at a time (0: not).
    pub fn alias(&self) -> f32 {
        self.levels[AudioFault::Alias as usize].min(1.0)
    }

    /// SC2's time constant `tau` as its capacitance dries away.
    pub fn coupling(&self, tau: f32) -> f32 {
        let s = self.levels[AudioFault::Bass as usize];
        if s > 0.0 { tau / (1.0 + 600.0 * fmath::powf(s, 1.5)) } else { tau }
    }

    /// One output sample `x` (after the volume stage) at machine time `tick`,
    /// with the screen's mean brightness `load` (0..1) on the supply.
    pub fn output(&mut self, x: f32, tick: u64, load: f32) -> f32 {
        if self.levels.iter().all(|&l| l == 0.0) { return x; }
        let [_, buzz, muffle, hiss, crackle, distort, _] = self.levels;
        let n = self.n;
        self.n += 1;
        let t = n as f32 / RATE;
        let mut y = x;
        if buzz > 0.0 {
            // Current spikes at vertical retrace (a buzz, rich in harmonics)
            // and a sawtooth at the line rate, both heavier on a bright screen.
            let frame = TICKS_LINE * LINES as u64;
            let fp = (tick % frame) as f32 / frame as f32;
            let lp = (tick % TICKS_LINE) as f32 / TICKS_LINE as f32;
            let wander = 1.0 + 0.2 * drift(t * 0.3, 41);
            let retrace = fmath::exp(-fp * 40.0) - 1.0 / 40.0;
            y += buzz * wander * ((0.012 + 0.024 * load) * retrace + (0.0008 + 0.0016 * load) * (lp - 0.5));
        }
        if hiss > 0.0 {
            y += hiss * 0.0015 * (0.8 + 0.2 * drift(t * 0.5, 42)) * hash(n as i64, 43);
        }
        if distort > 0.0 {
            // Soft, slightly lopsided clipping, unity gain for small signals.
            let (d, b) = (1.0 + distort, 0.05);
            let g = 1.0 - fmath::tanh(d * b).powi(2);
            y = (fmath::tanh(d * (y + b)) - fmath::tanh(d * b)) / (d * g);
        }
        if muffle > 0.0 {
            let fc = 12_000.0 / fmath::powf(6.0, muffle);
            let a = 1.0 - fmath::exp(-std::f32::consts::TAU * fc / RATE);
            self.lp[0] += a * (y - self.lp[0]);
            self.lp[1] += a * (self.lp[0] - self.lp[1]);
            y = self.lp[1];
        }
        if crackle > 0.0 {
            if self.crackle_left == 0 {
                let rate = 0.7 * crackle * (0.6 + 0.4 * drift(t * 0.2, 44));
                if (hash(n as i64, 45) + 1.0) / 2.0 < rate / RATE {
                    self.crackle_left = 88 + ((hash(n as i64, 46) + 1.0) / 2.0 * 1000.0) as u32;
                    self.dropout = hash(n as i64, 47) > 0.0;
                }
            } else {
                self.crackle_left -= 1;
                y = if self.dropout { y * 0.05 } else { y + 0.15 * hash(n as i64, 48) };
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = crate::sound::OUT_RATE as f32;

    fn tone(hz: f32, amp: f32, secs: f32) -> Vec<f32> {
        (0..(RATE * secs) as usize).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / RATE).sin()).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    /// Amplitude of the `hz` component (Goertzel).
    fn at(s: &[f32], hz: f32) -> f32 {
        let k = std::f32::consts::TAU * hz / RATE;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in s { let s0 = x + 2.0 * k.cos() * s1 - s2; s2 = s1; s1 = s0; }
        (s1 * s1 + s2 * s2 - 2.0 * k.cos() * s1 * s2).sqrt() * 2.0 / s.len() as f32
    }

    fn through_lit(faults: &[(AudioFault, f32)], input: &[f32], load: f32) -> Vec<f32> {
        let mut amp = Amp::new(faults);
        let per = crate::timing::TICKS_PER_SECOND as f64 / RATE as f64;
        input.iter().enumerate().map(|(i, &x)| amp.output(x, (i as f64 * per) as u64, load)).collect()
    }

    fn through(faults: &[(AudioFault, f32)], input: &[f32]) -> Vec<f32> {
        through_lit(faults, input, 0.0)
    }

    /// The last second, after filters settle.
    fn tail(s: &[f32]) -> &[f32] {
        &s[s.len() - RATE as usize..]
    }

    #[test]
    fn names_round_trip_and_lists_parse() {
        for f in AudioFault::ALL {
            assert_eq!(AudioFault::from_name(f.name()), Some(f));
        }
        assert_eq!(parse_faults("buzz=0.5, crackle").unwrap(), [(AudioFault::Buzz, 0.5), (AudioFault::Crackle, 1.0)]);
        assert!(parse_faults("wow").is_err());
        assert_eq!(parse_faults(&format_faults(&[(AudioFault::Bass, 1.5)])).unwrap(), [(AudioFault::Bass, 1.5)]);
    }

    #[test]
    fn with_no_faults_samples_pass_untouched() {
        let x: Vec<f32> = (0..5000).map(|i| ((i * 7919) % 200) as f32 / 100.0 - 1.0).collect();
        let zero: Vec<(AudioFault, f32)> = AudioFault::ALL.iter().map(|&f| (f, 0.0)).collect();
        assert_eq!(through(&zero, &x), x);
        assert!(Amp::new(&zero).faults().is_empty());
    }

    #[test]
    fn a_dried_coupling_cap_shortens_its_time_constant() {
        assert_eq!(Amp::default().coupling(0.22), 0.22);
        let (a, b) = (Amp::new(&[(AudioFault::Bass, 0.5)]).coupling(0.22), Amp::new(&[(AudioFault::Bass, 2.0)]).coupling(0.22));
        assert!(b < a && a < 0.22);
        // At strength 1 the corner is in the low hundreds of hertz.
        let fc = 1.0 / (std::f32::consts::TAU * Amp::new(&[(AudioFault::Bass, 1.0)]).coupling(0.22));
        assert!((150.0..600.0).contains(&fc), "{fc}");
    }

    #[test]
    fn a_dried_filter_cap_muffles_the_treble() {
        let f = [(AudioFault::Muffle, 1.0)];
        let high = at(tail(&through(&f, &tone(8000.0, 0.5, 2.0))), 8000.0);
        let low = at(tail(&through(&f, &tone(200.0, 0.5, 2.0))), 200.0);
        assert!(high < 0.1 && low > 0.4, "8 kHz -> {high:.3}, 200 Hz -> {low:.3}");
    }

    #[test]
    fn dried_decoupling_lets_the_video_timing_buzz_through() {
        let frame_hz = crate::timing::TICKS_PER_SECOND as f32 / (crate::timing::TICKS_LINE as f32 * crate::timing::LINES as f32);
        let line_hz = crate::timing::TICKS_PER_SECOND as f32 / crate::timing::TICKS_LINE as f32;
        let silence = vec![0.0; RATE as usize * 2];
        let dark = through_lit(&[(AudioFault::Buzz, 1.0)], &silence, 0.0);
        let bright = through_lit(&[(AudioFault::Buzz, 1.0)], &silence, 1.0);
        let (v, l, off) = (at(tail(&dark), frame_hz), at(tail(&dark), line_hz), at(tail(&dark), 1000.3));
        assert!(v > 0.0003 && l > 0.00008, "vertical {v:.5} line {l:.5}");
        assert!(v < 0.002, "strength 1 is a background buzz, not a feature: {v:.5}");
        assert!(at(tail(&dark), 3.0 * frame_hz) > 0.0001, "a buzz, not a hum: harmonics");
        assert!(off < v / 5.0, "off-frequency {off:.5}");
        assert!(at(tail(&bright), frame_hz) > 2.0 * v, "a bright screen draws more current");
    }

    #[test]
    fn hiss_is_quiet_noise_that_grows_with_strength() {
        let silence = vec![0.0; RATE as usize];
        let (a, b) = (rms(&through(&[(AudioFault::Hiss, 0.5)], &silence)), rms(&through(&[(AudioFault::Hiss, 2.0)], &silence)));
        assert!(a > 0.0002 && a < b && b < 0.005, "{a:.4} {b:.4}");
    }

    #[test]
    fn a_dirty_pot_crackles_now_and_then() {
        let out = through(&[(AudioFault::Crackle, 1.0)], &tone(1000.0, 0.5, 10.0));
        let windows: Vec<f32> = out.chunks(220).map(rms).collect();
        let normal = 0.5 / 2f32.sqrt();
        let broken = windows.iter().filter(|&&r| (r - normal).abs() > 0.1).count();
        assert!(broken > 0, "some crackle");
        assert!(broken < windows.len() / 10, "but mostly clean: {broken} of {}", windows.len());
    }

    #[test]
    fn sagging_rails_clip_loud_passages_but_not_quiet_ones() {
        let f = [(AudioFault::Distortion, 1.0)];
        let loud = through(&f, &tone(440.0, 0.8, 1.0));
        let quiet = through(&f, &tone(440.0, 0.05, 1.0));
        let thd = |s: &[f32]| (at(s, 1320.0) + at(s, 880.0)) / at(s, 440.0);
        assert!(thd(&loud) > 0.05, "loud: {:.3}", thd(&loud));
        assert!(thd(&quiet) < 0.02, "quiet: {:.3}", thd(&quiet));
    }
}

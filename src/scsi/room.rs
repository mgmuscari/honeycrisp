//! Where the drive is heard from: the path from its casting to the ear
//! (scsi::acoustic makes the drive's sound; this carries it).
//!
//! 1. The case (the Apple Hard Disk 40SC's): panels driven through the
//!    bracket ring low, the walls pass the low end (the mass law) and the
//!    vents leak the rest.
//! 2. The air: the direct sound, its top softened by distance, the box's
//!    directivity, or an obstacle.
//! 3. The room: a few early reflections at the delays the geometry gives,
//!    then a short reverb (a feedback delay network).
//!
//! The numbers are [INF] (Maddy chooses by ear), apart from the panel
//! and mass-law arithmetic and the reflections' path lengths. Nothing
//! here calls a platform transcendental (crate::fmath), so desktop and
//! web render the same bits.

use super::acoustic::Biquad;
use crate::fmath;
use crate::sound::OUT_RATE;
use std::str::FromStr;

const FS: f64 = OUT_RATE as f64;

/// Where the drive sits and the listener hears it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// The drive alone, dry: the source (scsi::acoustic) as it is.
    Bare,
    /// In its 40SC case on the desk beside the computer, about 1 m away.
    Desk,
    /// The 40SC on a desk in a small, live room, about 1.5 m away.
    Room,
    /// The 40SC on the floor under the desk: the default (Maddy's pick by
    /// ear, 2026-10-25).
    #[default]
    UnderDesk,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Bare, Place::Desk, Place::Room, Place::UnderDesk];

    pub fn name(self) -> &'static str {
        match self {
            Place::Bare => "bare",
            Place::Desk => "desk",
            Place::Room => "room",
            Place::UnderDesk => "under-desk",
        }
    }

    /// Its name in a menu.
    pub fn label(self) -> &'static str {
        match self {
            Place::Bare => "Bare drive",
            Place::Desk => "40SC on the desk",
            Place::Room => "40SC in a small room",
            Place::UnderDesk => "40SC under the desk",
        }
    }
}

impl FromStr for Place {
    type Err = String;
    fn from_str(s: &str) -> Result<Place, String> {
        Place::ALL.into_iter().find(|p| p.name() == s).ok_or_else(|| {
            format!("no drive place {s:?} (one of {})", Place::ALL.map(Place::name).join(", "))
        })
    }
}

/// [INF] The 40SC's case, taken as an injection-moulded ABS shell
/// (2.5 mm; E 2.3 GPa, 1,050 kg/m^3) over the drive's bracket. A panel
/// about 25 x 18 cm, simply supported, has its modes at
/// f_mn = (pi/2) sqrt(D/rho h) ((m/a)^2 + (n/b)^2), D = E h^3/12(1-nu^2):
/// 84, 170, 249, 313, 336 Hz...; screwed edges and ribs stiffen it, so
/// the four kept are moved up: 180, 260, 340, 470 Hz, damped (plastic,
/// bolted: Q 2.5, a thock of a few ms [INF: Maddy's ear, 2026-10-25]).
/// The walls pass sound by the mass law, 20 log(f m) - 47 dB
/// for m = 2.6 kg/m^2: 15 dB down at 500 Hz, 27 at 2 kHz, 6 dB/octave,
/// a one-pole low-pass at WALL_HZ; the vents and seams leak the whole
/// band at LEAK.
#[derive(Clone, Copy, Debug)]
pub struct CaseParams {
    /// The panels: (Hz, Q, weight), driven by the casting through the
    /// bracket (structure-borne).
    pub panels: [(f64, f64, f64); 4],
    /// The panels' level against the drive.
    pub panel_gain: f64,
    /// The walls' mass-law corner.
    pub wall_hz: f64,
    /// The vents' and seams' broadband leak.
    pub leak: f64,
}

pub const CASE_40SC: CaseParams = CaseParams {
    panels: [(180.0, 2.5, 1.0), (260.0, 2.5, 0.9), (340.0, 2.5, 0.8), (470.0, 2.5, 0.7)],
    panel_gain: 1.0,
    wall_hz: 150.0,
    leak: 0.12,
};

/// One-pole low-pass at `f` Hz.
#[derive(Clone)]
struct OnePole {
    a: f64,
    y: f64,
}

impl OnePole {
    fn new(f: f64) -> OnePole {
        OnePole { a: 1.0 - fmath::exp64(-std::f64::consts::TAU * f / FS), y: 0.0 }
    }

    fn step(&mut self, x: f64) -> f64 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// The drive in its case: what the case's outside gives the air.
pub struct Case {
    panels: Vec<(Biquad, f64)>,
    panel_gain: f64,
    wall: OnePole,
    leak: f64,
}

impl Case {
    pub fn new(c: CaseParams) -> Case {
        Case {
            panels: c.panels.iter().map(|&(f, q, w)| (Biquad::band_pass(f, q), w)).collect(),
            panel_gain: c.panel_gain,
            wall: OnePole::new(c.wall_hz),
            leak: c.leak,
        }
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let panels: f64 = self.panels.iter_mut().map(|(b, w)| *w * b.step(x)).sum();
        self.wall.step(x) + self.leak * x + self.panel_gain * panels
    }
}

/// One place's numbers, all [INF] but the geometry's arithmetic.
struct Params {
    case: bool,
    /// The direct sound's top: air and directivity (ISO 9613-1 puts air
    /// absorption at a metre near 0.1 dB at 8 kHz: this is mostly the
    /// box's directivity and the listener off its axis), or an obstacle.
    direct_hz: f64,
    /// Early reflections: (ms after the direct sound, gain).
    taps: &'static [(f64, f64)],
    /// The reflections' top (the surfaces' absorption).
    taps_hz: f64,
    /// The late reverb: its RT60 (s), level, start (ms) and the top of
    /// its decay (high frequencies die faster).
    rt60: f64,
    wet: f64,
    predelay_ms: f64,
    damp_hz: f64,
}

/// The places. Reflections from images: the box on a desk ~1 m from the
/// ear, which is 0.3 m higher: the desktop's path is 0.08 m longer
/// (0.24 ms); a wall 0.4 m behind the box, 2.3 ms; a side wall, 4.4 ms;
/// the ceiling, 7.6 ms.
fn params(place: Place) -> Option<Params> {
    match place {
        Place::Bare => None,
        Place::Desk => Some(Params {
            case: true,
            direct_hz: 12_000.0,
            taps: &[(0.24, 0.6), (2.3, 0.35), (4.4, 0.25), (7.6, 0.2)],
            taps_hz: 5_000.0,
            rt60: 0.25,
            wet: 0.1,
            predelay_ms: 8.0,
            damp_hz: 4_000.0,
        }),
        // A small, hard room (3 x 4 m, bare walls), 1.5 m away.
        Place::Room => Some(Params {
            case: true,
            direct_hz: 10_000.0,
            taps: &[(0.3, 0.45), (3.1, 0.3), (5.2, 0.25), (8.9, 0.2), (11.5, 0.15), (14.2, 0.12)],
            taps_hz: 6_000.0,
            rt60: 0.3,
            wet: 0.15,
            predelay_ms: 10.0,
            damp_hz: 5_000.0,
        }),
        // On the floor under the desk: the desk's edge hides the box
        // (the direct sound bends round it and loses its top), and the
        // cavity under the desk (back wall, underside, the desk's sides)
        // returns it early and dense.
        Place::UnderDesk => Some(Params {
            case: true,
            direct_hz: 2_500.0,
            taps: &[(1.2, 0.5), (2.0, 0.35), (3.5, 0.25), (6.0, 0.18)],
            taps_hz: 3_000.0,
            rt60: 0.25,
            wet: 0.18,
            predelay_ms: 6.0,
            damp_hz: 3_000.0,
        }),
    }
}

/// [INF] The late reverb's lines (samples at 44.1 kHz, 6.6-18 ms:
/// mutually prime, about a small room's mean free path, 4V/S ~ 2 m).
const FDN: [usize; 8] = [293, 347, 419, 491, 563, 641, 727, 811];

/// A feedback delay network: eight lines through a Hadamard matrix, each
/// line's loss set for the RT60 at low frequencies, with a low-pass in
/// the loop so the top dies sooner.
struct Fdn {
    lines: Vec<(Vec<f64>, usize, f64, OnePole)>,
}

impl Fdn {
    fn new(rt60: f64, damp_hz: f64) -> Fdn {
        Fdn {
            lines: FDN.iter().map(|&d| {
                // 60 dB in rt60: g = 10^(-3 d / (FS rt60)).
                let g = fmath::exp64(-3.0 * std::f64::consts::LN_10 * d as f64 / (FS * rt60));
                (vec![0.0; d], 0, g, OnePole::new(damp_hz))
            }).collect(),
        }
    }

    fn step(&mut self, x: f64) -> f64 {
        let mut o = [0.0; 8];
        for (i, (buf, at, g, lp)) in self.lines.iter_mut().enumerate() {
            o[i] = lp.step(*g * buf[*at]);
        }
        // Fast Walsh-Hadamard, scaled to stay lossless.
        let mut h = o;
        let mut span = 1;
        while span < 8 {
            for i in (0..8).step_by(span * 2) {
                for j in i..i + span {
                    let (a, b) = (h[j], h[j + span]);
                    h[j] = a + b;
                    h[j + span] = a - b;
                }
            }
            span *= 2;
        }
        let scale = 1.0 / 8f64.sqrt();
        for (i, (buf, at, _, _)) in self.lines.iter_mut().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            buf[*at] = h[i] * scale + sign * x;
            *at = (*at + 1) % buf.len();
        }
        o.iter().enumerate().map(|(i, v)| if i % 3 == 0 { *v } else { -*v }).sum::<f64>() * scale
    }
}

/// The path for one place, one sample at a time.
pub struct Path {
    inner: Option<Inner>,
}

struct Inner {
    case: Option<Case>,
    direct: OnePole,
    /// The case's output, recent first-in: (buffer, write index).
    delay: (Vec<f64>, usize),
    taps: Vec<(usize, f64)>,
    taps_lp: OnePole,
    predelay: usize,
    fdn: Fdn,
    wet: f64,
}

impl Path {
    pub fn new(place: Place) -> Path {
        let ms = |m: f64| (m * FS / 1000.0).round() as usize;
        Path {
            inner: params(place).map(|p| {
                let longest = p.taps.iter().map(|t| ms(t.0)).chain([ms(p.predelay_ms)]).max().unwrap_or(0);
                Inner {
                    case: p.case.then(|| Case::new(CASE_40SC)),
                    direct: OnePole::new(p.direct_hz),
                    delay: (vec![0.0; longest + 1], 0),
                    taps: p.taps.iter().map(|&(t, g)| (ms(t), g)).collect(),
                    taps_lp: OnePole::new(p.taps_hz),
                    predelay: ms(p.predelay_ms),
                    fdn: Fdn::new(p.rt60, p.damp_hz),
                    wet: p.wet,
                }
            }),
        }
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let Some(p) = self.inner.as_mut() else { return x };
        let e = match p.case.as_mut() {
            Some(c) => c.process(x),
            None => x,
        };
        let (buf, at) = &mut p.delay;
        buf[*at] = e;
        let back = |d: usize| buf[(*at + buf.len() - d) % buf.len()];
        let early: f64 = p.taps.iter().map(|&(d, g)| g * back(d)).sum();
        let late_in = back(p.predelay);
        *at = (*at + 1) % buf.len();
        p.direct.step(e) + p.taps_lp.step(early) + p.wet * p.fdn.step(late_in)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse(place: Place, secs: f64) -> Vec<f64> {
        let mut p = Path::new(place);
        (0..(FS * secs) as usize).map(|n| p.process(if n == 0 { 1.0 } else { 0.0 })).collect()
    }

    fn energy(x: &[f64], from: f64, to: f64) -> f64 {
        x[(from * FS) as usize..(to * FS) as usize].iter().map(|v| v * v).sum()
    }

    /// The gain of `place`'s path at `f` Hz, from its impulse response's
    /// first `secs` (a DFT at one frequency).
    fn gain(h: &[f64], f: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in h.iter().enumerate() {
            let p = std::f64::consts::TAU * f * n as f64 / FS;
            re += v * p.cos();
            im += v * p.sin();
        }
        (re * re + im * im).sqrt()
    }

    #[test]
    fn room_places_parse_by_name_and_under_the_desk_is_the_default() {
        for p in Place::ALL {
            assert_eq!(p.name().parse::<Place>(), Ok(p));
        }
        assert_eq!(Place::default(), Place::UnderDesk, "Maddy's pick, 2026-10-25");
        assert_eq!(Place::ALL.map(Place::label), ["Bare drive", "40SC on the desk", "40SC in a small room", "40SC under the desk"]);
        let e = "attic".parse::<Place>().unwrap_err();
        assert!(e.contains("bare, desk, room, under-desk"), "{e}");
    }

    /// The bare drive is the source untouched, sample for sample.
    #[test]
    fn room_the_bare_drive_is_the_source_itself() {
        let mut p = Path::new(Place::Bare);
        for x in [0.0, 1.0, -0.5, 0.25, 0.0, 0.0] {
            assert_eq!(p.process(x).to_bits(), x.to_bits());
        }
    }

    /// Every cased place rings on after the sound stops (reflections and
    /// a reverb, kept low: 50-300 ms holds more than -40 dB of the
    /// energy), and the ring dies: 60 dB down well before a second.
    #[test]
    fn room_the_reverb_rings_and_its_tail_decays() {
        for place in [Place::Desk, Place::Room, Place::UnderDesk] {
            let h = impulse(place, 1.5);
            let total = energy(&h, 0.0, 1.5);
            let tail = energy(&h, 0.05, 0.3);
            assert!(tail > 1e-4 * total, "{place:?}: no reverb ({tail:e} of {total:e})");
            let late = energy(&h, 1.0, 1.5);
            assert!(late < 1e-6 * total, "{place:?}: still ringing after 1 s ({late:e} of {total:e})");
        }
    }

    /// The case: its walls pass the low end and stop the top (the mass
    /// law, 6 dB/octave), so through it a 6 kHz tone loses at least 10 dB
    /// more than a 300 Hz one. Its panels add a low thock (150-500 Hz up
    /// at least 3 dB on the case without them) that is short [INF:
    /// Maddy's ear, 2026-10-25, a busy drive ticks; Q 2.5, was 8]: the
    /// case's response is 40 dB under its loudest millisecond by 15 ms.
    #[test]
    fn room_the_case_dulls_the_top_and_its_panels_thock_briefly() {
        let response = |c: CaseParams| {
            let mut case = Case::new(c);
            (0..(FS * 0.5) as usize).map(|n| case.process(if n == 0 { 1.0 } else { 0.0 })).collect::<Vec<f64>>()
        };
        let h = response(CASE_40SC);
        let bare = response(CaseParams { panel_gain: 0.0, ..CASE_40SC });
        let db = |h: &[f64], f: f64| 20.0 * gain(h, f).log10();
        assert!(db(&h, 300.0) - db(&h, 6000.0) >= 10.0, "300 Hz {:.1} dB, 6 kHz {:.1} dB", db(&h, 300.0), db(&h, 6000.0));
        let band = |h: &[f64]| (15..50).map(|k| db(h, k as f64 * 10.0)).sum::<f64>() / 35.0;
        assert!(band(&h) - band(&bare) >= 3.0, "the panels: {:.1} dB over {:.1}", band(&h), band(&bare));
        let ms = (FS / 1000.0) as usize;
        let e: Vec<f64> = h.chunks(ms).map(|c| c.iter().map(|v| v * v).sum()).collect();
        let top = e.iter().cloned().fold(0.0, f64::max);
        assert!(e[15] < top * 1e-4, "15 ms on: {:.1} dB", 10.0 * (e[15] / top).log10());
    }

    /// The same input, the same output, bit for bit.
    #[test]
    fn room_paths_are_deterministic() {
        for place in Place::ALL {
            let (a, b) = (impulse(place, 0.3), impulse(place, 0.3));
            assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()), "{place:?}");
        }
    }
}

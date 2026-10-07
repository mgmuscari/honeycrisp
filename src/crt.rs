//! CRT looks: a post-process from the emulated framebuffer to the window,
//! after the agent's vision tap (which reads `sys.fb` inside `run_frame`), so
//! the agent always sees clean pixels whatever monitor is on the desk.
//!
//! Two independent choices: the `Monitor` (phosphors, mask, scanlines,
//! afterglow) and its `Age` (misconvergence, line jitter, hum bar, flicker).
//! An aging tube's faults wander on smooth noise, never on a fixed cycle.
//!
//! There is no curvature: each framebuffer line becomes two window lines, so
//! pointer mapping holds (up to a worn tube's pixel or two of jitter).
//!
//! NOT-FROM-SCHEMATIC: all of it. The monitors are impressions, not models.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Monitor {
    /// Sharp line-doubled pixels: no effect.
    #[default]
    Clean,
    /// AppleColor RGB (A2M6014), the IIgs's own monitor: fine shadow mask, soft scanlines.
    AppleColorRgb,
    /// An aperture-grille tube: unbroken stripes and two faint damper wires.
    Trinitron,
    /// A composite color TV: smeared chroma, coarse BGR slot mask, dark scanlines.
    Composite,
    /// Monitor II: P1 green phosphor with a short afterglow.
    Green,
    /// An amber monochrome monitor: long afterglow.
    Amber,
    /// Apple Monochrome Monitor: P4 paper-white.
    White,
}

impl Monitor {
    pub const ALL: [Monitor; 7] = [Monitor::Clean, Monitor::AppleColorRgb, Monitor::Trinitron, Monitor::Composite, Monitor::Green, Monitor::Amber, Monitor::White];

    /// The `--crt` name.
    pub fn name(self) -> &'static str {
        match self {
            Monitor::Clean => "clean",
            Monitor::AppleColorRgb => "rgb",
            Monitor::Trinitron => "trinitron",
            Monitor::Composite => "composite",
            Monitor::Green => "green",
            Monitor::Amber => "amber",
            Monitor::White => "white",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Monitor::Clean => "Clean pixels (no effect)",
            Monitor::AppleColorRgb => "AppleColor RGB (shadow mask)",
            Monitor::Trinitron => "Trinitron (aperture grille)",
            Monitor::Composite => "Composite color TV (slot mask)",
            Monitor::Green => "Monitor II (green)",
            Monitor::Amber => "Amber monochrome",
            Monitor::White => "Apple Monochrome (paper-white)",
        }
    }

    pub fn from_name(s: &str) -> Option<Monitor> {
        Monitor::ALL.into_iter().find(|m| m.name() == s)
    }

    /// None = clean pixels.
    fn look(self) -> Option<Look> {
        let base = Look { tint: None, blur: 0.0, chroma_smear: false, gap: 1.0, mask: 0.0, mask_kind: MaskKind::ShadowMask, order: Order::Rgb, decay: 0.0, vignette: 0.0, gain: 1.0 };
        Some(match self {
            Monitor::Clean => return None,
            Monitor::AppleColorRgb => Look { blur: 0.12, gap: 0.55, mask: 0.22, vignette: 0.12, gain: 1.25, ..base },
            Monitor::Trinitron => Look { blur: 0.08, gap: 0.6, mask: 0.3, mask_kind: MaskKind::ApertureGrille, vignette: 0.08, gain: 1.3, ..base },
            Monitor::Composite => Look { blur: 0.2, chroma_smear: true, gap: 0.4, mask: 0.35, mask_kind: MaskKind::SlotMask, order: Order::Bgr, vignette: 0.25, gain: 1.45, ..base },
            Monitor::Green => Look { tint: Some([0.25, 1.0, 0.35]), blur: 0.18, gap: 0.35, decay: 0.55, vignette: 0.15, gain: 1.3, ..base },
            Monitor::Amber => Look { tint: Some([1.0, 0.62, 0.08]), blur: 0.18, gap: 0.4, decay: 0.7, vignette: 0.15, gain: 1.3, ..base },
            Monitor::White => Look { tint: Some([0.9, 0.94, 1.0]), blur: 0.15, gap: 0.45, decay: 0.3, vignette: 0.12, gain: 1.2, ..base },
        })
    }
}

/// How far gone the tube and its deflection circuits are.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Age {
    #[default]
    New,
    Used,
    Worn,
    Failing,
}

impl Age {
    pub const ALL: [Age; 4] = [Age::New, Age::Used, Age::Worn, Age::Failing];

    /// The `--crt-age` name.
    pub fn name(self) -> &'static str {
        match self { Age::New => "new", Age::Used => "used", Age::Worn => "worn", Age::Failing => "failing" }
    }

    pub fn label(self) -> &'static str {
        match self {
            Age::New => "New (steady, converged)",
            Age::Used => "Used (slight fringing and wobble)",
            Age::Worn => "Worn (misconverged, hum bar)",
            Age::Failing => "Failing (fringes, jitter, rolling bar)",
        }
    }

    pub fn from_name(s: &str) -> Option<Age> {
        Age::ALL.into_iter().find(|a| a.name() == s)
    }

    fn wear(self) -> Wear {
        match self {
            Age::New => Wear { conv: 0.0, vconv: 0, jitter: 0.0, hum: 0.0, flicker: 0.0 },
            Age::Used => Wear { conv: 0.4, vconv: 0, jitter: 0.15, hum: 0.0, flicker: 0.01 },
            Age::Worn => Wear { conv: 1.0, vconv: 1, jitter: 0.4, hum: 0.06, flicker: 0.02 },
            Age::Failing => Wear { conv: 1.8, vconv: 1, jitter: 1.2, hum: 0.15, flicker: 0.04 },
        }
    }
}

/// Phosphor arrangement on the faceplate.
#[derive(Clone, Copy, PartialEq, Debug)]
enum MaskKind {
    /// Dot triads, alternate lines offset.
    ShadowMask,
    /// Unbroken vertical stripes held by two horizontal damper wires.
    ApertureGrille,
    /// Stripes broken into staggered slots.
    SlotMask,
}

/// Left-to-right order of the phosphor stripes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Order {
    Rgb,
    Bgr,
}

struct Look {
    /// Some = monochrome: luminance times this phosphor color.
    tint: Option<[f32; 3]>,
    /// Horizontal spread: weight of each neighbor pixel.
    blur: f32,
    /// Composite: chroma spread over five pixels, luma over three.
    chroma_smear: bool,
    /// Brightness of the line between scanlines (1 = no scanlines).
    gap: f32,
    /// Mask strength: how much the two off-phase channels dim.
    mask: f32,
    mask_kind: MaskKind,
    order: Order,
    /// Afterglow: the fraction of last frame's light that survives.
    decay: f32,
    /// Corner darkening.
    vignette: f32,
    /// Makes up the light lost to gaps and mask.
    gain: f32,
}

struct Wear {
    /// Misconvergence: red/blue horizontal offset in pixels, worst at the edges.
    conv: f32,
    /// Misconvergence: red/blue vertical offset in window lines.
    vconv: usize,
    /// Horizontal line jitter, pixels.
    jitter: f32,
    /// Depth of the rolling hum bar.
    hum: f32,
    /// Brightness flicker.
    flicker: f32,
}

pub struct Crt {
    monitor: Monitor,
    age: Age,
    /// None = clean pixels.
    look: Option<Look>,
    frame: u64,
    /// Processed framebuffer lines, linear 0..1 RGB.
    rows: Vec<[f32; 3]>,
    /// The beam's light per window pixel, before convergence and mask.
    beam: Vec<[f32; 3]>,
    /// Light still on the screen, per window pixel (afterglow).
    glow: Vec<[f32; 3]>,
}

fn unpack(p: u32) -> [f32; 3] {
    [(p >> 16 & 0xFF) as f32 / 255.0, (p >> 8 & 0xFF) as f32 / 255.0, (p & 0xFF) as f32 / 255.0]
}

fn pack(c: [f32; 3]) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    q(c[0]) << 16 | q(c[1]) << 8 | q(c[2])
}

fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// A fixed pseudo-random value in -1..1 for lattice point `i` of stream `salt`.
fn hash(i: i64, salt: u32) -> f32 {
    let mut h = (i as u64 as u32) ^ salt.wrapping_mul(0x9E37_79B9) ^ ((i >> 32) as u32).wrapping_mul(0x85EB_CA6B);
    h = (h ^ h >> 16).wrapping_mul(0x7FEB_352D);
    h = (h ^ h >> 15).wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Smooth noise in about -1..1: three octaves of eased value noise. Analog
/// faults wander with this; nothing repeats.
fn drift(t: f32, salt: u32) -> f32 {
    let octave = |t: f32, salt: u32| {
        let i = t.floor();
        let f = t - i;
        let e = f * f * (3.0 - 2.0 * f);
        let (a, b) = (hash(i as i64, salt), hash(i as i64 + 1, salt));
        a + (b - a) * e
    };
    (octave(t, salt) + 0.5 * octave(2.03 * t, salt + 101) + 0.25 * octave(4.11 * t, salt + 202)) / 1.75
}

impl Crt {
    pub fn new(monitor: Monitor) -> Self {
        Crt { monitor, age: Age::New, look: monitor.look(), frame: 0, rows: Vec::new(), beam: Vec::new(), glow: Vec::new() }
    }

    pub fn with_age(mut self, age: Age) -> Self {
        self.age = age;
        self
    }

    #[cfg(test)]
    fn from_look(look: Look, age: Age) -> Self {
        Crt { look: Some(look), ..Crt::new(Monitor::AppleColorRgb).with_age(age) }
    }

    pub fn monitor(&self) -> Monitor {
        self.monitor
    }

    pub fn age(&self) -> Age {
        self.age
    }

    /// Draw the `w` x `h` framebuffer `src` into `dst` (row pitch `stride`)
    /// as `w` x `2h`, leaving the rest of each `dst` row alone.
    pub fn render(&mut self, src: &[u32], w: usize, h: usize, dst: &mut [u32], stride: usize) {
        let Some(look) = &self.look else {
            for (y, row) in src.chunks(w).take(h).enumerate() {
                dst[2 * y * stride..2 * y * stride + w].copy_from_slice(row);
                dst[(2 * y + 1) * stride..(2 * y + 1) * stride + w].copy_from_slice(row);
            }
            return;
        };
        let wear = self.age.wear();
        let t = self.frame as f32 / 60.0;
        self.frame += 1;
        let h2 = 2 * h;
        self.rows.resize(w * h, [0.0; 3]);
        self.beam.resize(w * h2, [0.0; 3]);
        self.glow.resize(w * h2, [0.0; 3]);

        // 1. Each framebuffer line through the video amp: tint, blur, smear.
        let mut line = vec![[0.0f32; 3]; w];
        for y in 0..h {
            for (x, c) in line.iter_mut().enumerate() {
                let p = unpack(src[y * w + x]);
                *c = match look.tint {
                    Some(t) => { let l = luma(p); [t[0] * l, t[1] * l, t[2] * l] }
                    None => p,
                };
            }
            let at = |x: isize| line[x.clamp(0, w as isize - 1) as usize];
            for x in 0..w {
                let xi = x as isize;
                let (l, c, r) = (at(xi - 1), at(xi), at(xi + 1));
                let mut o = [0.0; 3];
                for k in 0..3 { o[k] = (1.0 - 2.0 * look.blur) * c[k] + look.blur * (l[k] + r[k]); }
                if look.chroma_smear {
                    // Keep this pixel's (blurred) luma; take chroma from five.
                    let y0 = luma(o);
                    let mut ch = [0.0; 3];
                    for d in -2..=2 {
                        let n = at(xi + d);
                        let ny = luma(n);
                        for k in 0..3 { ch[k] += (n[k] - ny) / 5.0; }
                    }
                    for k in 0..3 { o[k] = y0 + ch[k]; }
                }
                self.rows[y * w + x] = o;
            }
        }

        // 2. The beam sweeps: scanlines and gaps, each line nudged sideways
        // by unsteady horizontal sync, dimmed by the hum bar and flicker.
        let breath = 0.6 + 0.4 * drift(t * 0.2, 5);
        let hum_phase = t * 0.4 + 0.3 * drift(t * 0.1, 6);
        let hum_depth = wear.hum * (0.7 + 0.3 * drift(t * 0.15, 8));
        let flicker = 1.0 + wear.flicker * drift(t * 3.0, 7);
        for oy in 0..h2 {
            let y = oy / 2;
            let fy = y as f32;
            let shift = wear.jitter * breath * (0.6 * drift(fy * 0.05 + t * 0.7, 3) + 0.4 * drift(fy * 0.6 + t * 8.0, 4));
            let p = (oy as f32 / h2 as f32 - hum_phase).rem_euclid(1.0);
            let bar = if p < 0.3 { (std::f32::consts::PI * p / 0.3).sin() } else { 0.0 };
            let level = flicker * (1.0 - hum_depth * bar);
            let gap = oy % 2 == 1;
            let row = |y: usize, x: f32| {
                let x0 = x.floor();
                let f = x - x0;
                let i = (x0 as isize).clamp(0, w as isize - 1) as usize;
                let j = (x0 as isize + 1).clamp(0, w as isize - 1) as usize;
                let (a, b) = (self.rows[y * w + i], self.rows[y * w + j]);
                [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
            };
            for x in 0..w {
                let sx = x as f32 - shift;
                // A gap line is dim light spilled from the lines either side.
                let c = if gap {
                    let (a, b) = (row(y, sx), row((y + 1).min(h - 1), sx));
                    [(a[0] + b[0]) * 0.5 * look.gap, (a[1] + b[1]) * 0.5 * look.gap, (a[2] + b[2]) * 0.5 * look.gap]
                } else {
                    row(y, sx)
                };
                self.beam[oy * w + x] = [c[0] * level, c[1] * level, c[2] * level];
            }
        }

        // 3. Three guns land on the faceplate: misconvergence (color tubes
        // only; a mono tube has one gun), the mask, vignette, afterglow.
        let conv = if look.tint.is_none() { wear.conv } else { 0.0 };
        let vconv = if look.tint.is_none() { wear.vconv } else { 0 };
        let (red_conv, blue_conv) = (conv * (0.75 + 0.25 * drift(t * 0.05, 1)), -0.8 * conv * (0.75 + 0.25 * drift(t * 0.05, 2)));
        let (cx, cy) = (w as f32 / 2.0, h as f32);
        let order = match look.order { Order::Rgb => [0, 1, 2], Order::Bgr => [2, 1, 0] };
        let wires = [h2 / 3, 2 * h2 / 3];
        for oy in 0..h2 {
            let vy = (oy as f32 + 0.5 - cy) / cy;
            let red_y = oy.saturating_sub(vconv);
            let blue_y = (oy + vconv).min(h2 - 1);
            for x in 0..w {
                let vx = (x as f32 + 0.5 - cx) / cx;
                let spread = 0.3 + 0.7 * vx.abs();
                let sample = |y: usize, k: usize, dx: f32| {
                    let sx = x as f32 - dx;
                    let x0 = sx.floor();
                    let f = sx - x0;
                    let i = (x0 as isize).clamp(0, w as isize - 1) as usize;
                    let j = (x0 as isize + 1).clamp(0, w as isize - 1) as usize;
                    let (a, b) = (self.beam[y * w + i][k], self.beam[y * w + j][k]);
                    a + (b - a) * f
                };
                let c = [sample(red_y, 0, red_conv * spread), self.beam[oy * w + x][1], sample(blue_y, 2, blue_conv * spread)];
                let v = 1.0 - look.vignette * (vx * vx + vy * vy) * 0.5;
                let mut m = [1.0 - look.mask; 3];
                let mut dim = 1.0;
                match look.mask_kind {
                    MaskKind::ShadowMask => m[order[(x + (oy / 2) % 2) % 3]] = 1.0,
                    MaskKind::ApertureGrille => {
                        m[order[x % 3]] = 1.0;
                        if look.mask > 0.0 && wires.contains(&oy) { dim = 0.75; }
                    }
                    MaskKind::SlotMask => {
                        m[order[x % 3]] = 1.0;
                        if (oy + 2 * ((x / 3) % 2)) % 4 == 3 { dim = 1.0 - look.mask; }
                    }
                }
                let g = &mut self.glow[oy * w + x];
                for k in 0..3 {
                    let lit = c[k] * m[k] * dim * v * look.gain;
                    g[k] = lit.max(g[k] * look.decay);
                }
                dst[oy * stride + x] = pack(*g);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 12;
    const H: usize = 4;

    fn draw(crt: &mut Crt, src: &[u32]) -> Vec<u32> {
        let stride = W + 3;
        let mut dst = vec![0xDEAD; stride * 2 * H];
        crt.render(src, W, H, &mut dst, stride);
        for y in 0..2 * H {
            assert!(dst[y * stride + W..(y + 1) * stride].iter().all(|&p| p == 0xDEAD), "wrote past the framebuffer width");
        }
        dst
    }

    fn rgb(p: u32) -> (u32, u32, u32) {
        (p >> 16 & 0xFF, p >> 8 & 0xFF, p & 0xFF)
    }

    #[test]
    fn names_round_trip() {
        for m in Monitor::ALL {
            assert_eq!(Monitor::from_name(m.name()), Some(m));
        }
        assert_eq!(Monitor::from_name("zenith"), None);
        for a in Age::ALL {
            assert_eq!(Age::from_name(a.name()), Some(a));
        }
    }

    #[test]
    fn clean_is_exact_line_doubling() {
        let src: Vec<u32> = (0..(W * H) as u32).map(|i| i * 0x010203).collect();
        let dst = draw(&mut Crt::new(Monitor::Clean), &src);
        for y in 0..H {
            for x in 0..W {
                assert_eq!(dst[2 * y * (W + 3) + x], src[y * W + x]);
                assert_eq!(dst[(2 * y + 1) * (W + 3) + x], src[y * W + x]);
            }
        }
    }

    #[test]
    fn every_crt_has_scanlines() {
        let white = vec![0xFFFFFF; W * H];
        for m in Monitor::ALL.into_iter().filter(|&m| m != Monitor::Clean) {
            let dst = draw(&mut Crt::new(m), &white);
            let x = W / 2 + 1;
            let lum = |p: u32| { let (r, g, b) = rgb(p); r + g + b };
            // Lines 0-1: clear of a grille's damper wires.
            let (lit, gap) = (lum(dst[x]), lum(dst[(W + 3) + x]));
            assert!(gap < lit, "{m:?}: gap line {gap} not darker than lit {lit}");
        }
    }

    #[test]
    fn monochrome_monitors_show_one_phosphor_color() {
        // Pure red and pure blue both come out in the phosphor's hue.
        for (m, dominant) in [(Monitor::Green, 1), (Monitor::Amber, 0)] {
            for src_px in [0xFF0000, 0x0000FF, 0xFFFFFF] {
                let dst = draw(&mut Crt::new(m), &vec![src_px; W * H]);
                let (r, g, b) = rgb(dst[2 * (W + 3) + W / 2]);
                let c = [r, g, b];
                assert!(c[dominant] > 0 && c.iter().all(|&v| v <= c[dominant]), "{m:?} {src_px:06X} -> {c:?}");
            }
        }
    }

    #[test]
    fn phosphors_glow_after_the_picture_goes_dark() {
        let (white, black) = (vec![0xFFFFFF; W * H], vec![0; W * H]);
        for (m, glows) in [(Monitor::Clean, false), (Monitor::AppleColorRgb, false), (Monitor::Green, true), (Monitor::Amber, true)] {
            let mut crt = Crt::new(m);
            draw(&mut crt, &white);
            let dst = draw(&mut crt, &black);
            assert_eq!(dst[2 * (W + 3) + W / 2] != 0, glows, "{m:?}");
            // ...and the afterglow fades away.
            let mut last = 0;
            for _ in 0..60 { last = draw(&mut crt, &black)[2 * (W + 3) + W / 2]; }
            assert_eq!(last, 0, "{m:?} never went dark");
        }
    }

    #[test]
    fn composite_smears_color_but_not_brightness_edges() {
        // A single red pixel on black: its color reaches two pixels out on
        // a composite set but not on the RGB monitor.
        let mut src = vec![0; W * H];
        for y in 0..H { src[y * W + 6] = 0xFF0000; }
        let red_at = |m, x| rgb(draw(&mut Crt::new(m), &src)[2 * (W + 3) + x]).0;
        assert!(red_at(Monitor::Composite, 8) > 0);
        assert_eq!(red_at(Monitor::AppleColorRgb, 8), 0);
    }

    // A bare look for structure tests: no blur, mask or vignette in the way.
    fn bare() -> Look {
        Look { tint: None, blur: 0.0, chroma_smear: false, gap: 1.0, mask: 0.0, mask_kind: MaskKind::ShadowMask, order: Order::Rgb, decay: 0.0, vignette: 0.0, gain: 1.0 }
    }

    fn render_big(crt: &mut Crt, src: &[u32], w: usize, h: usize) -> Vec<u32> {
        let mut dst = vec![0; w * 2 * h];
        crt.render(src, w, h, &mut dst, w);
        dst
    }

    #[test]
    fn a_new_tube_holds_still_and_a_failing_one_does_not() {
        let (w, h) = (64, 32);
        let src: Vec<u32> = (0..w * h).map(|i| if i % 7 < 3 { 0xFFFFFF } else { 0x202020 }).collect();
        for (age, moves) in [(Age::New, false), (Age::Failing, true)] {
            let mut crt = Crt::new(Monitor::AppleColorRgb).with_age(age);
            let a = render_big(&mut crt, &src, w, h);
            let frames: Vec<Vec<u32>> = (0..20).map(|_| render_big(&mut crt, &src, w, h)).collect();
            assert_eq!(frames.iter().any(|f| *f != a), moves, "{age:?}");
        }
    }

    #[test]
    fn misconvergence_pulls_red_and_blue_apart_toward_the_edge() {
        // One white column near the left edge: where do red and blue land?
        let (w, h) = (64, 8);
        let mut src = vec![0; w * h];
        for y in 0..h { src[y * w + 4] = 0xFFFFFF; }
        let centroid = |dst: &[u32], shift: u32| {
            let row = &dst[4 * w..5 * w];
            let (mut sum, mut wsum) = (0.0, 0.0);
            for (x, p) in row.iter().enumerate() { let v = (p >> shift & 0xFF) as f32; sum += x as f32 * v; wsum += v; }
            sum / wsum
        };
        for (age, apart) in [(Age::New, false), (Age::Failing, true)] {
            let dst = render_big(&mut Crt::from_look(bare(), age), &src, w, h);
            let d = (centroid(&dst, 16) - centroid(&dst, 0)).abs();
            assert_eq!(d > 1.0, apart, "{age:?}: red/blue {d:.2} px apart");
        }
    }

    #[test]
    fn a_mono_tube_has_one_gun_and_cannot_misconverge() {
        let (w, h) = (64, 8);
        let mut src = vec![0; w * h];
        for y in 0..h { src[y * w + 4] = 0xFFFFFF; }
        let failing = render_big(&mut Crt::from_look(Look { tint: Some([1.0, 1.0, 1.0]), ..bare() }, Age::Failing), &src, w, h);
        for p in failing {
            let (r, g, b) = rgb(p);
            assert!(r == g && g == b, "{p:06X}");
        }
    }

    fn lit_phase(dst: &[u32], w: usize, oy: usize, shift: u32) -> usize {
        (0..3).max_by_key(|&x| dst[oy * w + 8 + x] >> shift & 0xFF).unwrap()
    }

    #[test]
    fn phosphor_order_is_rgb_or_bgr() {
        let (w, h) = (32, 8);
        let white = vec![0xFFFFFF; w * h];
        for (order, step) in [(Order::Rgb, 1), (Order::Bgr, 2)] {
            let look = Look { mask: 0.6, mask_kind: MaskKind::ApertureGrille, order, ..bare() };
            let dst = render_big(&mut Crt::from_look(look, Age::New), &white, w, h);
            let (r, g) = (lit_phase(&dst, w, 2, 16), lit_phase(&dst, w, 2, 8));
            assert_eq!(g, (r + step) % 3, "{order:?}");
        }
    }

    #[test]
    fn an_aperture_grille_is_unbroken_stripes_with_two_damper_wires() {
        let (w, h) = (32, 60);
        let white = vec![0xFFFFFF; w * h];
        let look = Look { mask: 0.6, mask_kind: MaskKind::ApertureGrille, ..bare() };
        let dst = render_big(&mut Crt::from_look(look, Age::New), &white, w, h);
        let row = |oy: usize| &dst[oy * w..(oy + 1) * w];
        let differing: Vec<usize> = (1..2 * h).filter(|&oy| row(oy) != row(0)).collect();
        assert_eq!(differing.len(), 2, "rows unlike the first: {differing:?}");
        // The wires sit about a third and two thirds of the way down, and are dark.
        assert!(differing[0].abs_diff(2 * h / 3) <= 2 && differing[1].abs_diff(4 * h / 3) <= 2, "{differing:?}");
        assert!(row(differing[0])[9] >> 8 & 0xFF < row(0)[9] >> 8 & 0xFF);
    }

    #[test]
    fn a_shadow_mask_staggers_its_triads_and_a_slot_mask_breaks_its_stripes() {
        let (w, h) = (32, 8);
        let white = vec![0xFFFFFF; w * h];
        let shadow = render_big(&mut Crt::from_look(Look { mask: 0.6, mask_kind: MaskKind::ShadowMask, ..bare() }, Age::New), &white, w, h);
        assert_ne!(lit_phase(&shadow, w, 0, 16), lit_phase(&shadow, w, 2, 16), "alternate lines shift the triads");
        let slot = render_big(&mut Crt::from_look(Look { mask: 0.6, mask_kind: MaskKind::SlotMask, ..bare() }, Age::New), &white, w, h);
        let column: Vec<u32> = (0..2 * h).map(|oy| slot[oy * w + 9]).collect();
        assert!(column.iter().any(|&p| p != column[0]), "a slot column is broken by bars");
        assert_eq!(lit_phase(&slot, w, 0, 16), lit_phase(&slot, w, 2, 16), "but the stripes don't stagger");
    }

    #[test]
    fn a_hum_bar_rolls_down_the_screen() {
        let (w, h) = (16, 60);
        let gray = vec![0x808080; w * h];
        let mut crt = Crt::from_look(bare(), Age::Failing);
        let darkest = |dst: &[u32]| (0..2 * h).step_by(2).min_by_key(|&oy| dst[oy * w + 8] >> 8 & 0xFF).unwrap();
        let a = darkest(&render_big(&mut crt, &gray, w, h));
        for _ in 0..20 { render_big(&mut crt, &gray, w, h); }
        let b = darkest(&render_big(&mut crt, &gray, w, h));
        assert_ne!(a, b, "the bar moved");
    }

    #[test]
    fn faults_wander_but_stay_bounded() {
        // The red/blue fringe on a failing tube drifts over a few minutes,
        // and never collapses or runs away.
        let (w, h) = (64, 4);
        let mut src = vec![0; w * h];
        for y in 0..h { src[y * w + 4] = 0xFFFFFF; }
        let mut crt = Crt::from_look(bare(), Age::Failing);
        let mut seps = Vec::new();
        for f in 0..60 * 120 {
            let dst = render_big(&mut crt, &src, w, h);
            if f % 600 != 0 { continue; }
            let peak = |shift: u32| (0..w).max_by_key(|&x| dst[2 * w + x] >> shift & 0xFF).unwrap() as i32;
            seps.push(peak(16) - peak(0));
        }
        assert!(seps.iter().all(|&d| (2..=8).contains(&d)), "{seps:?}");
        assert!(seps.iter().any(|&d| d != seps[0]), "the fringe never moved: {seps:?}");
    }
}

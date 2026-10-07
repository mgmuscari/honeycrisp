//! CRT looks: a post-process from the emulated framebuffer to the window,
//! after the agent's vision tap (which reads `sys.fb` inside `run_frame`), so
//! the agent always sees clean pixels whatever monitor is on the desk.
//!
//! Geometry is never changed (no curvature): each framebuffer line becomes
//! two window lines exactly as without an effect, so pointer mapping holds.
//!
//! NOT-FROM-SCHEMATIC: all of it. The monitors are impressions, not models.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Monitor {
    /// Sharp line-doubled pixels: no effect.
    #[default]
    Clean,
    /// AppleColor RGB (A2M6014), the IIgs's own monitor: fine mask, soft scanlines.
    AppleColorRgb,
    /// A composite color TV: smeared chroma, coarse mask, dark scanlines.
    Composite,
    /// Monitor II: P1 green phosphor with a short afterglow.
    Green,
    /// An amber monochrome monitor: long afterglow.
    Amber,
    /// Apple Monochrome Monitor: P4 paper-white.
    White,
}

impl Monitor {
    pub const ALL: [Monitor; 6] = [Monitor::Clean, Monitor::AppleColorRgb, Monitor::Composite, Monitor::Green, Monitor::Amber, Monitor::White];

    /// The `--crt` name.
    pub fn name(self) -> &'static str {
        match self {
            Monitor::Clean => "clean",
            Monitor::AppleColorRgb => "rgb",
            Monitor::Composite => "composite",
            Monitor::Green => "green",
            Monitor::Amber => "amber",
            Monitor::White => "white",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Monitor::Clean => "Clean pixels (no effect)",
            Monitor::AppleColorRgb => "AppleColor RGB",
            Monitor::Composite => "Composite color TV",
            Monitor::Green => "Monitor II (green)",
            Monitor::Amber => "Amber monochrome",
            Monitor::White => "Apple Monochrome (paper-white)",
        }
    }

    pub fn from_name(s: &str) -> Option<Monitor> {
        Monitor::ALL.into_iter().find(|m| m.name() == s)
    }

    fn look(self) -> Look {
        let base = Look { tint: None, blur: 0.0, chroma_smear: false, gap: 1.0, mask: 0.0, decay: 0.0, vignette: 0.0, gain: 1.0 };
        match self {
            Monitor::Clean => base,
            Monitor::AppleColorRgb => Look { blur: 0.12, gap: 0.55, mask: 0.22, vignette: 0.12, gain: 1.25, ..base },
            Monitor::Composite => Look { blur: 0.2, chroma_smear: true, gap: 0.4, mask: 0.35, vignette: 0.25, gain: 1.4, ..base },
            Monitor::Green => Look { tint: Some([0.25, 1.0, 0.35]), blur: 0.18, gap: 0.35, decay: 0.55, vignette: 0.15, gain: 1.3, ..base },
            Monitor::Amber => Look { tint: Some([1.0, 0.62, 0.08]), blur: 0.18, gap: 0.4, decay: 0.7, vignette: 0.15, gain: 1.3, ..base },
            Monitor::White => Look { tint: Some([0.9, 0.94, 1.0]), blur: 0.15, gap: 0.45, decay: 0.3, vignette: 0.12, gain: 1.2, ..base },
        }
    }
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
    /// Shadow-mask strength: how much the two off-phase channels dim.
    mask: f32,
    /// Afterglow: the fraction of last frame's light that survives.
    decay: f32,
    /// Corner darkening.
    vignette: f32,
    /// Makes up the light lost to gaps and mask.
    gain: f32,
}

pub struct Crt {
    monitor: Monitor,
    /// Processed framebuffer lines, linear 0..1 RGB.
    rows: Vec<[f32; 3]>,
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

impl Crt {
    pub fn new(monitor: Monitor) -> Self {
        Crt { monitor, rows: Vec::new(), glow: Vec::new() }
    }

    pub fn monitor(&self) -> Monitor {
        self.monitor
    }

    /// Draw the `w` x `h` framebuffer `src` into `dst` (row pitch `stride`)
    /// as `w` x `2h`, leaving the rest of each `dst` row alone.
    pub fn render(&mut self, src: &[u32], w: usize, h: usize, dst: &mut [u32], stride: usize) {
        if self.monitor == Monitor::Clean {
            for (y, row) in src.chunks(w).take(h).enumerate() {
                dst[2 * y * stride..2 * y * stride + w].copy_from_slice(row);
                dst[(2 * y + 1) * stride..(2 * y + 1) * stride + w].copy_from_slice(row);
            }
            return;
        }
        let look = self.monitor.look();
        self.rows.resize(w * h, [0.0; 3]);
        self.glow.resize(w * 2 * h, [0.0; 3]);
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
        let (cx, cy) = (w as f32 / 2.0, h as f32);
        for oy in 0..2 * h {
            let y = oy / 2;
            let gap = oy % 2 == 1;
            let vy = (oy as f32 + 0.5 - cy) / cy;
            for x in 0..w {
                // A gap line is dim light spilled from the lines either side.
                let c = if gap {
                    let (a, b) = (self.rows[y * w + x], self.rows[(y + 1).min(h - 1) * w + x]);
                    [(a[0] + b[0]) * 0.5 * look.gap, (a[1] + b[1]) * 0.5 * look.gap, (a[2] + b[2]) * 0.5 * look.gap]
                } else {
                    self.rows[y * w + x]
                };
                let vx = (x as f32 + 0.5 - cx) / cx;
                let v = 1.0 - look.vignette * (vx * vx + vy * vy) * 0.5;
                let mut m = [1.0 - look.mask; 3];
                m[x % 3] = 1.0;
                let g = &mut self.glow[oy * w + x];
                for k in 0..3 {
                    let lit = c[k] * m[k] * v * look.gain;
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
        assert_eq!(Monitor::from_name("trinitron"), None);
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
            let (lit, gap) = (lum(dst[2 * (W + 3) + x]), lum(dst[3 * (W + 3) + x]));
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
}

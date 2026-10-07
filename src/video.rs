//! Video: the Mega II scans classic Apple II modes out of banks $E0/$E1 and
//! hands a 4-bit color index (RGB1/2/4/8, sheet 2) to the VGC; the VGC adds
//! super hi-res and the border and drives 12-bit RGB (VID0-11, sheet 3).
//!
//! NOT-FROM-SCHEMATIC: mode switches, memory layouts, the 16-color palette
//! and the character generator (mask ROM inside the Mega II; `font.txt` is
//! a stand-in drawn for this emulator).

pub const ACTIVE_W: usize = 640;
pub const ACTIVE_H: usize = 200;
pub const BORDER_X: usize = 32;
pub const BORDER_Y: usize = 16;
pub const FB_W: usize = ACTIVE_W + 2 * BORDER_X;
pub const FB_H: usize = ACTIVE_H + 2 * BORDER_Y;
/// Classic 280/560-pixel modes are centred in the 640-pixel active area.
const CLASSIC_X: usize = (ACTIVE_W - 560) / 2;

/// IIgs colors for Apple II color numbers, as 12-bit $0RGB.
const IIGS_COLORS: [u16; 16] = [
    0x000, 0xD03, 0x009, 0xD2D, 0x072, 0x555, 0x22F, 0x6AF,
    0x850, 0xF60, 0xAAA, 0xF98, 0x1D0, 0xFF0, 0x4F9, 0xFFF,
];

pub fn rgb12(c: u16) -> u32 {
    let n = |v: u16| ((v & 0xF) as u32) * 0x11;
    n(c >> 8) << 16 | n(c >> 4) << 8 | n(c)
}

fn color(i: u8) -> u32 {
    rgb12(IIGS_COLORS[(i & 0xF) as usize])
}

#[derive(Clone, Debug)]
pub struct VideoState {
    pub text: bool,
    pub mixed: bool,
    pub page2: bool,
    pub hires: bool,
    pub col80: bool,
    pub altchar: bool,
    pub store80: bool,
    /// AN3 low = double hi-res enabled ($C05E).
    pub dhires: bool,
    /// $C029 NEWVIDEO.
    pub newvideo: u8,
    /// $C022: text foreground (high nibble) / background (low nibble).
    pub tbcolor: u8,
    pub border: u8,
    pub mono: bool,
}

impl Default for VideoState {
    fn default() -> Self {
        VideoState {
            text: true, mixed: false, page2: false, hires: false, col80: false, altchar: false,
            store80: false, dhires: false, newvideo: 0x01, tbcolor: 0xF2, border: 0x2, mono: false,
        }
    }
}

pub struct Font {
    /// Glyph rows for codes $20-$7F, bit 4 = leftmost of 5 columns.
    glyphs: [[u8; 8]; 96],
}

impl Font {
    pub fn load() -> Self {
        let mut glyphs = [[0u8; 8]; 96];
        let rows: Vec<&str> = include_str!("font.txt")
            .lines()
            .filter(|l| !l.starts_with("//") && !l.trim().is_empty())
            .collect();
        assert_eq!(rows.len(), 42, "font.txt must hold 6 bands of 7 rows");
        for (r, line) in rows.iter().enumerate() {
            let (band, row) = (r / 7, r % 7);
            for (i, cell) in line.split_whitespace().enumerate() {
                let bits = cell.bytes().fold(0u8, |acc, b| acc << 1 | (b == b'#') as u8);
                glyphs[band * 16 + i][row] = bits;
            }
        }
        Font { glyphs }
    }

    /// 7-pixel-wide row of a character cell, bit 6 = leftmost pixel.
    pub fn row(&self, code: u8, row: usize) -> u8 {
        let c = (code & 0x7F).max(0x20);
        self.glyphs[(c - 0x20) as usize][row] << 1
    }
}

/// What an Apple II screen byte draws: glyph code and whether it is inverse.
fn char_cell(b: u8, altchar: bool, flash_on: bool) -> (u8, bool) {
    let upper = |c: u8| if c & 0x3F < 0x20 { (c & 0x1F) | 0x40 } else { c & 0x3F };
    match b {
        0x00..=0x3F => (upper(b), true),
        0x40..=0x5F if altchar => (0x7F, false), // MouseText: not reproduced
        0x60..=0x7F if altchar => (b, true),
        0x40..=0x7F => (upper(b), flash_on),
        0x80..=0xDF => (upper(b & 0x7F), false),
        _ => (b & 0x7F, false),
    }
}

pub fn text_addr(page2: bool, row: usize) -> usize {
    (if page2 { 0x800 } else { 0x400 }) + (row & 7) * 0x80 + (row >> 3) * 0x28
}

pub fn hires_addr(page2: bool, y: usize) -> usize {
    (if page2 { 0x4000 } else { 0x2000 }) + (y & 7) * 0x400 + ((y >> 3) & 7) * 0x80 + (y >> 6) * 0x28
}

pub struct Renderer {
    font: Font,
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer { font: Font::load() }
    }
}

impl Renderer {
    /// Render scanline `line` (0..262) into `fb`; `frame` drives flashing text.
    pub fn line<S: crate::board::SlowRam + ?Sized>(&self, v: &VideoState, slow: &S, line: usize, frame: u64, fb: &mut [u32]) {
        let border = color(v.border);
        let fy = line + BORDER_Y;
        if line >= ACTIVE_H + BORDER_Y && line < 262 - BORDER_Y { return; }
        let fy = if line >= 262 - BORDER_Y { line - (262 - BORDER_Y) } else { fy };
        let row = &mut fb[fy * FB_W..(fy + 1) * FB_W];
        if line >= ACTIVE_H || fy < BORDER_Y {
            row.fill(border);
            return;
        }
        row[..BORDER_X].fill(border);
        row[BORDER_X + ACTIVE_W..].fill(border);
        let act = &mut row[BORDER_X..BORDER_X + ACTIVE_W];
        if v.newvideo & 0x80 != 0 {
            shr_line(slow, line, act);
            return;
        }
        act[..CLASSIC_X].fill(border);
        act[CLASSIC_X + 560..].fill(border);
        let px = &mut act[CLASSIC_X..CLASSIC_X + 560];
        if line >= 192 {
            px.fill(border);
            return;
        }
        let page2 = v.page2 && !v.store80;
        let text = v.text || (v.mixed && line >= 160);
        let dbl = v.col80 && v.dhires;
        if text {
            self.text_line(v, slow, page2, line, frame, px);
        } else if v.hires && dbl {
            dhires_line(v, slow, page2, line, px);
        } else if v.hires {
            hires_line(v, slow, page2, line, px);
        } else {
            lores_line(slow, page2, line, dbl, px);
        }
    }

    fn text_line<S: crate::board::SlowRam + ?Sized>(&self, v: &VideoState, slow: &S, page2: bool, line: usize, frame: u64, px: &mut [u32]) {
        let (fg, bg) = if v.mono { (0xFFFFFF, 0) } else { (color(v.tbcolor >> 4), color(v.tbcolor)) };
        let base = text_addr(page2, line / 8);
        let flash_on = (frame / 16) & 1 == 1;
        let cols = if v.col80 { 80 } else { 40 };
        let w = 560 / cols;
        for c in 0..cols {
            let b = if v.col80 {
                slow.at((c & 1 == 0) as usize * 0x1_0000 + base + c / 2)
            } else {
                slow.at(base + c)
            };
            let (code, inv) = char_cell(b, v.altchar, flash_on);
            let bits = self.font.row(code, line & 7);
            for x in 0..7 {
                let on = (bits >> (6 - x)) & 1 == 1;
                let p = if on != inv { fg } else { bg };
                let x0 = c * w + x * w / 7;
                px[x0..x0 + w / 7].fill(p);
            }
        }
    }
}

fn lores_line<S: crate::board::SlowRam + ?Sized>(slow: &S, page2: bool, line: usize, dbl: bool, px: &mut [u32]) {
    let base = text_addr(page2, line / 8);
    let shift = if line & 4 != 0 { 4 } else { 0 };
    if dbl {
        for c in 0..80 {
            let b = slow.at((c & 1 == 0) as usize * 0x1_0000 + base + c / 2) >> shift;
            // Aux nibbles are stored rotated one bit in double lo-res.
            let n = if c & 1 == 0 { (b << 1 | b >> 3) & 0xF } else { b & 0xF };
            px[c * 7..c * 7 + 7].fill(color(n));
        }
    } else {
        for c in 0..40 {
            px[c * 14..c * 14 + 14].fill(color(slow.at(base + c) >> shift));
        }
    }
}

fn hires_line<S: crate::board::SlowRam + ?Sized>(v: &VideoState, slow: &S, page2: bool, line: usize, px: &mut [u32]) {
    let base = hires_addr(page2, line);
    let mut bits = [false; 282];
    let mut shifted = [false; 280];
    for c in 0..40 {
        let b = slow.at(base + c);
        for i in 0..7 {
            bits[1 + c * 7 + i] = (b >> i) & 1 == 1;
            shifted[c * 7 + i] = b & 0x80 != 0;
        }
    }
    for x in 0..280 {
        let on = bits[x + 1];
        let p = if !on {
            0
        } else if v.mono || bits[x] || bits[x + 2] {
            0xFFFFFF
        } else {
            // Purple/green on even/odd columns, blue/orange when shifted.
            color(match (shifted[x], x & 1) { (false, 0) => 3, (false, _) => 12, (true, 0) => 6, (true, _) => 9 })
        };
        px[x * 2] = p;
        px[x * 2 + 1] = p;
    }
}

fn dhires_line<S: crate::board::SlowRam + ?Sized>(v: &VideoState, slow: &S, page2: bool, line: usize, px: &mut [u32]) {
    let base = hires_addr(page2, line);
    let mut bits = [false; 560];
    for c in 0..80 {
        let b = slow.at((c & 1 == 0) as usize * 0x1_0000 + base + c / 2);
        for i in 0..7 {
            bits[c * 7 + i] = (b >> i) & 1 == 1;
        }
    }
    let mono = v.mono || v.newvideo & 0x20 != 0;
    for g in 0..140 {
        let n = (0..4).fold(0u8, |acc, i| acc | (bits[g * 4 + i] as u8) << i);
        for i in 0..4 {
            let x = g * 4 + i;
            px[x] = if mono { if bits[x] { 0xFFFFFF } else { 0 } } else { color(n) };
        }
    }
}

/// Super hi-res: pixels $E1:2000, SCBs $E1:9D00, palettes $E1:9E00.
fn shr_line<S: crate::board::SlowRam + ?Sized>(slow: &S, line: usize, px: &mut [u32]) {
    let e1 = 0x1_0000;
    let scb = slow.at(e1 + 0x9D00 + line);
    let pal = e1 + 0x9E00 + (scb & 0xF) as usize * 32;
    let entry = |i: usize| rgb12(slow.at(pal + i * 2) as u16 | (slow.at(pal + i * 2 + 1) as u16) << 8);
    let data: [u8; 160] = std::array::from_fn(|i| slow.at(e1 + 0x2000 + line * 160 + i));
    if scb & 0x80 != 0 {
        for (i, &b) in data.iter().enumerate() {
            for p in 0..4 {
                let v = (b >> (6 - 2 * p)) & 3;
                // Columns 0..3 of each byte use palette slots 8-11,12-15,0-3,4-7.
                let slot = [8, 12, 0, 4][p] + v as usize;
                px[i * 4 + p] = entry(slot);
            }
        }
    } else {
        let fill = scb & 0x20 != 0;
        let mut last = 0usize;
        for (i, &b) in data.iter().enumerate() {
            for (k, n) in [(b >> 4) as usize, (b & 0xF) as usize].into_iter().enumerate() {
                let n = if fill && n == 0 { last } else { n };
                last = n;
                let x = i * 4 + k * 2;
                px[x] = entry(n);
                px[x + 1] = entry(n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fb() -> Vec<u32> {
        vec![0x123456; FB_W * FB_H]
    }

    fn at(fb: &[u32], x: usize, y: usize) -> u32 {
        fb[(y + BORDER_Y) * FB_W + BORDER_X + x]
    }

    #[test]
    fn font_has_distinct_glyphs() {
        let f = Font::load();
        assert_eq!(f.glyphs[(b'A' - 0x20) as usize][0], 0b00100);
        assert_eq!(f.glyphs[(b'0' - 0x20) as usize][3], 0b10101);
        assert_eq!(f.glyphs[0], [0; 8]);
        for i in 1..95 {
            assert_ne!(f.glyphs[i], [0; 8], "glyph ${:02X} empty", i + 0x20);
        }
    }

    #[test]
    fn text_mode_draws_normal_and_inverse() {
        let r = Renderer::default();
        let mut slow = vec![0u8; 0x2_0000];
        slow[0x400] = 0xC1; // normal 'A'
        slow[0x401] = 0x01; // inverse 'A'
        let v = VideoState { tbcolor: 0xF0, ..Default::default() };
        let mut f = fb();
        r.line(&v, &slow, 0, 0, &mut f);
        // 'A' row 0 = ..#.. -> pixel 3 of 7 lit (each 2 px wide in 40 col).
        assert_eq!(at(&f, CLASSIC_X + 6, 0), 0xFFFFFF);
        assert_eq!(at(&f, CLASSIC_X, 0), 0);
        assert_eq!(at(&f, CLASSIC_X + 14, 0), 0xFFFFFF, "inverse background");
        assert_eq!(at(&f, CLASSIC_X + 14 + 6, 0), 0, "inverse glyph");
        assert_eq!(f[BORDER_Y * FB_W], color(2), "left border");
    }

    #[test]
    fn lores_uses_nibble_per_half_row() {
        let r = Renderer::default();
        let mut slow = vec![0u8; 0x2_0000];
        slow[0x400] = 0x9F;
        let v = VideoState { text: false, ..Default::default() };
        let mut f = fb();
        r.line(&v, &slow, 0, 0, &mut f);
        r.line(&v, &slow, 4, 0, &mut f);
        assert_eq!(at(&f, CLASSIC_X, 0), 0xFFFFFF);
        assert_eq!(at(&f, CLASSIC_X, 4), color(9));
    }

    #[test]
    fn hires_white_and_artifact_color() {
        let r = Renderer::default();
        let mut slow = vec![0u8; 0x2_0000];
        slow[0x2000] = 0b0000_0011; // two adjacent dots: white
        slow[0x2001] = 0b0000_0001; // lone even dot at x=7 (odd col): green
        let v = VideoState { text: false, hires: true, ..Default::default() };
        let mut f = fb();
        r.line(&v, &slow, 0, 0, &mut f);
        assert_eq!(at(&f, CLASSIC_X, 0), 0xFFFFFF);
        assert_eq!(at(&f, CLASSIC_X + 14, 0), color(12));
    }

    #[test]
    fn shr_320_and_640_pixels_follow_scb_and_palette() {
        let r = Renderer::default();
        let mut slow = vec![0u8; 0x2_0000];
        let e1 = 0x1_0000;
        slow[e1 + 0x9E00 + 2] = 0x00; // palette 0 color 1 = $F00 red
        slow[e1 + 0x9E00 + 3] = 0x0F;
        slow[e1 + 0x2000] = 0x10;
        let v = VideoState { newvideo: 0xC1, ..Default::default() };
        let mut f = fb();
        r.line(&v, &slow, 0, 0, &mut f);
        assert_eq!(at(&f, 0, 0), 0xFF0000);
        assert_eq!(at(&f, 2, 0), 0x000000);
        // 640 mode: pixel 2 of a byte, value 1 -> palette slot 1.
        slow[e1 + 0x9D00 + 1] = 0x80;
        slow[e1 + 0x2000 + 160] = 0b00_00_01_00;
        r.line(&v, &slow, 1, 0, &mut f);
        assert_eq!(at(&f, 2, 1), 0xFF0000);
        assert_eq!(at(&f, 0, 1), rgb12(0));
    }

    #[test]
    fn shr_fill_mode_repeats_last_color() {
        let r = Renderer::default();
        let mut slow = vec![0u8; 0x2_0000];
        let e1 = 0x1_0000;
        slow[e1 + 0x9D00] = 0x20;
        slow[e1 + 0x9E00 + 2] = 0xFF;
        slow[e1 + 0x2000] = 0x10;
        let v = VideoState { newvideo: 0xC1, ..Default::default() };
        let mut f = fb();
        r.line(&v, &slow, 0, 0, &mut f);
        assert_eq!(at(&f, 2, 0), rgb12(0xFF));
        assert_eq!(at(&f, 200, 0), rgb12(0xFF));
    }
}

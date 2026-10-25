//! The activity lights (blinkenlights): each from the signal that drove
//! it on the real hardware, collected once a frame as "lit at any time
//! during the frame", so a short command flickers as a real LED does.
//!
//! - The 5.25" Disk II's IN USE and the 3.5" drive's light: the drive's
//!   enable line, which the IWM drives from its motor-on (with the one
//!   second motor-off delay) to the selected drive (iwm.rs). For the 3.5"
//!   drive this is [INF]: its light is taken to follow /ENABLE, as the
//!   Disk II's does.
//! - The hard disk: [QPM] §2.4.6 p.2-8, the ProDrive's faceplate LED is
//!   lit from the beginning of a command until it completes or is
//!   aborted (scsi::Target), one per SCSI ID.
//! - The modem: the Hayes front panel (modem::Modem::take_leds).
//!
//! A frame's lights are one word: no cost when nothing is lit.

/// One frame's lights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leds(pub u32);

impl Leds {
    /// The 5.25" drives 1 and 2.
    pub const DISK525: [u32; 2] = [1 << 0, 1 << 1];
    /// The 3.5" drives 1 and 2.
    pub const DISK35: [u32; 2] = [1 << 2, 1 << 3];
    /// The hard disks: bit HD_SHIFT + SCSI ID.
    pub const HD_SHIFT: u32 = 8;
    /// The modem is on (its panel shows).
    pub const MODEM: u32 = 1 << 16;
    pub const MR: u32 = 1 << 17;
    pub const TR: u32 = 1 << 18;
    pub const SD: u32 = 1 << 19;
    pub const RD: u32 = 1 << 20;
    pub const OH: u32 = 1 << 21;
    pub const CD: u32 = 1 << 22;
    pub const AA: u32 = 1 << 23;
    pub const HS: u32 = 1 << 24;
    /// The Hayes panel, left to right, with its labels.
    pub const PANEL: [(u32, &'static str); 8] = [
        (Leds::HS, "HS"), (Leds::AA, "AA"), (Leds::CD, "CD"), (Leds::OH, "OH"),
        (Leds::RD, "RD"), (Leds::SD, "SD"), (Leds::TR, "TR"), (Leds::MR, "MR"),
    ];

    pub fn lit(self, bit: u32) -> bool {
        self.0 & bit != 0
    }

    pub fn hd(self, id: u8) -> bool {
        self.0 >> (Leds::HD_SHIFT + id as u32) & 1 != 0
    }
}

/// What sits on the machine, for the lights to show: each floppy drive's
/// kind (None: empty), the hard disks' IDs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Present {
    /// Disk 1 and 2: Some(true) a 3.5" disk, Some(false) a 5.25" one.
    pub disks: [Option<bool>; 2],
    /// A bit per SCSI ID.
    pub hds: u8,
}

/// One light to draw: its label, whether it's lit, its colour lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lamp {
    pub label: String,
    pub lit: bool,
    pub color: u32,
}

/// The lamps' colours. The ProDrive's is green ([QPM] §2.4.6); the Disk
/// II's IN USE light is red; the 3.5" drive's green and the Smartmodem's
/// red are [INF].
pub const DISK525_RGB: u32 = 0xFF3020;
pub const DISK35_RGB: u32 = 0x40FF40;
pub const HD_RGB: u32 = 0x40FF40;
pub const MODEM_RGB: u32 = 0xFF3020;

impl Leds {
    /// The lamps for what's present, drives first, then the hard disks by
    /// ID, then (if the modem is on) its panel. Empty: nothing to show.
    pub fn lamps(self, p: Present) -> Vec<Lamp> {
        let mut v = Vec::new();
        for (d, kind) in p.disks.iter().enumerate() {
            let Some(is35) = *kind else { continue };
            let (bit, color) = if is35 { (Leds::DISK35[d], DISK35_RGB) } else { (Leds::DISK525[d], DISK525_RGB) };
            v.push(Lamp { label: format!("D{}", d + 1), lit: self.lit(bit), color });
        }
        for id in 0..7u8 {
            if p.hds >> id & 1 != 0 {
                v.push(Lamp { label: format!("HD{id}"), lit: self.hd(id), color: HD_RGB });
            }
        }
        if self.lit(Leds::MODEM) {
            for (bit, name) in Leds::PANEL {
                v.push(Lamp { label: name.into(), lit: self.lit(bit), color: MODEM_RGB });
            }
        }
        v
    }
}

/// A lamp's face: LAMP_W x LAMP_H screen pixels, then its label.
pub const LAMP_W: usize = 14;
pub const LAMP_H: usize = 10;
const GAP: usize = 10;
const LABEL_RGB: u32 = 0x9A9A9A;

/// The colour of a dark lamp: its own, at a sixth.
pub fn dark(color: u32) -> u32 {
    let c = |s: u32| ((color >> s & 0xFF) / 6) << s;
    c(16) | c(8) | c(0)
}

/// Draw `lamps` in a row ending at `right`, glyphs 16 pixels tall from
/// `top` (the character generator's, doubled as the guest's text is):
/// each a lamp and its label. Nothing to draw costs nothing.
pub fn draw(buf: &mut [u32], stride: usize, right: usize, top: usize, lamps: &[Lamp], font: &crate::video::Font) {
    if lamps.is_empty() { return; }
    const CELL: usize = 7;
    let width: usize = lamps.iter().map(|l| LAMP_W + 3 + l.label.len() * CELL + GAP).sum::<usize>() - GAP;
    let mut x = right.saturating_sub(width);
    for l in lamps {
        let face = if l.lit { l.color } else { dark(l.color) };
        for y in top + 3..top + 3 + LAMP_H {
            buf[y * stride + x..y * stride + x + LAMP_W].fill(face);
        }
        x += LAMP_W + 3;
        for ch in l.label.chars() {
            for gy in 0..8 {
                let bits = font.row(ch as u8, gy);
                for gx in 0..CELL {
                    if bits & (0x40 >> gx) != 0 {
                        let y = top + gy * 2;
                        buf[y * stride + x + gx] = LABEL_RGB;
                        buf[(y + 1) * stride + x + gx] = LABEL_RGB;
                    }
                }
            }
            x += CELL;
        }
        x += GAP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leds_lamps_show_what_is_present() {
        let none = Leds(Leds::DISK525[0]).lamps(Present::default());
        assert!(none.is_empty(), "no drives, no modem: nothing");
        let p = Present { disks: [Some(false), Some(true)], hds: 1 << 2 };
        let l = Leds(Leds::DISK525[0] | 1 << (Leds::HD_SHIFT + 2)).lamps(p);
        let names: Vec<(&str, bool)> = l.iter().map(|l| (l.label.as_str(), l.lit)).collect();
        assert_eq!(names, [("D1", true), ("D2", false), ("HD2", true)]);
        let m = Leds(Leds::MODEM | Leds::MR | Leds::CD).lamps(Present::default());
        let names: Vec<(&str, bool)> = m.iter().map(|l| (l.label.as_str(), l.lit)).collect();
        assert_eq!(names, [("HS", false), ("AA", false), ("CD", true), ("OH", false), ("RD", false), ("SD", false), ("TR", false), ("MR", true)]);
    }

    /// The window's lights: a lit lamp in its colour, a dark one dim, the
    /// row right-aligned; nothing touched when there's nothing to show.
    #[test]
    fn leds_draw_lit_and_dark_lamps_and_nothing_when_empty() {
        let font = crate::video::Font::load();
        let (w, h) = (300, 20);
        let mut buf = vec![0u32; w * h];
        draw(&mut buf, w, 290, 2, &[], &font);
        assert!(buf.iter().all(|&p| p == 0), "nothing to show: untouched");
        let lamps = [Lamp { label: "D1".into(), lit: true, color: DISK525_RGB }, Lamp { label: "HD0".into(), lit: false, color: HD_RGB }];
        draw(&mut buf, w, 290, 2, &lamps, &font);
        let width = (LAMP_W + 3 + 2 * 7) + GAP + (LAMP_W + 3 + 3 * 7);
        let x0 = 290 - width;
        assert_eq!(buf[(2 + 6) * w + x0 + 1], DISK525_RGB, "D1 lit");
        let x1 = x0 + LAMP_W + 3 + 2 * 7 + GAP;
        assert_eq!(buf[(2 + 6) * w + x1 + 1], dark(HD_RGB), "HD0 dark");
        assert!(buf[2 * w..18 * w].contains(&LABEL_RGB), "labels drawn");
        assert!(buf[..x0].iter().all(|&p| p == 0), "nothing left of the row");
    }
}

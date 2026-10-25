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

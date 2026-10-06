//! Every timing constant in the emulator, with where it comes from.
//!
//! The unit is one tick of 14M. All clocks descend from one part:
//! OS1, a 28.636360 MHz oscillator into the VGC's 28M pin (sheet 3). The
//! VGC hands 14M to the FPI (M114-14M, sheet 1) and the Mega II (pin 76,
//! sheet 2); the Mega II makes 7M, CREF and PH0 from it.
//!
//! Tags: [SCH] read off the schematic, [DS] a part's datasheet,
//! [ASIC] inside a custom chip (no public data; bounded where possible).

/// [SCH] OS1 28.636360 MHz / 2.
pub const TICKS_PER_SECOND: u64 = 14_318_180;

/// [SCH] 7M (Mega II pin 78): FCLK of the IWM (sheet 4), clock of the
/// Sound GLU and DOC (sheet 8).
pub const TICKS_PER_7M: u64 = 2;

/// [SCH] CREF (Mega II pin 79) = 14M/4: SCC PCLK (sheet 4), ADB micro CLK
/// (sheet 5), colour reference (sheet 3).
pub const TICKS_PER_CREF: u64 = 4;

/// [SCH] RTxC: a 3.6864 MHz crystal on the SCC (sheet 4).
pub const TICKS_PER_RTXC: f64 = TICKS_PER_SECOND as f64 / 3_686_400.0;

/// [SCH] PH0 (Mega II pin 81) is 14M/14. [ASIC] the 65th cycle of a line is
/// stretched to 16 ticks; the schematic shows the STRETCH.L net from the VGC
/// to the FPI that does it, not its length.
pub const TICKS_SLOW: u64 = 14;
pub const TICKS_LINE: u64 = 64 * TICKS_SLOW + 16;
/// [ASIC] NTSC: 262 lines (60 Hz from 14M / 912 / 262).
pub const LINES: usize = 262;

/// [ASIC] FPI fast cycle: 14M/5 = 2.86 MHz.
pub const TICKS_FAST: u64 = 5;

/// [DS] The fast RAM is DRAM 64Kx4 (sheet 1), TMS4464 class: 256 refresh
/// cycles per 4 ms, so one per 15.625 us. The FPI must refresh at least
/// this often; we take the minimum rate, one fast cycle each.
pub const REFRESH_TICKS: u64 = TICKS_PER_SECOND * 4 / 1000 / 256;

/// [ASIC] Setup before joining a Mega II cycle: one fast cycle to decode
/// M2SEL. Bounded to 3..=11 ticks by the Diagnostic 3.0 speed windows
/// (ROM 01 loop: 8 fast + 1 slow, ROM 03 loop: 9 fast + 1 slow, both must
/// take exactly 5 PH0 cycles).
pub const SYNC_SETUP: u64 = TICKS_FAST;

/// [SCH]+[ASIC] IWM bit cell: FCLK is 7M (sheet 4); a slow-mode cell is 28
/// FCLK (3.91 us), fast mode 14. A nibble is 8 cells.
pub const TICKS_PER_NIBBLE: u64 = 8 * 28 * TICKS_PER_7M;
pub const TICKS_PER_NIBBLE_FAST: u64 = 8 * 14 * TICKS_PER_7M;
/// [ASIC] IWM motor-off delay, about one second (spec value, not derivable).
pub const MOTOR_OFF_TICKS: u64 = TICKS_PER_SECOND;

/// [SCH] Paddle timers: NE558 (UE8) with C24-C27 = 0.022 uF and R79-R82 =
/// 100 ohm in series with the paddle's pot (sheet 4). [DS] NE558: t = R*C.
/// The pot is off-board: Apple paddles are 0-150 kohm.
pub const PADDLE_C_FARADS: f64 = 0.022e-6;
pub const PADDLE_R_SERIES: f64 = 100.0;
pub const PADDLE_R_POT_MAX: f64 = 150_000.0;

/// Ticks a paddle's timer stays high for pot position `p` (0..=255).
pub fn paddle_ticks(p: u8) -> u64 {
    let r = PADDLE_R_SERIES + PADDLE_R_POT_MAX * p as f64 / 255.0;
    (r * PADDLE_C_FARADS * TICKS_PER_SECOND as f64) as u64
}

/// [SCH] The clock chip's 1SEC pulse (from its 32.768 kHz crystal Y1,
/// sheet 3) reaches the VGC once per second.
pub const TICKS_PER_1SEC: u64 = TICKS_PER_SECOND;

/// [SCH] The ADB micro (M50740, sheet 5) runs from CREF and its only
/// interrupt is VBL.L. [ASIC] How long its mask-ROM firmware takes to answer
/// a GLU command is not derivable. Bounds: more than the few microseconds
/// between ROM 03's ADB send (PLP) and receive (SEI) routines, less than
/// their ~30 ms polling timeout. We take 300 us.
pub const ADB_REPLY_TICKS: u64 = 300 * TICKS_PER_SECOND / 1_000_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_values() {
        assert_eq!(TICKS_LINE, 912);
        assert_eq!(REFRESH_TICKS, 223);
        assert_eq!(TICKS_PER_NIBBLE, 448);
        // Frame rate from the oscillator: 59.92 Hz.
        let hz = TICKS_PER_SECOND as f64 / (TICKS_LINE * LINES as u64) as f64;
        assert!((hz - 59.92).abs() < 0.01, "{hz}");
        // Full-scale paddle: (150k + 100) * 0.022 uF = 3.30 ms.
        let ms = paddle_ticks(255) as f64 / TICKS_PER_SECOND as f64 * 1000.0;
        assert!((ms - 3.302).abs() < 0.01, "{ms}");
    }
}

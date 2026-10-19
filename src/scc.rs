//! Zilog Z8530 SCC (sheet 4): two serial channels to the DIN-8 ports.
//!
//! From the schematic: PCLK is CREF (14M/4 = 3.58 MHz), RTxC runs from a
//! 3.6864 MHz crystal, and /INT drives the shared IRQ.L line. From the Z8530
//! datasheet: register-pointer protocol, RR0/RR1/RR2/RR3/RR10/RR15,
//! external/status latching, baud-rate generator zero count, Tx/Rx
//! interrupts, local loopback. NOT-FROM-SCHEMATIC: the $C038-$C03B address
//! assignment (B cmd, A cmd, B data, A data).
//!
//! Characters sent with loopback off are captured in `tx` (printer/modem
//! stand-in); `rx` can be filled by the host.

use std::collections::VecDeque;

use crate::timing::{TICKS_PER_CREF as TICKS_PER_PCLK, TICKS_PER_RTXC};

// RR0 bits
const RX_AVAIL: u8 = 0x01;
const ZERO_COUNT: u8 = 0x02;
const TX_EMPTY: u8 = 0x04;
const DCD: u8 = 0x08;
const CTS: u8 = 0x20;
const TX_UNDERRUN: u8 = 0x40;

#[derive(Default, Clone)]
pub struct Channel {
    pub wr: [u8; 16],
    ptr: u8,
    pub tx: Vec<u8>,
    pub rx: VecDeque<u8>,
    /// Character being shifted out, and when it finishes (in ticks).
    shifting: Option<(u8, u64)>,
    tx_buf: Option<u8>,
    /// Ticks until the next BRG zero count, fractional.
    brg_left: f64,
    zc: bool,
    /// RR0 as latched at the last external/status event.
    latched_rr0: Option<u8>,
    ext_ip: bool,
    tx_ip: bool,
    /// The /DCD and /CTS pins, driven from outside the chip (a modem).
    /// Stored as "deasserted" so the default, nothing attached, reads as
    /// carrier present and clear to send, as before the modem existed.
    dcd_off: bool,
    cts_off: bool,
}

impl Channel {
    fn live_rr0(&self) -> u8 {
        let mut v = TX_UNDERRUN;
        if !self.dcd_off { v |= DCD; }
        if !self.cts_off { v |= CTS; }
        if !self.rx.is_empty() { v |= RX_AVAIL; }
        if self.tx_buf.is_none() { v |= TX_EMPTY; }
        if self.zc { v |= ZERO_COUNT; }
        v
    }

    fn rr0(&self) -> u8 {
        // Latched external/status bits (ZC, DCD, CTS, ...) with live Rx/Tx bits.
        match self.latched_rr0 {
            Some(l) => (l & !(RX_AVAIL | TX_EMPTY)) | (self.live_rr0() & (RX_AVAIL | TX_EMPTY)),
            None => self.live_rr0(),
        }
    }

    fn reset(&mut self) {
        let keep = (std::mem::take(&mut self.tx), std::mem::take(&mut self.rx));
        // The modem-line pins are outside the chip: a reset doesn't move them.
        let (dcd_off, cts_off) = (self.dcd_off, self.cts_off);
        *self = Channel { tx: keep.0, rx: keep.1, dcd_off, cts_off, ..Default::default() };
        self.wr[11] = 0x08;
        self.wr[14] = 0x20;
        self.wr[15] = 0xF8;
    }

    fn rx_ip(&self) -> bool {
        let mode = (self.wr[1] >> 3) & 3;
        mode != 0 && !self.rx.is_empty()
    }

    fn ext_enabled(&self) -> bool {
        self.wr[1] & 0x01 != 0
    }

    /// An external/status source changed: latch RR0 and raise the interrupt.
    fn ext_event(&mut self, source: u8) {
        if self.wr[15] & source != 0 && self.latched_rr0.is_none() {
            self.latched_rr0 = Some(self.live_rr0());
            if self.ext_enabled() { self.ext_ip = true; }
        }
    }

    /// Drive the /DCD pin (true = carrier). A change is an external/status
    /// event: RR0 latches and, with WR15 D3 and WR1 D0, the channel interrupts.
    pub fn set_dcd(&mut self, carrier: bool) {
        if self.dcd_off == !carrier { return; }
        self.dcd_off = !carrier;
        self.ext_event(DCD);
    }

    /// Drive the /CTS pin (true = clear to send); WR15 D5 enables its event.
    pub fn set_cts(&mut self, clear: bool) {
        if self.cts_off == !clear { return; }
        self.cts_off = !clear;
        self.ext_event(CTS);
    }

    /// The /DTR output, WR5 D7 (the DIN-8's HSKo on the IIgs).
    pub fn dtr(&self) -> bool {
        self.wr[5] & 0x80 != 0
    }

    /// The /RTS output, WR5 D1.
    pub fn rts(&self) -> bool {
        self.wr[5] & 0x02 != 0
    }

    pub fn write_cmd(&mut self, v: u8) {
        if self.ptr == 0 {
            let reg = v & 7 | if (v >> 3) & 7 == 1 { 8 } else { 0 };
            if reg != 0 {
                self.ptr = reg;
                return;
            }
            self.wr[0] = v;
            match (v >> 3) & 7 {
                2 => {
                    // Reset external/status interrupts: unlatch RR0. A pin
                    // that moved while latched isn't lost: the latch closes
                    // again on the new state and interrupts once more.
                    let was = self.latched_rr0.take();
                    self.ext_ip = false;
                    if let Some(l) = was {
                        let moved = (l ^ self.live_rr0()) & (DCD | CTS) & self.wr[15];
                        if moved != 0 { self.ext_event(moved); }
                    }
                }
                5 => self.tx_ip = false, // reset Tx interrupt pending
                _ => {}
            }
        } else {
            let r = self.ptr as usize;
            self.ptr = 0;
            self.wr[r] = v;
            if r == 14 && v & 0x01 != 0 && self.brg_left <= 0.0 {
                self.brg_left = self.brg_period();
            }
        }
    }

    pub fn read_cmd(&mut self) -> u8 {
        let r = std::mem::take(&mut self.ptr);
        match r {
            0 | 4 => self.rr0(),
            // All Sent only once the shifter and the buffer are both empty.
            1 | 5 => 0x06 | (self.shifting.is_none() && self.tx_buf.is_none()) as u8,
            10 | 14 => 0x00,
            12 => self.wr[12],
            13 | 9 => self.wr[13],
            15 | 11 => self.wr[15] & 0xFA,
            2 => self.wr[2], // the SCC fills in RR2 for channel B (see Scc)
            3 | 7 => 0,      // channel A answers RR3 (see Scc)
            _ => self.wr[r as usize],
        }
    }

    pub fn write_data(&mut self, v: u8, now: u64) {
        if self.shifting.is_none() {
            self.shifting = Some((v, now + self.char_ticks()));
        } else {
            self.tx_buf = Some(v);
        }
        self.tx_ip = false;
    }

    pub fn read_data(&mut self) -> u8 {
        self.rx.pop_front().unwrap_or(0)
    }

    /// Baud-rate generator: source clocks per zero count, in ticks.
    fn brg_period(&self) -> f64 {
        let tc = u16::from_le_bytes([self.wr[12], self.wr[13]]) as f64 + 2.0;
        let src = if self.wr[14] & 0x02 != 0 { TICKS_PER_PCLK as f64 } else { TICKS_PER_RTXC };
        tc * src
    }

    /// Ticks to shift one character (start + 8 data + stop) out.
    pub fn char_ticks(&self) -> u64 {
        let mult = [1.0, 16.0, 32.0, 64.0][(self.wr[4] >> 6) as usize];
        // WR11 D4-D3 pick the transmit clock: RTxC pin (the 3.6864 MHz
        // crystal on sheet 4), TRxC pin, BRG output, or DPLL. The BRG output
        // toggles at each zero count, so one clock is two periods.
        let clock = match (self.wr[11] >> 3) & 3 {
            0 => TICKS_PER_RTXC,
            2 if self.wr[14] & 0x01 != 0 => 2.0 * self.brg_period(),
            _ => 30.0,
        };
        let bit = clock * mult;
        (bit * 10.0).max(10.0) as u64
    }

    fn advance(&mut self, now: u64, ticks: u64) {
        if self.wr[14] & 0x01 != 0 {
            self.brg_left -= ticks as f64;
            self.zc = false;
            if self.brg_left <= 0.0 {
                let p = self.brg_period();
                while self.brg_left <= 0.0 { self.brg_left += p; }
                self.zc = true;
                self.ext_event(ZERO_COUNT);
            }
        }
        if let Some((c, done)) = self.shifting {
            if now >= done {
                if self.wr[14] & 0x10 != 0 {
                    self.rx.push_back(c);
                } else {
                    self.tx.push(c);
                }
                self.shifting = self.tx_buf.take().map(|n| (n, now + self.char_ticks()));
                if self.wr[1] & 0x02 != 0 && self.tx_buf.is_none() { self.tx_ip = true; }
            }
        }
    }

    /// Interrupt-pending bits for this channel: (ext, tx, rx).
    fn pending(&self) -> (bool, bool, bool) {
        (self.ext_ip, self.tx_ip && self.wr[1] & 0x02 != 0, self.rx_ip())
    }
}

#[derive(Default)]
pub struct Scc {
    pub a: Channel,
    pub b: Channel,
    now: u64,
}

impl Scc {
    pub fn new() -> Self {
        let mut s = Scc::default();
        s.hardware_reset();
        s
    }

    fn hardware_reset(&mut self) {
        self.a.reset();
        self.b.reset();
        self.a.wr[9] = 0;
    }

    /// RR3, interrupt pending bits (read through channel A).
    fn rr3(&self) -> u8 {
        let (be, bt, br) = self.b.pending();
        let (ae, at, ar) = self.a.pending();
        (be as u8) | (bt as u8) << 1 | (br as u8) << 2 | (ae as u8) << 3 | (at as u8) << 4 | (ar as u8) << 5
    }

    /// Status code of the highest-priority pending interrupt (datasheet order:
    /// A Rx, A Tx, A ext, B Rx, B Tx, B ext).
    fn vector_status(&self) -> u8 {
        let p = self.rr3();
        if p & 0x20 != 0 { 6 } else if p & 0x10 != 0 { 4 } else if p & 0x08 != 0 { 5 }
        else if p & 0x04 != 0 { 2 } else if p & 0x02 != 0 { 0 } else if p & 0x01 != 0 { 1 }
        else { 3 }
    }

    /// RR2 read through channel B: the vector with status folded in.
    fn rr2b(&self) -> u8 {
        let v = self.a.wr[2];
        let st = self.vector_status();
        if self.a.wr[9] & 0x10 != 0 {
            (v & 0x8F) | (st & 1) << 6 | (st & 2) << 4 | (st & 4) << 2
        } else {
            (v & 0xF1) | st << 1
        }
    }

    pub fn irq(&self) -> bool {
        let wr9 = self.a.wr[9];
        wr9 & 0x08 != 0 && self.rr3() != 0
    }

    pub fn advance(&mut self, ticks: u64) {
        self.now += ticks;
        let now = self.now;
        self.a.advance(now, ticks);
        self.b.advance(now, ticks);
    }

    pub fn read(&mut self, reg: u16) -> u8 {
        match reg & 3 {
            0 => {
                if self.b.ptr == 2 { self.b.ptr = 0; return self.rr2b(); }
                self.b.read_cmd()
            }
            1 => {
                if self.a.ptr == 3 { self.a.ptr = 0; return self.rr3(); }
                self.a.read_cmd()
            }
            2 => self.b.read_data(),
            _ => self.a.read_data(),
        }
    }

    pub fn write(&mut self, reg: u16, v: u8) {
        let now = self.now;
        let ch = if reg & 1 == 0 { &mut self.b } else { &mut self.a };
        match reg & 3 {
            0 | 1 => {
                // WR2 and WR9 are shared by both channels.
                let shared = ch.ptr == 2 || ch.ptr == 9;
                let reg_no = ch.ptr;
                ch.write_cmd(v);
                if shared {
                    self.a.wr[reg_no as usize] = v;
                    self.b.wr[reg_no as usize] = v;
                    if reg_no == 9 {
                        match v & 0xC0 {
                            0xC0 => self.hardware_reset(),
                            0x80 => self.a.reset(),
                            0x40 => self.b.reset(),
                            _ => {}
                        }
                        self.a.wr[9] = v & 0x3F;
                        self.b.wr[9] = v & 0x3F;
                    }
                }
            }
            2 => self.b.write_data(v, now),
            _ => self.a.write_data(v, now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(s: &mut Scc, port: u16, r: u8, v: u8) {
        s.write(port, r);
        s.write(port, v);
    }

    #[test]
    fn pointer_selects_register_then_returns_to_zero() {
        let mut s = Scc::new();
        wr(&mut s, 1, 5, 0x68);
        assert_eq!(s.a.wr[5], 0x68);
        assert_eq!(s.read(1) & TX_EMPTY, TX_EMPTY);
        wr(&mut s, 1, 0x0C | 0x08 & 0, 0); // WR12 via plain pointer 12 needs point-high
        s.write(1, 0x08 | 0x04); // point high + 4 = WR12
        s.write(1, 0x0A);
        assert_eq!(s.a.wr[12], 0x0A);
    }

    #[test]
    fn rr15_masks_bits_0_and_2() {
        let mut s = Scc::new();
        wr(&mut s, 1, 15, 0xFF);
        s.write(1, 15);
        assert_eq!(s.read(1), 0xFA);
    }

    #[test]
    fn brg_zero_count_raises_ext_interrupt() {
        let mut s = Scc::new();
        wr(&mut s, 1, 9, 0x0A); // MIE
        s.write(1, 0x08 | 0x04); s.write(1, 0xFF); // WR12
        s.write(1, 0x08 | 0x05); s.write(1, 0xFF); // WR13
        wr(&mut s, 1, 15, 0x02); // ZC IE
        s.write(1, 0x10); // reset ext/status
        wr(&mut s, 1, 1, 0x01); // ext int enable
        s.write(1, 0x08 | 0x06); s.write(1, 0x03); // WR14: BRG on, PCLK
        assert!(!s.irq());
        // 65537 PCLK cycles = 262148 ticks.
        s.advance(262_000);
        assert!(!s.irq());
        s.advance(1_000);
        assert!(s.irq());
        s.write(1, 3);
        assert_eq!(s.read(1), 0x08, "RR3: channel A ext/status");
        s.write(0, 2);
        assert_eq!(s.read(0) & 0x0E, 5 << 1, "RR2B status: A ext");
        s.write(1, 0x10);
        assert!(!s.irq());
    }

    #[test]
    fn local_loopback_returns_sent_byte() {
        let mut s = Scc::new();
        wr(&mut s, 1, 14, 0x10);
        s.write(3, 0x5A);
        s.advance(10_000);
        assert_eq!(s.read(1) & RX_AVAIL, RX_AVAIL);
        assert_eq!(s.read(3), 0x5A);
        assert!(s.a.tx.is_empty());
    }

    #[test]
    fn all_sent_clears_while_shifting() {
        let mut s = Scc::new();
        s.write(3, 0x41);
        s.write(1, 1);
        assert_eq!(s.read(1) & 1, 0);
        s.advance(10_000);
        s.write(1, 1);
        assert_eq!(s.read(1) & 1, 1);
    }

    #[test]
    fn tx_clock_from_rtxc_crystal() {
        let mut s = Scc::new();
        wr(&mut s, 1, 4, 0xC4); // x64
        wr(&mut s, 1, 11, 0x80); // Tx clock = RTxC
        s.write(3, 0x55);
        // 10 bits * 64 clocks / 3.6864 MHz = 173.6 us = 2486 ticks.
        s.advance(2400);
        s.write(1, 1);
        assert_eq!(s.read(1) & 1, 0);
        s.advance(200);
        s.write(1, 1);
        assert_eq!(s.read(1) & 1, 1);
    }

    /// Enable MIE, ext/status interrupts and the given WR15 sources on A.
    fn ext_setup(s: &mut Scc, wr15: u8) {
        wr(s, 1, 9, 0x0A); // MIE
        wr(s, 1, 15, wr15);
        s.write(1, 0x10); // reset ext/status
        wr(s, 1, 1, 0x01); // ext int enable
    }

    #[test]
    fn modem_lines_default_asserted() {
        let mut s = Scc::new();
        assert_eq!(s.read(1) & (DCD | CTS), DCD | CTS, "DCD and CTS assert with nothing attached");
    }

    #[test]
    fn dcd_change_latches_rr0_and_raises_ext_interrupt() {
        let mut s = Scc::new();
        ext_setup(&mut s, 0x08); // DCD IE
        assert!(!s.irq());
        s.a.set_dcd(false);
        assert!(s.irq(), "carrier loss interrupts");
        assert_eq!(s.read(1) & DCD, 0, "RR0 shows carrier lost");
        s.a.set_dcd(true);
        assert_eq!(s.read(1) & DCD, 0, "latched until reset ext/status");
        s.write(1, 0x10);
        assert!(s.irq(), "the rise while latched is a second event");
        assert_eq!(s.read(1) & DCD, DCD, "relatched: carrier back");
        s.write(1, 0x10);
        assert!(!s.irq());
        s.write(1, 3);
        assert_eq!(s.read(1), 0, "RR3 clear");
    }

    #[test]
    fn cts_change_raises_ext_interrupt() {
        let mut s = Scc::new();
        ext_setup(&mut s, 0x20); // CTS IE
        s.a.set_cts(false);
        assert!(s.irq());
        assert_eq!(s.read(1) & CTS, 0);
        s.write(1, 3);
        assert_eq!(s.read(1), 0x08, "RR3: channel A ext/status");
    }

    #[test]
    fn disabled_source_changes_rr0_without_interrupt() {
        let mut s = Scc::new();
        ext_setup(&mut s, 0x20); // CTS only
        s.a.set_dcd(false);
        assert!(!s.irq());
        assert_eq!(s.read(1) & DCD, 0, "live RR0 still follows the pin");
        s.a.set_cts(true);
        assert!(!s.irq(), "no change, no event");
    }

    #[test]
    fn dtr_and_rts_read_from_wr5() {
        let mut s = Scc::new();
        assert!(!s.a.dtr() && !s.a.rts());
        wr(&mut s, 1, 5, 0x80 | 0x68);
        assert!(s.a.dtr() && !s.a.rts());
        wr(&mut s, 1, 5, 0x02 | 0x68);
        assert!(!s.a.dtr() && s.a.rts());
        assert!(!s.b.dtr(), "per channel");
    }

    #[test]
    fn modem_lines_survive_channel_reset() {
        let mut s = Scc::new();
        s.a.set_dcd(false);
        wr(&mut s, 1, 9, 0xC0); // hardware reset
        assert_eq!(s.read(1) & DCD, 0, "the pin is outside the chip");
    }

    #[test]
    fn without_loopback_bytes_go_out() {
        let mut s = Scc::new();
        s.write(2, b'H');
        s.advance(10_000);
        assert_eq!(s.b.tx, b"H");
    }
}

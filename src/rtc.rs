//! Battery clock + 256-byte BRAM (sheet 3, driven by the VGC's CLKCS/DATA/CLK).
//!
//! NOT-FROM-SCHEMATIC: the $C033 data / $C034 control interface and the
//! chip's serial command set (the same family as the Macintosh clock chip).
//! $C034 bit 7 = start transfer (reads back 1 while busy, here always done),
//! bit 6 = read, bit 5 = last byte of the transaction (chip deselects after).

const MAC_EPOCH_OFFSET: i64 = 2_082_844_800; // 1904-01-01 -> 1970-01-01

#[derive(PartialEq, Clone, Copy, Debug)]
enum Phase {
    Command,
    Extended(u8),
    Data { read: bool, reg: Reg },
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Reg {
    Seconds(u8),
    Bram(u8),
    Test,
    WriteProtect,
}

pub struct Rtc {
    pub data: u8,
    pub bram: [u8; 256],
    /// Seconds since 1904, set from the host at power-on and advanced by
    /// `tick` once per emulated second (the chip's 1SEC output, sheet 3).
    secs: u32,
    write_protect: bool,
    phase: Phase,
    /// Seconds latched when a read of byte 0 starts, so the 4 bytes agree.
    latched: u32,
}

impl Default for Rtc {
    /// Set from the host's clock. wasm32 has none to read (`SystemTime::now`
    /// panics there), so it starts at 0 and the page calls `set_unix_time`.
    fn default() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let secs = {
            use std::time::{SystemTime, UNIX_EPOCH};
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            (now + MAC_EPOCH_OFFSET) as u32
        };
        #[cfg(target_arch = "wasm32")]
        let secs = 0;
        Rtc { data: 0, bram: [0; 256], secs, write_protect: false, phase: Phase::Command, latched: 0 }
    }
}

impl Rtc {
    /// Rewrite the battery-RAM checksum the ROM validates at boot ($FC-$FD,
    /// and its complement-ish copy $FE-$FF = checksum ^ $AAAA), so a test can
    /// change a Control Panel setting the way the Control Panel would.
    /// NOT-FROM-SCHEMATIC: derived by Ground from ROM 01 and ROM 03's own
    /// default images; c = rol16(c) + word(i, i+1) for i = $FA down to $00.
    pub fn fix_checksum(&mut self) {
        let mut c: u16 = 0;
        for i in (0..=0xFA).rev() {
            c = c.rotate_left(1).wrapping_add(u16::from_le_bytes([self.bram[i], self.bram[i + 1]]));
        }
        self.bram[0xFC..0xFE].copy_from_slice(&c.to_le_bytes());
        self.bram[0xFE..].copy_from_slice(&(c ^ 0xAAAA).to_le_bytes());
    }

    /// The battery died while the machine was off: the clock starts from
    /// zero and the battery RAM holds whatever the cells settled to.
    pub fn lose_power(&mut self, seed: u64) {
        self.secs = 0;
        for (i, b) in self.bram.iter_mut().enumerate() {
            *b = ((crate::noise::hash(seed as i64 * 256 + i as i64, 83) + 1.0) * 127.5) as u8;
        }
    }

    /// Set the clock to `secs` since 1970 (the chip counts from 1904).
    pub fn set_unix_time(&mut self, secs: i64) {
        self.secs = (secs + MAC_EPOCH_OFFSET) as u32;
    }

    pub fn seconds(&self) -> u32 {
        self.secs
    }

    /// One pulse of the 1SEC output.
    pub fn tick(&mut self) {
        self.secs = self.secs.wrapping_add(1);
    }

    fn decode(cmd: u8) -> Option<Reg> {
        if cmd & 0x03 != 0x01 { return None; }
        let a = (cmd >> 2) & 0x1F;
        Some(match a {
            0b00000..=0b00011 => Reg::Seconds(a),
            0b01100 => Reg::Test,
            0b01101 => Reg::WriteProtect,
            0b01000..=0b01011 => Reg::Bram(0x10 + (a & 3)),
            0b10000..=0b11111 => Reg::Bram(a & 0x0F),
            _ => return None,
        })
    }

    /// Write to $C034 control register.
    pub fn control(&mut self, v: u8) {
        if v & 0x20 == 0 {
            // Chip enable dropped: abandon any half-finished command.
            self.phase = Phase::Command;
        }
        if v & 0x80 == 0 { return; }
        let read = v & 0x40 != 0;
        self.phase = match self.phase {
            Phase::Command => {
                let cmd = self.data;
                if cmd & 0x78 == 0x38 {
                    Phase::Extended(cmd)
                } else if let Some(reg) = Self::decode(cmd) {
                    if reg == Reg::Seconds(0) && cmd & 0x80 != 0 { self.latched = self.seconds(); }
                    Phase::Data { read: cmd & 0x80 != 0, reg }
                } else {
                    Phase::Command
                }
            }
            Phase::Extended(c1) => {
                let addr = (c1 & 0x07) << 5 | (self.data >> 2) & 0x1F;
                Phase::Data { read: c1 & 0x80 != 0, reg: Reg::Bram(addr) }
            }
            Phase::Data { read: rd, reg } => {
                if rd && read {
                    self.data = match reg {
                        Reg::Seconds(n) => (self.latched >> (8 * n)) as u8,
                        Reg::Bram(a) => self.bram[a as usize],
                        _ => 0,
                    };
                } else if !rd && !read {
                    self.store(reg, self.data);
                }
                Phase::Command
            }
        };
    }

    fn store(&mut self, reg: Reg, v: u8) {
        match reg {
            Reg::WriteProtect => self.write_protect = v & 0x80 != 0,
            _ if self.write_protect => {}
            Reg::Bram(a) => self.bram[a as usize] = v,
            Reg::Seconds(n) => {
                let sh = 8 * n as u32;
                self.secs = (self.secs & !(0xFF << sh)) | (v as u32) << sh;
            }
            Reg::Test => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xfer(r: &mut Rtc, write: Option<u8>) -> u8 {
        match write {
            Some(b) => { r.data = b; r.control(0xA0); }
            None => r.control(0xE0),
        }
        r.data
    }

    #[test]
    fn extended_bram_write_then_read() {
        let mut r = Rtc::default();
        // write BRAM $5A: z0111abc 0defgh00 with addr = 010 11010
        let addr = 0x5Au8;
        let c1 = 0x38 | (addr >> 5);
        let c2 = (addr & 0x1F) << 2;
        xfer(&mut r, Some(c1));
        xfer(&mut r, Some(c2));
        xfer(&mut r, Some(0x77));
        assert_eq!(r.bram[0x5A], 0x77);
        xfer(&mut r, Some(c1 | 0x80));
        xfer(&mut r, Some(c2));
        assert_eq!(xfer(&mut r, None), 0x77);
    }

    #[test]
    fn seconds_read_matches_host_clock() {
        let mut r = Rtc::default();
        let mut s = 0u32;
        for n in 0..4u8 {
            xfer(&mut r, Some(0x80 | n << 2 | 1));
            s |= (xfer(&mut r, None) as u32) << (8 * n);
        }
        assert!((r.seconds() as i64 - s as i64).abs() <= 1);
        assert!(s > 3_850_000_000, "after 2026 in Mac epoch: {s}");
    }

    #[test]
    fn host_set_time_reads_back_through_the_serial_protocol() {
        // 2026-10-08 00:00:00 UTC; the ROM reads seconds since 1904.
        let mut r = Rtc::default();
        r.set_unix_time(1_791_417_600);
        let mut s = 0u32;
        for n in 0..4u8 {
            xfer(&mut r, Some(0x80 | n << 2 | 1));
            s |= (xfer(&mut r, None) as u32) << (8 * n);
        }
        assert_eq!(s, (1_791_417_600i64 + 2_082_844_800) as u32);
        r.set_unix_time(0);
        assert_eq!(r.seconds(), 2_082_844_800, "the Unix epoch in Mac seconds");
    }

    #[test]
    fn clock_counts_ticks_and_rolls_over() {
        let mut r = Rtc::default();
        for n in 0..4u8 {
            xfer(&mut r, Some(n << 2 | 1));
            xfer(&mut r, Some(0xFF));
        }
        assert_eq!(r.seconds(), 0xFFFF_FFFF);
        r.tick();
        assert_eq!(r.seconds(), 0);
    }

    #[test]
    fn deselect_resets_a_half_sent_command() {
        let mut r = Rtc::default();
        xfer(&mut r, Some(0x38)); // first byte of an extended write
        r.control(0x06); // chip enable off
        // A fresh standard BRAM write now works.
        xfer(&mut r, Some(0b0_1_0011_01));
        xfer(&mut r, Some(0x5A));
        assert_eq!(r.bram[3], 0x5A);
    }

    #[test]
    fn write_protect_blocks_bram() {
        let mut r = Rtc::default();
        xfer(&mut r, Some(0b0_01101_01));
        xfer(&mut r, Some(0x80));
        xfer(&mut r, Some(0b0_1_0011_01));
        xfer(&mut r, Some(0x55));
        assert_eq!(r.bram[3], 0);
    }

    /// ROM 01's own default battery RAM, as it wrote it on first boot
    /// (checksum $2413 at $FC, $8EB9 at $FE).
    const ROM01_DEFAULT: &str = "0000000100000D060201010001000000000007060201010000000F06060005060100000000000001000000000302020200000000000000000800010203040506070A000102030405060708090A0B0C0D0E0FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF1324B98E";

    #[test]
    fn checksum_reproduces_what_rom01_wrote() {
        let mut r = Rtc::default();
        for i in 0..256 { r.bram[i] = u8::from_str_radix(&ROM01_DEFAULT[2 * i..2 * i + 2], 16).unwrap(); }
        let want = r.bram;
        r.bram[0xFC..].fill(0);
        r.fix_checksum();
        assert_eq!(r.bram, want);
    }
}

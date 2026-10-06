//! The whole computer: 65C816 plus everything on its bus.

use crate::cpu::Cpu;
use crate::iwm::{Disk525, Order};
use crate::system::System;

pub struct Machine {
    pub cpu: Cpu,
    pub sys: System,
}

impl Machine {
    /// `ram_banks` counts all fast RAM banks (2 = the stock 128 KB board).
    pub fn new(rom: Vec<u8>, ram_banks: usize) -> Self {
        let mut m = Machine { cpu: Cpu::new(), sys: System::new(rom, ram_banks) };
        m.reset();
        m
    }

    pub fn reset(&mut self) {
        self.sys.reset();
        self.cpu.reset(&mut self.sys);
    }

    /// Run until the video beam finishes the current frame.
    pub fn run_frame(&mut self) {
        self.sys.frame_done = false;
        while !self.sys.frame_done {
            self.cpu.step(&mut self.sys);
        }
    }

    pub fn insert_disk(&mut self, drive: usize, image: &[u8], name: &str) -> Result<(), String> {
        let lower = name.to_ascii_lowercase();
        let order = if lower.ends_with(".po") { Order::ProDos } else { Order::Dos };
        self.sys.iwm.disks[drive] = Some(Disk525::from_image(image, order)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ROM image whose reset vector points at `code` placed at $FF:E000.
    pub fn rom_with(code: &[u8]) -> Vec<u8> {
        let mut rom = vec![0xEA; 0x2_0000];
        rom[0x1_E000..0x1_E000 + code.len()].copy_from_slice(code);
        rom[0x1_FFFC] = 0x00;
        rom[0x1_FFFD] = 0xE0;
        rom
    }

    #[test]
    fn boots_through_reset_vector_and_writes_text_screen() {
        // LDA #$C1 ; STA $0400 ; STP
        let mut m = Machine::new(rom_with(&[0xA9, 0xC1, 0x8D, 0x00, 0x04, 0xDB]), 2);
        m.run_frame();
        assert!(m.cpu.stopped);
        assert_eq!(m.sys.mem.slow[0x400], 0xC1, "bank 0 text write shadowed to E0");
    }

    #[test]
    fn frame_runs_about_a_sixtieth_of_a_second() {
        // Tight loop: BRA *
        let mut m = Machine::new(rom_with(&[0x80, 0xFE]), 2);
        let t0 = m.sys.ticks;
        m.run_frame();
        m.run_frame();
        let per_frame = (m.sys.ticks - t0) as f64 / 2.0;
        assert!((per_frame - 238_944.0).abs() < 2000.0, "{per_frame}");
        // Fast mode: ~2.8 MHz worth of cycles per frame.
        let cycles = m.cpu.cycles as f64 / m.sys.frame as f64;
        assert!(cycles > 40_000.0, "{cycles} cycles/frame");
    }
}

//! W65C816S core. Every bus cycle goes through `Bus`, so the system can charge
//! each access its real duration (FPI fast RAM vs. Mega II 1 MHz side).
//!
//! Cycle sequences follow the WDC W65C816S datasheet (table 5-7): each clock is
//! exactly one `read`, `write` or `idle` call, in datasheet order.

mod ops;

/// One call == one CPU clock cycle.
pub trait Bus {
    fn read(&mut self, addr: u32) -> u8;
    fn write(&mut self, addr: u32, val: u8);
    /// Internal operation cycle (VDA=VPA=0). `addr` is what the pins show.
    fn idle(&mut self, addr: u32);
    /// Level-sensitive /IRQ, asserted.
    fn irq(&self) -> bool {
        false
    }
    /// Edge-triggered /NMI; return true once per falling edge.
    fn take_nmi(&mut self) -> bool {
        false
    }
    /// Between instructions: where bus masters other than the CPU (slot
    /// DMA) get their cycles.
    fn boundary(&mut self) {}
    /// A read with /VP low: the two bytes of an interrupt or reset vector.
    fn read_vector(&mut self, addr: u32) -> u8 {
        self.read(addr)
    }
    /// A read with VPA high: an opcode or operand byte at PBR:PC. Only an
    /// accelerator that tells code from data needs it (the TWGS's data-cache
    /// disable, docs/design/accelerators.md); everything else sees a read.
    fn fetch(&mut self, addr: u32) -> u8 {
        self.read(addr)
    }
}

pub mod flag {
    pub const C: u8 = 0x01;
    pub const Z: u8 = 0x02;
    pub const I: u8 = 0x04;
    pub const D: u8 = 0x08;
    /// Index width (native); B in pushed P (emulation).
    pub const X: u8 = 0x10;
    /// Accumulator width (native); always 1 in emulation.
    pub const M: u8 = 0x20;
    pub const V: u8 = 0x40;
    pub const N: u8 = 0x80;
}
use flag::*;

/// Bank-0 vectors.
pub mod vector {
    pub const COP_N: u16 = 0xFFE4;
    pub const BRK_N: u16 = 0xFFE6;
    pub const ABORT_N: u16 = 0xFFE8;
    pub const NMI_N: u16 = 0xFFEA;
    pub const IRQ_N: u16 = 0xFFEE;
    pub const COP_E: u16 = 0xFFF4;
    pub const ABORT_E: u16 = 0xFFF8;
    pub const NMI_E: u16 = 0xFFFA;
    pub const RESET: u16 = 0xFFFC;
    pub const IRQ_E: u16 = 0xFFFE;
}

/// Register file plus run state. Invariant: in emulation mode (`e`), P.M and
/// P.X are set and S is in page 1; whenever P.X is set, X and Y high bytes are 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cpu {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub s: u16,
    pub d: u16,
    pub dbr: u8,
    pub pbr: u8,
    pub pc: u16,
    pub p: u8,
    pub e: bool,
    /// STP executed; only reset resumes.
    pub stopped: bool,
    /// WAI executed; resumes on IRQ (even if masked) or NMI.
    pub waiting: bool,
    /// Running total of clock cycles.
    pub cycles: u64,
}

impl Cpu {
    pub fn new() -> Self {
        Self::default()
    }

    // --- one bus cycle each ---------------------------------------------------

    #[inline(always)]
    fn rd(&mut self, bus: &mut impl Bus, addr: u32) -> u8 {
        self.cycles += 1;
        bus.read(addr & 0xFF_FFFF)
    }

    /// Program fetch: a read cycle with VPA high.
    #[inline(always)]
    fn rd_pgm(&mut self, bus: &mut impl Bus, addr: u32) -> u8 {
        self.cycles += 1;
        bus.fetch(addr & 0xFF_FFFF)
    }

    /// Vector fetch: a read cycle with /VP asserted.
    fn rd_vec(&mut self, bus: &mut impl Bus, addr: u32) -> u8 {
        self.cycles += 1;
        bus.read_vector(addr)
    }

    #[inline(always)]
    fn wr(&mut self, bus: &mut impl Bus, addr: u32, v: u8) {
        self.cycles += 1;
        bus.write(addr & 0xFF_FFFF, v)
    }

    #[inline(always)]
    fn io(&mut self, bus: &mut impl Bus, addr: u32) {
        self.cycles += 1;
        bus.idle(addr & 0xFF_FFFF)
    }

    /// Program-bank address of the current PC.
    #[inline(always)]
    fn pca(&self) -> u32 {
        (self.pbr as u32) << 16 | self.pc as u32
    }

    /// Idle cycle showing PBR,PC on the pins (the usual "IO" of implied ops).
    #[inline(always)]
    fn io_pc(&mut self, bus: &mut impl Bus) {
        let a = self.pca();
        self.io(bus, a)
    }

    // --- reset / step ---------------------------------------------------------

    /// /RES: enter emulation mode and load PC from the reset vector.
    pub fn reset(&mut self, bus: &mut impl Bus) {
        self.stopped = false;
        self.waiting = false;
        self.e = true;
        self.p = (self.p | M | X | I) & !D;
        self.x &= 0xFF;
        self.y &= 0xFF;
        self.d = 0;
        self.dbr = 0;
        self.pbr = 0;
        self.s = 0x0100 | (self.s & 0xFF);
        self.io_pc(bus);
        self.io_pc(bus);
        // Three suppressed stack "pushes" (RWB held high), as for an interrupt.
        for _ in 0..3 {
            let sa = self.s as u32;
            self.rd(bus, sa);
            self.s = 0x0100 | (self.s.wrapping_sub(1) & 0xFF);
        }
        self.pc = self.rd_vec(bus, vector::RESET as u32) as u16;
        self.pc |= (self.rd_vec(bus, vector::RESET as u32 + 1) as u16) << 8;
    }

    /// Execute one instruction, service one interrupt, or idle one cycle while
    /// stopped/waiting. Returns the cycles taken.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        let start = self.cycles;
        bus.boundary();
        if self.stopped {
            self.io_pc(bus);
        } else {
            let nmi = bus.take_nmi();
            let irq = bus.irq();
            if self.waiting {
                if nmi || irq {
                    self.waiting = false;
                } else {
                    self.io_pc(bus);
                    return (self.cycles - start) as u32;
                }
            }
            if nmi {
                self.interrupt(bus, if self.e { vector::NMI_E } else { vector::NMI_N });
            } else if irq && self.p & I == 0 {
                self.interrupt(bus, if self.e { vector::IRQ_E } else { vector::IRQ_N });
            } else {
                self.execute(bus);
            }
        }
        (self.cycles - start) as u32
    }

    /// Hardware interrupt entry: two internal cycles at PBR,PC, then the same
    /// push/vector sequence as BRK (with B clear in emulation).
    fn interrupt(&mut self, bus: &mut impl Bus, vec: u16) {
        self.io_pc(bus);
        self.io_pc(bus);
        let p = if self.e { self.p & !X } else { self.p };
        self.enter_vector(bus, vec, p);
    }

    /// Push (PBR), PC, P; set I, clear D, jump through a bank-0 vector.
    fn enter_vector(&mut self, bus: &mut impl Bus, vec: u16, p: u8) {
        if !self.e {
            let b = self.pbr;
            self.push(bus, b);
        }
        let pc = self.pc;
        self.push(bus, (pc >> 8) as u8);
        self.push(bus, pc as u8);
        self.push(bus, p);
        self.p = (self.p | I) & !D;
        self.pbr = 0;
        let lo = self.rd_vec(bus, vec as u32) as u16;
        let hi = self.rd_vec(bus, vec as u32 + 1) as u16;
        self.pc = hi << 8 | lo;
    }
}

#[cfg(test)]
mod tests;

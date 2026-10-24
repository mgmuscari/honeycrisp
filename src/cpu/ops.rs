//! Instruction decode, addressing modes and ALU.

use super::flag::*;
use super::{Bus, Cpu, vector};

/// Effective address plus the carry mask for the following byte:
/// `0xFF_FFFF` linear 24-bit, `0xFFFF` wraps in bank 0.
#[derive(Clone, Copy)]
struct Ea {
    a: u32,
    wrap: u32,
}

impl Ea {
    #[inline(always)]
    fn long(a: u32) -> Self {
        Ea {
            a: a & 0xFF_FFFF,
            wrap: 0xFF_FFFF,
        }
    }
    #[inline(always)]
    fn inc(self) -> Self {
        Ea {
            a: (self.a & !self.wrap) | (self.a.wrapping_add(1) & self.wrap),
            wrap: self.wrap,
        }
    }
}

#[derive(Clone, Copy)]
enum Am {
    Dp,
    DpX,
    DpY,
    DpInd,
    DpIndX,
    DpIndY,
    DpIndL,
    DpIndLY,
    Abs,
    AbsX,
    AbsY,
    Long,
    LongX,
    Sr,
    SrIndY,
}

impl Cpu {
    #[inline(always)]
    fn m16(&self) -> bool {
        self.p & M == 0
    }
    #[inline(always)]
    fn x16(&self) -> bool {
        self.p & X == 0
    }

    #[inline(always)]
    fn fetch(&mut self, b: &mut impl Bus) -> u8 {
        let a = self.pca();
        self.pc = self.pc.wrapping_add(1);
        self.rd_pgm(b, a)
    }
    #[inline(always)]
    fn fetch16(&mut self, b: &mut impl Bus) -> u16 {
        let lo = self.fetch(b) as u16;
        lo | (self.fetch(b) as u16) << 8
    }
    /// Idle cycle showing the address of the last operand byte fetched.
    #[inline(always)]
    fn io_prev(&mut self, b: &mut impl Bus) {
        let a = (self.pbr as u32) << 16 | self.pc.wrapping_sub(1) as u32;
        self.io(b, a)
    }

    #[inline(always)]
    fn set_nz(&mut self, v: u16, wide: bool) {
        let (z, n) = if wide {
            (v == 0, v & 0x8000 != 0)
        } else {
            (v & 0xFF == 0, v & 0x80 != 0)
        };
        self.p = (self.p & !(N | Z)) | if z { Z } else { 0 } | if n { N } else { 0 };
    }
    #[inline(always)]
    fn set_flag(&mut self, f: u8, on: bool) {
        if on { self.p |= f } else { self.p &= !f }
    }
    /// Load P, enforcing the emulation/index-width invariants.
    fn set_p(&mut self, v: u8) {
        self.p = if self.e { v | M | X } else { v };
        if self.p & X != 0 {
            self.x &= 0xFF;
            self.y &= 0xFF;
        }
    }
    #[inline(always)]
    fn set_a(&mut self, v: u16) {
        let w = self.m16();
        self.a = if w { v } else { (self.a & 0xFF00) | (v & 0xFF) };
        self.set_nz(v, w);
    }
    #[inline(always)]
    fn idx(&self, v: u16) -> u16 {
        if self.x16() { v } else { v & 0xFF }
    }

    // --- stack ------------------------------------------------------------------

    /// Push with 6502 page-1 wrap in emulation mode.
    pub(super) fn push(&mut self, b: &mut impl Bus, v: u8) {
        let sa = self.s as u32;
        self.wr(b, sa, v);
        self.s = if self.e {
            0x100 | (self.s.wrapping_sub(1) & 0xFF)
        } else {
            self.s.wrapping_sub(1)
        };
    }
    fn pull(&mut self, b: &mut impl Bus) -> u8 {
        self.s = if self.e {
            0x100 | (self.s.wrapping_add(1) & 0xFF)
        } else {
            self.s.wrapping_add(1)
        };
        let sa = self.s as u32;
        self.rd(b, sa)
    }
    fn push16(&mut self, b: &mut impl Bus, v: u16) {
        self.push(b, (v >> 8) as u8);
        self.push(b, v as u8);
    }
    fn pull16(&mut self, b: &mut impl Bus) -> u16 {
        let lo = self.pull(b) as u16;
        lo | (self.pull(b) as u16) << 8
    }
    /// 65816-only stack ops use the full 16-bit S even in emulation mode;
    /// S is forced back into page 1 afterwards (`fix_s`).
    fn push_n(&mut self, b: &mut impl Bus, v: u8) {
        let sa = self.s as u32;
        self.wr(b, sa, v);
        self.s = self.s.wrapping_sub(1);
    }
    fn pull_n(&mut self, b: &mut impl Bus) -> u8 {
        self.s = self.s.wrapping_add(1);
        let sa = self.s as u32;
        self.rd(b, sa)
    }
    fn push16_n(&mut self, b: &mut impl Bus, v: u16) {
        self.push_n(b, (v >> 8) as u8);
        self.push_n(b, v as u8);
    }
    fn pull16_n(&mut self, b: &mut impl Bus) -> u16 {
        let lo = self.pull_n(b) as u16;
        lo | (self.pull_n(b) as u16) << 8
    }
    #[inline(always)]
    fn fix_s(&mut self) {
        if self.e {
            self.s = 0x100 | (self.s & 0xFF);
        }
    }

    // --- addressing ---------------------------------------------------------------

    /// Direct-page address D+off+idx in bank 0. Emulation mode with DL=0 keeps
    /// the 6502 zero-page wrap for the offset+index sum only; following bytes
    /// (pointer high/bank) are plain 16-bit increments.
    #[inline(always)]
    fn dp_addr(&self, off: u8, idx: u16) -> Ea {
        let a = if self.e && self.d & 0xFF == 0 {
            self.d | ((off as u16).wrapping_add(idx) & 0xFF)
        } else {
            self.d.wrapping_add(off as u16).wrapping_add(idx)
        };
        Ea {
            a: a as u32,
            wrap: 0xFFFF,
        }
    }
    /// Fetch the direct-page offset, plus the extra cycle when DL != 0.
    #[inline(always)]
    fn dp_off(&mut self, b: &mut impl Bus) -> u8 {
        let o = self.fetch(b);
        if self.d & 0xFF != 0 {
            self.io_prev(b);
        }
        o
    }
    /// base+idx (24-bit), with the extra cycle on page cross, 16-bit index or write.
    #[inline(always)]
    fn indexed(&mut self, b: &mut impl Bus, base: u32, idx: u16, wr: bool) -> Ea {
        let a = base.wrapping_add(idx as u32) & 0xFF_FFFF;
        if wr || self.x16() || (a ^ base) & 0xFF_FF00 != 0 {
            self.io(b, (base & 0xFF_FF00) | (a & 0xFF));
        }
        Ea::long(a)
    }
    fn read_ptr16(&mut self, b: &mut impl Bus, p: Ea) -> u16 {
        let lo = self.rd(b, p.a) as u16;
        lo | (self.rd(b, p.inc().a) as u16) << 8
    }

    fn ea(&mut self, b: &mut impl Bus, am: Am, wr: bool) -> Ea {
        let dbr = (self.dbr as u32) << 16;
        match am {
            Am::Dp => {
                let o = self.dp_off(b);
                self.dp_addr(o, 0)
            }
            Am::DpX | Am::DpY => {
                let o = self.dp_off(b);
                self.io_prev(b);
                let i = if let Am::DpX = am { self.x } else { self.y };
                self.dp_addr(o, i)
            }
            Am::DpInd | Am::DpIndX => {
                let o = self.dp_off(b);
                let i = if let Am::DpIndX = am {
                    self.io_prev(b);
                    self.x
                } else {
                    0
                };
                let p = self.dp_addr(o, i);
                let ptr = self.read_ptr16(b, p);
                Ea::long(dbr | ptr as u32)
            }
            Am::DpIndY => {
                let o = self.dp_off(b);
                let p = self.dp_addr(o, 0);
                let ptr = self.read_ptr16(b, p);
                let y = self.y;
                self.indexed(b, dbr | ptr as u32, y, wr)
            }
            Am::DpIndL | Am::DpIndLY => {
                let o = self.dp_off(b);
                let p = self.dp_addr(o, 0);
                let ptr = self.read_ptr16(b, p) as u32;
                let bank = self.rd(b, p.inc().inc().a) as u32;
                let i = if let Am::DpIndLY = am {
                    self.y as u32
                } else {
                    0
                };
                Ea::long((bank << 16 | ptr) + i)
            }
            Am::Abs => Ea::long(dbr | self.fetch16(b) as u32),
            Am::AbsX | Am::AbsY => {
                let base = dbr | self.fetch16(b) as u32;
                let i = if let Am::AbsX = am { self.x } else { self.y };
                self.indexed(b, base, i, wr)
            }
            Am::Long | Am::LongX => {
                let lo = self.fetch16(b) as u32;
                let bank = self.fetch(b) as u32;
                let i = if let Am::LongX = am { self.x as u32 } else { 0 };
                Ea::long((bank << 16 | lo) + i)
            }
            Am::Sr => {
                let o = self.fetch(b);
                self.io_prev(b);
                Ea {
                    a: self.s.wrapping_add(o as u16) as u32,
                    wrap: 0xFFFF,
                }
            }
            Am::SrIndY => {
                let o = self.fetch(b);
                self.io_prev(b);
                let p = Ea {
                    a: self.s.wrapping_add(o as u16) as u32,
                    wrap: 0xFFFF,
                };
                let ptr = self.read_ptr16(b, p);
                self.io(b, p.inc().a);
                Ea::long((dbr | ptr as u32) + self.y as u32)
            }
        }
    }

    fn load(&mut self, b: &mut impl Bus, ea: Ea, wide: bool) -> u16 {
        let lo = self.rd(b, ea.a) as u16;
        if wide {
            lo | (self.rd(b, ea.inc().a) as u16) << 8
        } else {
            lo
        }
    }
    fn store(&mut self, b: &mut impl Bus, ea: Ea, v: u16, wide: bool) {
        self.wr(b, ea.a, v as u8);
        if wide {
            self.wr(b, ea.inc().a, (v >> 8) as u8);
        }
    }
    fn imm(&mut self, b: &mut impl Bus, wide: bool) -> u16 {
        if wide {
            self.fetch16(b)
        } else {
            self.fetch(b) as u16
        }
    }

    /// Read-modify-write on memory at accumulator width. Emulation mode
    /// re-writes the unmodified byte during the modify cycle.
    fn rmw(&mut self, b: &mut impl Bus, ea: Ea, f: fn(&mut Self, u16) -> u16) {
        let w = self.m16();
        let v = self.load(b, ea, w);
        if self.e {
            self.wr(b, ea.a, v as u8);
        } else {
            self.io(b, if w { ea.inc().a } else { ea.a });
        }
        let r = f(self, v);
        if w {
            self.wr(b, ea.inc().a, (r >> 8) as u8);
        }
        self.wr(b, ea.a, r as u8);
    }
    fn rmw_am(&mut self, b: &mut impl Bus, am: Am, f: fn(&mut Self, u16) -> u16) {
        let ea = self.ea(b, am, true);
        self.rmw(b, ea, f)
    }
    fn rmw_acc(&mut self, b: &mut impl Bus, f: fn(&mut Self, u16) -> u16) {
        self.io_pc(b);
        let r = f(self, self.a);
        let w = self.m16();
        self.a = if w { r } else { (self.a & 0xFF00) | (r & 0xFF) };
    }

    // --- ALU ----------------------------------------------------------------------

    #[inline(always)]
    fn msb(&self) -> u16 {
        if self.m16() { 0x8000 } else { 0x80 }
    }
    fn asl(&mut self, v: u16) -> u16 {
        let s = self.msb();
        self.set_flag(C, v & s != 0);
        let r = v << 1;
        self.set_nz(r, s == 0x8000);
        r
    }
    fn lsr(&mut self, v: u16) -> u16 {
        let s = self.msb();
        self.set_flag(C, v & 1 != 0);
        let r = (v & (s | (s - 1))) >> 1;
        self.set_nz(r, s == 0x8000);
        r
    }
    fn rol(&mut self, v: u16) -> u16 {
        let s = self.msb();
        let r = v << 1 | (self.p & C) as u16;
        self.set_flag(C, v & s != 0);
        self.set_nz(r, s == 0x8000);
        r
    }
    fn ror(&mut self, v: u16) -> u16 {
        let s = self.msb();
        let r = (v & (s | (s - 1))) >> 1 | if self.p & C != 0 { s } else { 0 };
        self.set_flag(C, v & 1 != 0);
        self.set_nz(r, s == 0x8000);
        r
    }
    fn inc(&mut self, v: u16) -> u16 {
        let r = v.wrapping_add(1);
        self.set_nz(r, self.m16());
        r
    }
    fn dec(&mut self, v: u16) -> u16 {
        let r = v.wrapping_sub(1);
        self.set_nz(r, self.m16());
        r
    }
    fn tsb(&mut self, v: u16) -> u16 {
        let w = self.m16();
        self.set_flag(
            Z,
            if w {
                v & self.a == 0
            } else {
                v & self.a & 0xFF == 0
            },
        );
        v | self.a
    }
    fn trb(&mut self, v: u16) -> u16 {
        let w = self.m16();
        self.set_flag(
            Z,
            if w {
                v & self.a == 0
            } else {
                v & self.a & 0xFF == 0
            },
        );
        v & !self.a
    }
    fn bit(&mut self, v: u16, imm: bool) {
        let w = self.m16();
        let s = self.msb();
        self.set_flag(
            Z,
            if w {
                v & self.a == 0
            } else {
                v & self.a & 0xFF == 0
            },
        );
        if !imm {
            self.set_flag(N, v & s != 0);
            self.set_flag(V, v & (s >> 1) != 0);
        }
    }
    fn cmp(&mut self, r: u16, v: u16, wide: bool) {
        let (r, v) = if wide { (r, v) } else { (r & 0xFF, v & 0xFF) };
        self.set_flag(C, r >= v);
        self.set_nz(r.wrapping_sub(v), wide);
    }

    /// ADC/SBC (SBC = ADC of the complement), binary or BCD, 8 or 16 bit.
    fn adc(&mut self, v: u16, sub: bool) {
        let w = self.m16();
        let (mask, sign) = if w {
            (0xFFFFu32, 0x8000u32)
        } else {
            (0xFF, 0x80)
        };
        let a = self.a as u32 & mask;
        let v = if sub {
            !v as u32 & mask
        } else {
            v as u32 & mask
        };
        let mut c = (self.p & C) as u32;
        let r;
        if self.p & D == 0 {
            let s = a + v + c;
            self.set_flag(V, !(a ^ v) & (a ^ s) & sign != 0);
            c = (s > mask) as u32;
            r = s & mask;
        } else {
            let digits = if w { 4 } else { 2 };
            let mut acc = 0u32;
            let mut vflag = false;
            for i in 0..digits {
                let sh = i * 4;
                let mut d = (a >> sh & 0xF) + (v >> sh & 0xF) + c;
                if i == digits - 1 {
                    let raw = acc | (d & 0xF) << sh;
                    vflag = !(a ^ v) & (a ^ raw) & sign != 0;
                }
                if sub {
                    c = (d > 0xF) as u32;
                    if c == 0 {
                        d = d.wrapping_sub(6);
                    }
                } else if d > 9 {
                    d += 6;
                    c = 1;
                } else {
                    c = 0;
                }
                acc |= (d & 0xF) << sh;
            }
            self.set_flag(V, vflag);
            r = acc;
        }
        self.set_flag(C, c != 0);
        self.set_a(r as u16);
    }

    /// The eight accumulator ops of the `aaa bbb c1` / `xxx 100 10` groups.
    fn alu_group(&mut self, b: &mut impl Bus, op: u8) {
        let am = match op & 0x1F {
            0x01 => Am::DpIndX,
            0x03 => Am::Sr,
            0x05 => Am::Dp,
            0x07 => Am::DpIndL,
            0x0D => Am::Abs,
            0x0F => Am::Long,
            0x11 => Am::DpIndY,
            0x12 => Am::DpInd,
            0x13 => Am::SrIndY,
            0x15 => Am::DpX,
            0x17 => Am::DpIndLY,
            0x19 => Am::AbsY,
            0x1D => Am::AbsX,
            0x1F => Am::LongX,
            0x09 => {
                let v = self.imm(b, self.m16());
                return self.alu(op >> 5, v);
            }
            _ => unreachable!("not an ALU opcode: {op:02x}"),
        };
        let w = self.m16();
        if op >> 5 == 4 {
            let ea = self.ea(b, am, true);
            let a = self.a;
            self.store(b, ea, a, w);
        } else {
            let ea = self.ea(b, am, false);
            let v = self.load(b, ea, w);
            self.alu(op >> 5, v);
        }
    }
    fn alu(&mut self, op: u8, v: u16) {
        match op {
            0 => self.set_a(self.a | v),
            1 => self.set_a(self.a & v),
            2 => self.set_a(self.a ^ v),
            3 => self.adc(v, false),
            5 => self.set_a(v),
            6 => self.cmp(self.a, v, self.m16()),
            7 => self.adc(v, true),
            _ => unreachable!(),
        }
    }

    // --- index-register loads/stores/compares ---------------------------------------

    fn ld_index(&mut self, b: &mut impl Bus, am: Option<Am>, y: bool) {
        let w = self.x16();
        let v = match am {
            None => self.imm(b, w),
            Some(am) => {
                let ea = self.ea(b, am, false);
                self.load(b, ea, w)
            }
        };
        if y {
            self.y = v
        } else {
            self.x = v
        }
        self.set_nz(v, w);
    }
    fn st(&mut self, b: &mut impl Bus, am: Am, v: u16, wide: bool) {
        let ea = self.ea(b, am, true);
        self.store(b, ea, v, wide);
    }
    fn cp_index(&mut self, b: &mut impl Bus, am: Option<Am>, r: u16) {
        let w = self.x16();
        let v = match am {
            None => self.imm(b, w),
            Some(am) => {
                let ea = self.ea(b, am, false);
                self.load(b, ea, w)
            }
        };
        self.cmp(r, v, w);
    }
    fn bit_am(&mut self, b: &mut impl Bus, am: Am) {
        let w = self.m16();
        let ea = self.ea(b, am, false);
        let v = self.load(b, ea, w);
        self.bit(v, false);
    }

    // --- control flow ---------------------------------------------------------------

    fn branch(&mut self, b: &mut impl Bus, cond: bool) {
        let off = self.fetch(b) as i8;
        if cond {
            self.io_prev(b);
            let t = self.pc.wrapping_add(off as u16);
            if self.e && (t ^ self.pc) & 0xFF00 != 0 {
                self.io_prev(b);
            }
            self.pc = t;
        }
    }

    fn block_move(&mut self, b: &mut impl Bus, delta: u16) {
        let dst = self.fetch(b);
        let src = self.fetch(b);
        self.dbr = dst;
        let v = self.rd(b, (src as u32) << 16 | self.x as u32);
        let da = (dst as u32) << 16 | self.y as u32;
        self.wr(b, da, v);
        self.io(b, da);
        self.io(b, da);
        self.x = self.idx(self.x.wrapping_add(delta));
        self.y = self.idx(self.y.wrapping_add(delta));
        self.a = self.a.wrapping_sub(1);
        if self.a != 0xFFFF {
            self.pc = self.pc.wrapping_sub(3);
        }
    }

    fn brk(&mut self, b: &mut impl Bus, native: u16, emu: u16) {
        self.fetch(b);
        let p = self.p;
        self.enter_vector(b, if self.e { emu } else { native }, p);
    }

    // --- dispatch ---------------------------------------------------------------------

    pub(super) fn execute(&mut self, b: &mut impl Bus) {
        let op = self.fetch(b);
        match op {
            0x00 => self.brk(b, vector::BRK_N, vector::IRQ_E),
            0x02 => self.brk(b, vector::COP_N, vector::COP_E),

            // RMW: ASL ROL LSR ROR / INC DEC / TSB TRB
            0x06 => self.rmw_am(b, Am::Dp, Self::asl),
            0x0E => self.rmw_am(b, Am::Abs, Self::asl),
            0x16 => self.rmw_am(b, Am::DpX, Self::asl),
            0x1E => self.rmw_am(b, Am::AbsX, Self::asl),
            0x0A => self.rmw_acc(b, Self::asl),
            0x26 => self.rmw_am(b, Am::Dp, Self::rol),
            0x2E => self.rmw_am(b, Am::Abs, Self::rol),
            0x36 => self.rmw_am(b, Am::DpX, Self::rol),
            0x3E => self.rmw_am(b, Am::AbsX, Self::rol),
            0x2A => self.rmw_acc(b, Self::rol),
            0x46 => self.rmw_am(b, Am::Dp, Self::lsr),
            0x4E => self.rmw_am(b, Am::Abs, Self::lsr),
            0x56 => self.rmw_am(b, Am::DpX, Self::lsr),
            0x5E => self.rmw_am(b, Am::AbsX, Self::lsr),
            0x4A => self.rmw_acc(b, Self::lsr),
            0x66 => self.rmw_am(b, Am::Dp, Self::ror),
            0x6E => self.rmw_am(b, Am::Abs, Self::ror),
            0x76 => self.rmw_am(b, Am::DpX, Self::ror),
            0x7E => self.rmw_am(b, Am::AbsX, Self::ror),
            0x6A => self.rmw_acc(b, Self::ror),
            0xE6 => self.rmw_am(b, Am::Dp, Self::inc),
            0xEE => self.rmw_am(b, Am::Abs, Self::inc),
            0xF6 => self.rmw_am(b, Am::DpX, Self::inc),
            0xFE => self.rmw_am(b, Am::AbsX, Self::inc),
            0x1A => self.rmw_acc(b, Self::inc),
            0xC6 => self.rmw_am(b, Am::Dp, Self::dec),
            0xCE => self.rmw_am(b, Am::Abs, Self::dec),
            0xD6 => self.rmw_am(b, Am::DpX, Self::dec),
            0xDE => self.rmw_am(b, Am::AbsX, Self::dec),
            0x3A => self.rmw_acc(b, Self::dec),
            0x04 => self.rmw_am(b, Am::Dp, Self::tsb),
            0x0C => self.rmw_am(b, Am::Abs, Self::tsb),
            0x14 => self.rmw_am(b, Am::Dp, Self::trb),
            0x1C => self.rmw_am(b, Am::Abs, Self::trb),

            // BIT
            0x89 => {
                let v = self.imm(b, self.m16());
                self.bit(v, true);
            }
            0x24 => self.bit_am(b, Am::Dp),
            0x2C => self.bit_am(b, Am::Abs),
            0x34 => self.bit_am(b, Am::DpX),
            0x3C => self.bit_am(b, Am::AbsX),

            // Index loads/stores/compares, STZ
            0xA2 => self.ld_index(b, None, false),
            0xA6 => self.ld_index(b, Some(Am::Dp), false),
            0xAE => self.ld_index(b, Some(Am::Abs), false),
            0xB6 => self.ld_index(b, Some(Am::DpY), false),
            0xBE => self.ld_index(b, Some(Am::AbsY), false),
            0xA0 => self.ld_index(b, None, true),
            0xA4 => self.ld_index(b, Some(Am::Dp), true),
            0xAC => self.ld_index(b, Some(Am::Abs), true),
            0xB4 => self.ld_index(b, Some(Am::DpX), true),
            0xBC => self.ld_index(b, Some(Am::AbsX), true),
            0x86 => self.st(b, Am::Dp, self.x, self.x16()),
            0x8E => self.st(b, Am::Abs, self.x, self.x16()),
            0x96 => self.st(b, Am::DpY, self.x, self.x16()),
            0x84 => self.st(b, Am::Dp, self.y, self.x16()),
            0x8C => self.st(b, Am::Abs, self.y, self.x16()),
            0x94 => self.st(b, Am::DpX, self.y, self.x16()),
            0x64 => self.st(b, Am::Dp, 0, self.m16()),
            0x74 => self.st(b, Am::DpX, 0, self.m16()),
            0x9C => self.st(b, Am::Abs, 0, self.m16()),
            0x9E => self.st(b, Am::AbsX, 0, self.m16()),
            0xE0 => self.cp_index(b, None, self.x),
            0xE4 => self.cp_index(b, Some(Am::Dp), self.x),
            0xEC => self.cp_index(b, Some(Am::Abs), self.x),
            0xC0 => self.cp_index(b, None, self.y),
            0xC4 => self.cp_index(b, Some(Am::Dp), self.y),
            0xCC => self.cp_index(b, Some(Am::Abs), self.y),

            // Branches
            0x10 => self.branch(b, self.p & N == 0),
            0x30 => self.branch(b, self.p & N != 0),
            0x50 => self.branch(b, self.p & V == 0),
            0x70 => self.branch(b, self.p & V != 0),
            0x90 => self.branch(b, self.p & C == 0),
            0xB0 => self.branch(b, self.p & C != 0),
            0xD0 => self.branch(b, self.p & Z == 0),
            0xF0 => self.branch(b, self.p & Z != 0),
            0x80 => self.branch(b, true),
            0x82 => {
                let off = self.fetch16(b);
                self.io_prev(b);
                self.pc = self.pc.wrapping_add(off);
            }

            // Jumps, calls, returns
            0x4C => self.pc = self.fetch16(b),
            0x5C => {
                let pc = self.fetch16(b);
                self.pbr = self.fetch(b);
                self.pc = pc;
            }
            0x6C => {
                let a = self.fetch16(b);
                self.pc = self.read_ptr16(
                    b,
                    Ea {
                        a: a as u32,
                        wrap: 0xFFFF,
                    },
                );
            }
            0x7C => {
                let a = self.fetch16(b).wrapping_add(self.x);
                self.io_prev(b);
                let pbr = (self.pbr as u32) << 16;
                self.pc = self.read_ptr16(
                    b,
                    Ea {
                        a: pbr | a as u32,
                        wrap: 0xFFFF,
                    },
                );
            }
            0xDC => {
                let a = self.fetch16(b);
                let p = Ea {
                    a: a as u32,
                    wrap: 0xFFFF,
                };
                let pc = self.read_ptr16(b, p);
                self.pbr = self.rd(b, p.inc().inc().a);
                self.pc = pc;
            }
            0x20 => {
                let t = self.fetch16(b);
                self.io_prev(b);
                let r = self.pc.wrapping_sub(1);
                self.push16(b, r);
                self.pc = t;
            }
            0xFC => {
                let lo = self.fetch(b) as u16;
                // Despite being 65816-only, this pushes with the page-1 wrap.
                let r = self.pc;
                self.push16(b, r);
                let hi = self.fetch(b) as u16;
                self.io_prev(b);
                let a = (hi << 8 | lo).wrapping_add(self.x);
                let pbr = (self.pbr as u32) << 16;
                self.pc = self.read_ptr16(
                    b,
                    Ea {
                        a: pbr | a as u32,
                        wrap: 0xFFFF,
                    },
                );
            }
            0x22 => {
                let t = self.fetch16(b);
                let (pbr, sa) = (self.pbr, self.s as u32);
                self.push_n(b, pbr);
                self.io(b, sa);
                self.pbr = self.fetch(b);
                let r = self.pc.wrapping_sub(1);
                self.push16_n(b, r);
                self.pc = t;
                self.fix_s();
            }
            0x60 => {
                self.io_pc(b);
                self.io_pc(b);
                self.pc = self.pull16(b).wrapping_add(1);
                let sa = self.s as u32;
                self.io(b, sa);
            }
            0x6B => {
                self.io_pc(b);
                self.io_pc(b);
                self.pc = self.pull16_n(b).wrapping_add(1);
                self.pbr = self.pull_n(b);
                self.fix_s();
            }
            0x40 => {
                self.io_pc(b);
                self.io_pc(b);
                let p = self.pull(b);
                self.set_p(p);
                self.pc = self.pull16(b);
                if !self.e {
                    self.pbr = self.pull(b);
                }
            }

            // Stack
            0x48 => {
                self.io_pc(b);
                let (a, w) = (self.a, self.m16());
                if w {
                    self.push16(b, a)
                } else {
                    self.push(b, a as u8)
                }
            }
            0xDA | 0x5A => {
                self.io_pc(b);
                let (v, w) = (if op == 0xDA { self.x } else { self.y }, self.x16());
                if w {
                    self.push16(b, v)
                } else {
                    self.push(b, v as u8)
                }
            }
            0x08 => {
                self.io_pc(b);
                let p = self.p;
                self.push(b, p);
            }
            0x8B => {
                self.io_pc(b);
                let v = self.dbr;
                self.push(b, v);
            }
            0x4B => {
                self.io_pc(b);
                let v = self.pbr;
                self.push(b, v);
            }
            0x0B => {
                self.io_pc(b);
                let v = self.d;
                self.push16_n(b, v);
                self.fix_s();
            }
            0x68 => {
                self.io_pc(b);
                self.io_pc(b);
                let v = if self.m16() {
                    self.pull16(b)
                } else {
                    self.pull(b) as u16
                };
                self.set_a(v);
            }
            0xFA | 0x7A => {
                self.io_pc(b);
                self.io_pc(b);
                let w = self.x16();
                let v = if w {
                    self.pull16(b)
                } else {
                    self.pull(b) as u16
                };
                if op == 0xFA {
                    self.x = v
                } else {
                    self.y = v
                }
                self.set_nz(v, w);
            }
            0x28 => {
                self.io_pc(b);
                self.io_pc(b);
                let p = self.pull(b);
                self.set_p(p);
            }
            0xAB => {
                self.io_pc(b);
                self.io_pc(b);
                self.dbr = self.pull_n(b);
                self.set_nz(self.dbr as u16, false);
                self.fix_s();
            }
            0x2B => {
                self.io_pc(b);
                self.io_pc(b);
                self.d = self.pull16_n(b);
                self.set_nz(self.d, true);
                self.fix_s();
            }
            0xF4 => {
                let v = self.fetch16(b);
                self.push16_n(b, v);
                self.fix_s();
            }
            0xD4 => {
                let o = self.dp_off(b);
                let p = self.dp_addr(o, 0);
                let v = self.read_ptr16(b, p);
                self.push16_n(b, v);
                self.fix_s();
            }
            0x62 => {
                let off = self.fetch16(b);
                self.io_prev(b);
                let v = self.pc.wrapping_add(off);
                self.push16_n(b, v);
                self.fix_s();
            }

            // Flags and mode
            0x18 => self.flag_op(b, C, false),
            0x38 => self.flag_op(b, C, true),
            0x58 => self.flag_op(b, I, false),
            0x78 => self.flag_op(b, I, true),
            0xB8 => self.flag_op(b, V, false),
            0xD8 => self.flag_op(b, D, false),
            0xF8 => self.flag_op(b, D, true),
            0xC2 => {
                let v = self.fetch(b);
                self.io_prev(b);
                self.set_p(self.p & !v);
            }
            0xE2 => {
                let v = self.fetch(b);
                self.io_prev(b);
                self.set_p(self.p | v);
            }
            0xFB => {
                self.io_pc(b);
                let c = self.p & C != 0;
                self.set_flag(C, self.e);
                self.e = c;
                if c {
                    self.s = 0x100 | (self.s & 0xFF);
                }
                self.set_p(self.p);
            }

            // Transfers
            0xAA => self.xfer_idx(b, self.a, false),
            0xA8 => self.xfer_idx(b, self.a, true),
            0xBA => self.xfer_idx(b, self.s, false),
            0x9B => self.xfer_idx(b, self.x, true),
            0xBB => self.xfer_idx(b, self.y, false),
            0x8A => {
                self.io_pc(b);
                self.set_a(self.x);
            }
            0x98 => {
                self.io_pc(b);
                self.set_a(self.y);
            }
            0x9A => {
                self.io_pc(b);
                self.s = if self.e {
                    0x100 | (self.x & 0xFF)
                } else {
                    self.x
                };
            }
            0x1B => {
                self.io_pc(b);
                self.s = if self.e {
                    0x100 | (self.a & 0xFF)
                } else {
                    self.a
                };
            }
            0x3B => {
                self.io_pc(b);
                self.a = self.s;
                self.set_nz(self.a, true);
            }
            0x5B => {
                self.io_pc(b);
                self.d = self.a;
                self.set_nz(self.d, true);
            }
            0x7B => {
                self.io_pc(b);
                self.a = self.d;
                self.set_nz(self.a, true);
            }
            0xEB => {
                self.io_pc(b);
                self.io_pc(b);
                self.a = self.a.rotate_left(8);
                self.set_nz(self.a, false);
            }

            // Index inc/dec
            0xE8 => self.step_idx(b, false, 1),
            0xCA => self.step_idx(b, false, 0xFFFF),
            0xC8 => self.step_idx(b, true, 1),
            0x88 => self.step_idx(b, true, 0xFFFF),

            // Block moves
            0x54 => self.block_move(b, 1),
            0x44 => self.block_move(b, 0xFFFF),

            // Misc
            0xEA => self.io_pc(b),
            // WDM: the signature byte is skipped with an internal cycle, not read.
            0x42 => {
                self.io_pc(b);
                self.pc = self.pc.wrapping_add(1);
            }
            0xCB => {
                self.io_pc(b);
                self.io_pc(b);
                self.waiting = true;
            }
            0xDB => {
                self.io_pc(b);
                self.io_pc(b);
                self.stopped = true;
            }

            _ => self.alu_group(b, op),
        }
    }

    fn flag_op(&mut self, b: &mut impl Bus, f: u8, on: bool) {
        self.io_pc(b);
        self.set_flag(f, on);
    }
    fn xfer_idx(&mut self, b: &mut impl Bus, v: u16, to_y: bool) {
        self.io_pc(b);
        let v = self.idx(v);
        if to_y {
            self.y = v
        } else {
            self.x = v
        }
        self.set_nz(v, self.x16());
    }
    fn step_idx(&mut self, b: &mut impl Bus, y: bool, d: u16) {
        self.io_pc(b);
        let w = self.x16();
        let r = if y { &mut self.y } else { &mut self.x };
        let v = r.wrapping_add(d) & if w { 0xFFFF } else { 0xFF };
        *r = v;
        self.set_nz(v, w);
    }
}

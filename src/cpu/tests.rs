//! Behaviour the SingleStepTests vectors don't exercise: reset, hardware
//! interrupts, WAI/STP run state. Instruction-level ground truth lives in
//! `tests/singlestep.rs`.

use super::*;

struct Ram {
    mem: Vec<u8>,
    irq: bool,
    nmi: bool,
    log: Vec<(char, u32, u8)>,
}

impl Ram {
    fn new() -> Self {
        Ram {
            mem: vec![0; 1 << 24],
            irq: false,
            nmi: false,
            log: Vec::new(),
        }
    }
    fn vec(&mut self, at: u16, to: u16) {
        self.mem[at as usize] = to as u8;
        self.mem[at as usize + 1] = (to >> 8) as u8;
    }
}

impl Bus for Ram {
    fn read(&mut self, addr: u32) -> u8 {
        let v = self.mem[addr as usize];
        self.log.push(('r', addr, v));
        v
    }
    fn write(&mut self, addr: u32, val: u8) {
        self.mem[addr as usize] = val;
        self.log.push(('w', addr, val));
    }
    fn idle(&mut self, addr: u32) {
        self.log.push(('i', addr, 0));
    }
    fn irq(&self) -> bool {
        self.irq
    }
    fn take_nmi(&mut self) -> bool {
        std::mem::take(&mut self.nmi)
    }
}

fn native(cpu: &mut Cpu) {
    cpu.e = false;
    cpu.p = 0;
    cpu.s = 0x1FF0;
    cpu.pbr = 0x12;
    cpu.pc = 0x3456;
}

#[test]
fn reset_enters_emulation_and_loads_vector() {
    let mut bus = Ram::new();
    bus.vec(vector::RESET, 0xC000);
    let mut cpu = Cpu {
        p: D,
        s: 0x1234,
        pbr: 5,
        dbr: 6,
        d: 7,
        x: 0xABCD,
        ..Cpu::default()
    };
    cpu.reset(&mut bus);
    assert_eq!((cpu.pc, cpu.pbr, cpu.dbr, cpu.d), (0xC000, 0, 0, 0));
    assert!(cpu.e);
    assert_eq!(cpu.p & (M | X | I | D), M | X | I);
    assert_eq!(cpu.s >> 8, 1);
    assert_eq!(cpu.x, 0xCD);
    assert!(bus.log.iter().all(|e| e.0 != 'w'), "reset must not write");
}

#[test]
fn native_irq_pushes_pbr_and_uses_native_vector() {
    let mut bus = Ram::new();
    bus.vec(vector::IRQ_N, 0x8000);
    bus.irq = true;
    let mut cpu = Cpu::default();
    native(&mut cpu);
    cpu.p = D | C;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.pbr, cpu.pc, cpu.s), (0, 0x8000, 0x1FEC));
    assert_eq!(&bus.mem[0x1FED..=0x1FF0], &[D | C, 0x56, 0x34, 0x12]);
    assert_eq!(cpu.p & (I | D), I);
}

#[test]
fn masked_irq_is_ignored() {
    let mut bus = Ram::new();
    bus.irq = true;
    let mut cpu = Cpu::default();
    native(&mut cpu);
    cpu.p = I;
    bus.mem[0x123456] = 0xEA; // NOP
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pc, 0x3457);
}

#[test]
fn emulation_irq_and_nmi_vectors_and_b_flag() {
    let mut bus = Ram::new();
    bus.vec(vector::IRQ_E, 0x9000);
    bus.vec(vector::NMI_E, 0xA000);
    let mut cpu = Cpu {
        e: true,
        p: M | X,
        s: 0x01FF,
        pc: 0x1234,
        ..Cpu::default()
    };
    bus.irq = true;
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!((cpu.pc, cpu.s), (0x9000, 0x01FC));
    assert_eq!(bus.mem[0x01FD], M, "B (bit 4) clear for hardware IRQ");
    bus.irq = false;
    bus.nmi = true;
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, 0xA000);
}

#[test]
fn native_nmi_vector_and_edge_once() {
    let mut bus = Ram::new();
    bus.vec(vector::NMI_N, 0x7000);
    bus.mem[0x7000] = 0xEA;
    bus.nmi = true;
    let mut cpu = Cpu::default();
    native(&mut cpu);
    cpu.p = I; // NMI ignores I
    cpu.step(&mut bus);
    assert_eq!((cpu.pbr, cpu.pc), (0, 0x7000));
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x7001);
}

#[test]
fn wai_idles_until_irq_then_resumes_even_if_masked() {
    let mut bus = Ram::new();
    let mut cpu = Cpu::default();
    native(&mut cpu);
    cpu.p = I;
    bus.mem[0x123456] = 0xCB; // WAI
    bus.mem[0x123457] = 0xEA; // NOP
    assert_eq!(cpu.step(&mut bus), 3);
    assert!(cpu.waiting);
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!(cpu.pc, 0x3457);
    bus.irq = true;
    assert_eq!(cpu.step(&mut bus), 2, "masked IRQ wakes WAI and continues");
    assert!(!cpu.waiting);
    assert_eq!(cpu.pc, 0x3458);
}

#[test]
fn stp_halts_until_reset() {
    let mut bus = Ram::new();
    bus.vec(vector::RESET, 0x4000);
    let mut cpu = Cpu::default();
    native(&mut cpu);
    bus.mem[0x123456] = 0xDB; // STP
    cpu.step(&mut bus);
    assert!(cpu.stopped);
    bus.irq = true;
    bus.nmi = true;
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!(cpu.pc, 0x3457);
    cpu.reset(&mut bus);
    assert!(!cpu.stopped);
    assert_eq!(cpu.pc, 0x4000);
}

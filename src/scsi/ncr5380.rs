//! The NCR 5380 SCSI interface chip, as an initiator (and the target-role
//! bits it has), from SP-1051 (page numbers are the manual's own).
//!
//! | reg | read [DS p10] | write |
//! |---|---|---|
//! | 0 | Current SCSI Data | Output Data |
//! | 1 | Initiator Command | Initiator Command |
//! | 2 | Mode | Mode |
//! | 3 | Target Command | Target Command |
//! | 4 | Current SCSI Bus Status | Select Enable |
//! | 5 | Bus and Status | Start DMA Send |
//! | 6 | Input Data | Start DMA Target Receive |
//! | 7 | Reset Parity/Interrupts | Start DMA Initiator Receive |
//!
//! DMA's DACK/IOR/IOW cycle is `dack_read`/`dack_write`: one whole DACK
//! pulse, as a pseudo-DMA host makes it [DS p25 §10.4]. The chip is
//! clockless [DS p18]; its bus delays (400 ns bus free, 2.2 µs arbitration)
//! are far below one host access, so the model settles the bus at once.

use super::{Lines, Phase, ScsiTarget};

/// Mode register bits [DS p13].
pub mod mode {
    pub const BLOCK_DMA: u8 = 0x80;
    pub const TARGET: u8 = 0x40;
    pub const PARITY_CHECK: u8 = 0x20;
    pub const PARITY_INT: u8 = 0x10;
    pub const EOP_INT: u8 = 0x08;
    pub const MONITOR_BSY: u8 = 0x04;
    pub const DMA: u8 = 0x02;
    pub const ARBITRATE: u8 = 0x01;
}

/// Initiator Command register bits [DS p11-12].
pub mod icr {
    pub const RST: u8 = 0x80;
    /// Write: TEST MODE. Read: AIP.
    pub const TEST: u8 = 0x40;
    pub const AIP: u8 = 0x40;
    /// Write: DIFF ENBL (5381 only). Read: LA.
    pub const DIFF: u8 = 0x20;
    pub const LA: u8 = 0x20;
    pub const ACK: u8 = 0x10;
    pub const BSY: u8 = 0x08;
    pub const SEL: u8 = 0x04;
    pub const ATN: u8 = 0x02;
    pub const DBUS: u8 = 0x01;
}

/// Bus and Status register bits [DS p15-16].
pub mod bas {
    pub const END_DMA: u8 = 0x80;
    pub const DRQ: u8 = 0x40;
    pub const PARITY_ERR: u8 = 0x20;
    pub const IRQ: u8 = 0x10;
    pub const PHASE_MATCH: u8 = 0x08;
    pub const BUSY_ERR: u8 = 0x04;
    pub const ATN: u8 = 0x02;
    pub const ACK: u8 = 0x01;
}

/// Current SCSI Bus Status bits [DS p15].
pub mod cbs {
    pub const RST: u8 = 0x80;
    pub const BSY: u8 = 0x40;
    pub const REQ: u8 = 0x20;
    pub const MSG: u8 = 0x10;
    pub const CD: u8 = 0x08;
    pub const IO: u8 = 0x04;
    pub const SEL: u8 = 0x02;
    pub const DBP: u8 = 0x01;
}

/// Which start-DMA register was written [DS p16-17].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dma {
    Send,
    TargetReceive,
    InitiatorReceive,
}

/// The chip's own state: registers, latches and the DMA logic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Regs {
    odr: u8,
    /// Initiator Command as written (bits 7-0; 6 and 5 are TEST/DIFF).
    icr: u8,
    mode: u8,
    tcr: u8,
    ser: u8,
    idr: u8,
    aip: bool,
    la: bool,
    end_dma: bool,
    irq: bool,
    parity_err: bool,
    busy_err: bool,
    dma: Option<Dma>,
    drq: bool,
    /// ACK the DMA logic asserts, apart from the ICR's ASSERT ACK.
    dma_ack: bool,
    /// Send: a byte is in Output Data, not yet taken by the target.
    tx_full: bool,
    /// Receive: a byte is in Input Data, not yet read through DACK.
    rx_full: bool,
    /// EOP came: no further byte is requested [DS p6].
    eop_seen: bool,
    /// Edge memories: REQ, and the selection-interrupt condition.
    prev_req: bool,
    prev_selected: bool,
}

pub struct Ncr5380 {
    r: Regs,
    targets: Vec<Box<dyn ScsiTarget + Send>>,
    /// What each target drove after the last settle.
    drives: Vec<Lines>,
    bus: Lines,
    /// The time (14M ticks) for the targets: the host's clock.
    now: u64,
}

impl Default for Ncr5380 {
    fn default() -> Self {
        Self::new()
    }
}

fn or_all<'a>(it: impl Iterator<Item = &'a Lines>) -> Lines {
    it.fold(Lines::default(), |a, &b| a.or(b))
}

impl Ncr5380 {
    pub fn new() -> Self {
        Ncr5380 { r: Regs::default(), targets: Vec::new(), drives: Vec::new(), bus: Lines::default(), now: 0 }
    }

    /// Put a target on the bus at its ID (mailbox #15: IDs are stable; one
    /// device an ID).
    pub fn attach(&mut self, t: Box<dyn ScsiTarget + Send>) -> Result<(), String> {
        let id = t.id();
        if id > 7 {
            return Err(format!("SCSI IDs are 0-7, not {id}"));
        }
        if self.index(id).is_some() {
            return Err(format!("SCSI ID {id} is taken"));
        }
        self.targets.push(t);
        self.drives.push(Lines::default());
        self.settle();
        Ok(())
    }

    /// Take the target at `id` off the bus; refused while it holds BSY,
    /// so a transfer is never cut in half (#15).
    pub fn detach(&mut self, id: u8) -> Result<Box<dyn ScsiTarget + Send>, String> {
        let i = self.index(id).ok_or(format!("no target at SCSI ID {id}"))?;
        if self.drives[i].bsy {
            return Err(format!("SCSI ID {id} is busy"));
        }
        self.drives.remove(i);
        let t = self.targets.remove(i);
        self.settle();
        Ok(t)
    }

    pub fn target_mut(&mut self, id: u8) -> Option<&mut (dyn ScsiTarget + Send + 'static)> {
        let i = self.index(id)?;
        Some(self.targets[i].as_mut())
    }

    /// The targets' activity lights lit since the last call, a bit per ID.
    pub fn take_leds(&mut self) -> u8 {
        self.targets.iter_mut().fold(0, |m, t| if t.take_led() { m | 1 << t.id() } else { m })
    }

    /// The IDs on the bus, in order.
    pub fn ids(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.targets.iter().map(|t| t.id()).collect();
        v.sort();
        v
    }

    fn index(&self, id: u8) -> Option<usize> {
        self.targets.iter().position(|t| t.id() == id)
    }

    /// The host's time, for the next accesses: a timed target may have
    /// moved on (REQ up once its data is ready).
    pub fn set_time(&mut self, now: u64) {
        if now != self.now {
            self.now = now;
            self.settle();
        }
    }

    /// A CPU read: CS + IOR with A2-A0 = `reg` [DS p10].
    pub fn read(&mut self, reg: u8) -> u8 {
        let (r, b) = (&self.r, &self.bus);
        match reg & 7 {
            0 => b.data,
            1 => (r.icr & (icr::RST | 0x1F)) | (r.aip as u8) << 6 | (r.la as u8) << 5,
            2 => r.mode,
            // [DS p14] bits 4-6 are unused and bit 7 is the 53C80's LAST
            // BYTE SENT. [INF] the 5380 reads them as 0.
            3 => r.tcr & 0x0F,
            4 => (b.rst as u8) << 7 | (b.bsy as u8) << 6 | (b.req as u8) << 5 | (b.msg as u8) << 4
                | (b.cd as u8) << 3 | (b.io as u8) << 2 | (b.sel as u8) << 1 | b.dbp as u8,
            5 => (r.end_dma as u8) << 7 | (r.drq as u8) << 6 | (r.parity_err as u8) << 5 | (r.irq as u8) << 4
                | (self.phase_match() as u8) << 3 | (r.busy_err as u8) << 2 | (b.atn as u8) << 1 | b.ack as u8,
            6 => r.idr,
            _ => {
                // [DS p17 §6.9] the read resets PARITY ERROR, IRQ and BUSY
                // ERROR. [INF] what it drives onto D0-D7 isn't stated: 0.
                self.r.parity_err = false;
                self.r.irq = false;
                self.r.busy_err = false;
                self.settle();
                0
            }
        }
    }

    /// A CPU write: CS + IOW with A2-A0 = `reg` [DS p10].
    pub fn write(&mut self, reg: u8, v: u8) {
        match reg & 7 {
            0 => self.r.odr = v,
            1 => {
                if v & icr::RST != 0 && self.r.icr & icr::RST == 0 {
                    // [DS p11, p23 §9.3] RST out, IRQ, and an internal reset
                    // of everything but the interrupt latch and ASSERT RST.
                    self.r = Regs { irq: true, icr: icr::RST, ..Regs::default() };
                } else if self.r.icr & icr::RST != 0 && v & icr::RST != 0 {
                    // Held in reset while RST is asserted.
                } else {
                    self.r.icr = v;
                }
            }
            2 => {
                let mut v = v;
                // [DS p14] "BSY must be active in order to set the DMA Mode bit."
                if v & mode::DMA != 0 && self.r.mode & mode::DMA == 0 && !self.bus.bsy {
                    v &= !mode::DMA;
                }
                if v & mode::DMA == 0 {
                    self.stop_dma();
                }
                if v & mode::ARBITRATE == 0 {
                    // [DS p12] AIP "will remain active until the ARBITRATE bit is reset".
                    self.r.aip = false;
                    self.r.la = false;
                }
                self.r.mode = v;
            }
            3 => self.r.tcr = v,
            4 => self.r.ser = v,
            // [DS p16-17 §6.8] the start-DMA registers; the data is ignored.
            // DMA MODE must already be set.
            5 if self.r.mode & mode::DMA != 0 => {
                self.r.dma = Some(Dma::Send);
                self.r.tx_full = false;
                self.r.drq = !self.r.eop_seen; // [DS p24] ready for a byte
            }
            6 if self.r.mode & mode::DMA != 0 => {
                // [INF] the target role's DMA receive isn't modelled: this
                // card is always the initiator.
                self.r.dma = Some(Dma::TargetReceive);
            }
            7 if self.r.mode & mode::DMA != 0 => {
                self.r.dma = Some(Dma::InitiatorReceive);
                self.r.rx_full = false;
            }
            _ => {}
        }
        self.settle();
    }

    /// One DACK + IOR cycle: the Input Data Register through the DMA
    /// handshake [DS p11]. With DRQ low it moves nothing (mailbox #6).
    pub fn dack_read(&mut self, eop: bool) -> u8 {
        if !self.r.drq || self.r.dma != Some(Dma::InitiatorReceive) {
            return self.r.idr;
        }
        // [DS p6] DACK resets DRQ; the byte is taken and ACK answers REQ.
        let v = self.r.idr;
        self.r.drq = false;
        self.r.rx_full = false;
        self.r.dma_ack = true;
        self.eop(eop);
        self.settle();
        v
    }

    /// One DACK + IOW cycle into the Output Data Register [DS p10].
    pub fn dack_write(&mut self, v: u8, eop: bool) {
        if !self.r.drq || self.r.dma != Some(Dma::Send) {
            return;
        }
        // [DS p25 §10.5.2] the last byte's ACK stays up until DACK cycles
        // again: this cycle releases it, and the new byte waits for REQ.
        self.r.drq = false;
        self.r.dma_ack = false;
        self.r.odr = v;
        self.r.tx_full = true;
        self.eop(eop);
        self.settle();
    }

    pub fn drq(&self) -> bool {
        self.r.drq
    }

    pub fn irq(&self) -> bool {
        self.r.irq
    }

    /// The RESET pin [DS p7, p23 §9.1]: every register and latch cleared;
    /// not a SCSI bus reset.
    pub fn reset(&mut self) {
        self.r = Regs::default();
        self.settle();
    }

    pub fn bus(&self) -> Lines {
        self.bus
    }

    /// [DS p16] PHASE MATCH: MSG, C/D, I/O against TCR bits 2-0.
    fn phase_match(&self) -> bool {
        self.bus.phase() as u8 == self.r.tcr & 7
    }

    /// [DS p20 §8.2] EOP during the DACK cycle: END OF DMA, the interrupt
    /// if enabled, and no further request.
    fn eop(&mut self, eop: bool) {
        if eop {
            self.r.end_dma = true;
            self.r.eop_seen = true;
            if self.r.mode & mode::EOP_INT != 0 {
                self.r.irq = true;
            }
        }
    }

    /// [DS p25 §10.5.3] DMA MODE reset: DRQ drops [DS p15], END OF DMA
    /// resets [DS p15], and the DMA logic lets go of ACK.
    fn stop_dma(&mut self) {
        let r = &mut self.r;
        r.dma = None;
        r.drq = false;
        r.dma_ack = false;
        r.tx_full = false;
        r.rx_full = false;
        r.end_dma = false;
        r.eop_seen = false;
    }

    /// What the chip drives, given what the targets drive.
    fn drive(&self, others: &Lines) -> Lines {
        let r = &self.r;
        let mut l = Lines::default();
        // [DS p11] TEST MODE disables all output drivers.
        if r.icr & icr::TEST != 0 {
            return l;
        }
        l.rst = r.icr & icr::RST != 0;
        if r.aip {
            // [DS p12] arbitrating: BSY and the Output Data Register.
            l.bsy = true;
            l.drive_data(r.odr);
        }
        l.bsy |= r.icr & icr::BSY != 0;
        l.sel = r.icr & icr::SEL != 0;
        let target = r.mode & mode::TARGET != 0;
        if target {
            // [DS p13-14] the Target Command Register drives the phase and REQ.
            l.set_phase(Phase::from_bits(r.tcr));
            l.req = r.tcr & 0x08 != 0;
        } else {
            l.atn = r.icr & icr::ATN != 0;
            l.ack = r.icr & icr::ACK != 0 || r.dma_ack;
        }
        if r.icr & icr::DBUS != 0 {
            // [DS p12] as initiator, only with I/O false and the phase
            // lines matching the TCR.
            if target || (!others.io && others.phase() as u8 == r.tcr & 7) {
                l.drive_data(r.odr);
            }
        }
        l
    }

    /// The chip's reaction to the settled bus.
    fn observe(&mut self, bus: &Lines, others: &Lines) {
        let r = &mut self.r;
        if r.mode & mode::ARBITRATE != 0 {
            // [DS p18 §7] arbitration starts on a bus free (BSY and SEL false).
            if !r.aip && !bus.bsy && !bus.sel {
                r.aip = true;
            }
            // [DS p12] LA: SEL asserted by another device while arbitrating.
            if r.aip && others.sel {
                r.la = true;
            }
        }
        // [DS p13, p16] MONITOR BUSY: a lost BSY latches BUSY ERROR, clears
        // the ICR's low six bits and DMA MODE; [DS p22 §8.6] interrupts.
        if r.mode & mode::MONITOR_BSY != 0 && !bus.bsy {
            if !r.busy_err {
                r.busy_err = true;
                r.irq = true;
            }
            r.icr &= !0x3F;
            r.mode &= !mode::DMA;
            self.stop_dma();
        }
        let r = &mut self.r;
        // [DS p19 §8.1] selection interrupt: SEL, BSY false, an enabled ID.
        let selected = bus.sel && !bus.bsy && bus.data & r.ser != 0;
        if selected && !r.prev_selected {
            r.irq = true;
        }
        r.prev_selected = selected;
        let matched = bus.phase() as u8 == r.tcr & 7;
        let initiator = r.mode & mode::TARGET == 0;
        if r.mode & mode::DMA != 0 && initiator {
            // [DS p22 §8.5] REQ rising with the phase mismatched: IRQ, and
            // the REQ isn't recognised.
            if bus.req && !r.prev_req && !matched {
                r.irq = true;
            }
            match r.dma {
                Some(Dma::InitiatorReceive) => {
                    if r.dma_ack && !bus.req {
                        r.dma_ack = false;
                    }
                    // [DS p11] REQ latches the byte into Input Data; DRQ.
                    if !r.dma_ack && !r.rx_full && !r.eop_seen && bus.req && matched {
                        r.idr = bus.data;
                        r.rx_full = true;
                        r.drq = true;
                    }
                }
                Some(Dma::Send) => {
                    // The byte goes out on REQ with ACK; the register is
                    // free again, so DRQ.
                    if r.tx_full && !r.dma_ack && bus.req && matched {
                        r.dma_ack = true;
                        r.tx_full = false;
                        r.drq = !r.eop_seen;
                    }
                }
                _ => {}
            }
        }
        r.prev_req = bus.req;
    }

    /// Run the chip and the targets against each other until the bus stops
    /// moving. Every device reacts within one host access [DS p18].
    fn settle(&mut self) {
        for _ in 0..256 {
            let before = (self.r.clone(), self.drives.clone());
            let tbus = or_all(self.drives.iter());
            let mine = self.drive(&tbus);
            for i in 0..self.targets.len() {
                let rest = or_all(self.drives.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, l)| l));
                self.drives[i] = self.targets[i].react(&mine.or(rest), self.now);
            }
            let tbus = or_all(self.drives.iter());
            self.bus = self.drive(&tbus).or(tbus);
            let bus = self.bus;
            self.observe(&bus, &tbus);
            self.bus = self.drive(&tbus).or(tbus);
            if (self.r.clone(), self.drives.clone()) == before {
                return;
            }
        }
        debug_assert!(false, "the SCSI bus didn't settle");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scsi::{Device, Reply, Target, GOOD};
    use std::sync::{Arc, Mutex};

    /// A stub device: opcode $08 answers DATA IN of `len` bytes 0,1,2..;
    /// opcode $0A takes DATA OUT of `len` bytes into `got`; $00 is no-data.
    struct Stub {
        got: Arc<Mutex<Vec<u8>>>,
        msgs: Arc<Mutex<Vec<u8>>>,
    }
    impl Device for Stub {
        fn command(&mut self, cdb: &[u8], _now: u64) -> Reply {
            match cdb[0] {
                0x08 => Reply::DataIn((0..cdb[4]).collect(), GOOD),
                0x0A => Reply::DataOut(cdb[4] as usize),
                _ => Reply::Status(GOOD),
            }
        }
        fn data_out(&mut self, _cdb: &[u8], data: &[u8], _now: u64) -> u8 {
            self.got.lock().unwrap().extend_from_slice(data);
            GOOD
        }
        fn message(&mut self, m: u8) {
            self.msgs.lock().unwrap().push(m);
        }
    }

    struct Rig {
        c: Ncr5380,
        got: Arc<Mutex<Vec<u8>>>,
        msgs: Arc<Mutex<Vec<u8>>>,
    }

    /// A 5380 with the stub at ID 0.
    fn rig() -> Rig {
        let got = Arc::new(Mutex::new(Vec::new()));
        let msgs = Arc::new(Mutex::new(Vec::new()));
        let mut c = Ncr5380::new();
        c.attach(Box::new(Target::new(0, Stub { got: got.clone(), msgs: msgs.clone() }))).unwrap();
        Rig { c, got, msgs }
    }

    /// Select ID 0 from ID 7 without arbitration (SCSI-1 allows it), as
    /// [DS p12] describes: ID bits on the data bus, ASSERT DATA BUS + SEL
    /// (+ ATN), wait for BSY, drop SEL and the data bus.
    fn select(c: &mut Ncr5380, atn: bool) {
        c.write(0, 0x81);
        c.write(1, icr::DBUS | icr::SEL | if atn { icr::ATN } else { 0 });
        assert!(c.read(4) & cbs::BSY != 0, "target answered with BSY");
        c.write(1, if atn { icr::ATN } else { 0 });
    }

    /// One PIO handshake as an initiator [DS p24 §10.1]: wait REQ, check
    /// phase, (send: data on the bus) ACK, wait !REQ, drop ACK.
    fn pio_in(c: &mut Ncr5380, ph: Phase) -> u8 {
        assert!(c.read(4) & cbs::REQ != 0, "REQ");
        c.write(3, ph as u8);
        assert!(c.read(5) & bas::PHASE_MATCH != 0, "in {ph:?}");
        let v = c.read(0);
        c.write(1, icr::ACK);
        assert!(c.read(4) & cbs::REQ == 0);
        c.write(1, 0);
        v
    }

    fn pio_out(c: &mut Ncr5380, ph: Phase, v: u8, atn: bool) {
        assert!(c.read(4) & cbs::REQ != 0, "REQ");
        c.write(3, ph as u8);
        assert!(c.read(5) & bas::PHASE_MATCH != 0, "in {ph:?}");
        let a = if atn { icr::ATN } else { 0 };
        c.write(0, v);
        c.write(1, icr::DBUS | a);
        c.write(1, icr::DBUS | icr::ACK | a);
        assert!(c.read(4) & cbs::REQ == 0);
        c.write(1, a);
    }

    fn phase(c: &mut Ncr5380) -> Phase {
        Phase::from_bits(c.read(4) >> 2)
    }

    #[test]
    fn ncr5380_reset_leaves_every_register_clear_and_the_bus_free() {
        let mut c = Ncr5380::new();
        c.write(0, 0x55);
        c.write(1, icr::DBUS | icr::ATN);
        c.write(2, mode::PARITY_CHECK | mode::EOP_INT);
        c.write(3, 0x07);
        c.reset();
        // [DS p23 §9.1] "all internal logic and control registers are cleared".
        for r in [0, 1, 2, 3, 4, 6] {
            assert_eq!(c.read(r), 0, "reg {r}");
        }
        // [DS p16] PHASE MATCH is continuous: the idle bus's phase lines
        // (000) match the cleared TCR.
        assert_eq!(c.read(5), bas::PHASE_MATCH);
        assert!(!c.irq() && !c.drq());
    }

    #[test]
    fn ncr5380_initiator_command_reads_back_its_bits_and_drives_the_bus() {
        let mut c = Ncr5380::new();
        c.write(0, 0x5A);
        c.write(1, icr::ACK | icr::BSY | icr::SEL | icr::ATN | icr::DBUS);
        assert_eq!(c.read(1), 0x1F, "[DS p11] reading reflects bits 0-4");
        assert_eq!(c.read(4), cbs::BSY | cbs::SEL | cbs::DBP, "BSY, SEL; $5A has four ones: odd parity sets DBP");
        assert_eq!(c.read(0), 0x5A, "the output data is on the bus");
        assert_eq!(c.read(5) & (bas::ATN | bas::ACK), bas::ATN | bas::ACK);
        c.write(0, 0x5B);
        assert_eq!(c.read(4) & cbs::DBP, 0, "five ones: parity bit off");
        c.write(0, 0x03);
        assert_eq!(c.read(4) & cbs::DBP, cbs::DBP, "two ones: parity bit on");
        // [DS p11-12] write bits 6/5 are TEST MODE and DIFF ENBL; the read
        // bits there are AIP and LA, which only arbitration sets.
        c.write(1, icr::DIFF | icr::DBUS);
        assert_eq!(c.read(1), icr::DBUS);
        // TEST MODE disables every output driver.
        c.write(1, icr::TEST | icr::BSY | icr::DBUS);
        assert_eq!(c.read(4), 0, "nothing driven in test mode");
        assert_eq!(c.read(0), 0);
        c.write(1, 0);
        assert_eq!(c.read(4), 0);
    }

    #[test]
    fn ncr5380_data_bus_only_drives_when_the_phase_matches_and_io_is_false() {
        // [DS p12] ASSERT DATA BUS as initiator: outputs only when I/O is
        // false and the phase lines match the Target Command Register.
        let mut r = rig();
        let c = &mut r.c;
        select(c, false);
        assert_eq!(phase(c), Phase::Command);
        c.write(0, 0x12);
        c.write(3, Phase::DataOut as u8);
        c.write(1, icr::DBUS);
        assert_eq!(c.read(0), 0, "TCR says DATA OUT, bus is COMMAND: not driven");
        assert_eq!(c.read(5) & bas::PHASE_MATCH, 0);
        c.write(3, Phase::Command as u8);
        assert_eq!(c.read(5) & bas::PHASE_MATCH, bas::PHASE_MATCH);
        assert_eq!(c.read(0), 0x12);
    }

    #[test]
    fn ncr5380_mode_and_target_command_read_back() {
        let mut c = Ncr5380::new();
        c.write(2, mode::BLOCK_DMA | mode::PARITY_CHECK | mode::PARITY_INT | mode::EOP_INT | mode::MONITOR_BSY);
        assert_eq!(c.read(2), 0xBC);
        c.write(2, 0);
        c.write(3, 0x0F);
        assert_eq!(c.read(3), 0x0F, "[DS p14] REQ/MSG/CD/IO; bits 4-6 unused on the 5380");
        assert_eq!(c.read(4), 0, "not target mode: TCR drives nothing");
        // [DS p13] TARGETMODE lets C/D, I/O, MSG and REQ out, and keeps
        // ATN and ACK in.
        c.write(2, mode::TARGET);
        assert_eq!(c.read(4), cbs::REQ | cbs::MSG | cbs::CD | cbs::IO);
        c.write(1, icr::ATN | icr::ACK);
        assert_eq!(c.read(5) & (bas::ATN | bas::ACK), 0);
        c.write(2, 0);
        assert_eq!(c.read(5) & (bas::ATN | bas::ACK), bas::ATN | bas::ACK);
    }

    #[test]
    fn ncr5380_dma_mode_needs_bsy() {
        // [DS p14] "BSY must be active in order to set the DMA Mode bit."
        let mut c = Ncr5380::new();
        c.write(2, mode::DMA);
        assert_eq!(c.read(2) & mode::DMA, 0);
        c.write(1, icr::BSY);
        c.write(2, mode::DMA);
        assert_eq!(c.read(2) & mode::DMA, mode::DMA);
    }

    #[test]
    fn ncr5380_arbitration_asserts_bsy_and_the_id_then_selects() {
        let mut r = rig();
        let c = &mut r.c;
        c.write(0, 0x80);
        c.write(2, mode::ARBITRATE);
        // [DS p12] AIP: bus free seen, BSY and the Output Data on the bus.
        assert_eq!(c.read(1) & (icr::AIP | icr::LA), icr::AIP);
        assert_eq!(c.read(4) & cbs::BSY, cbs::BSY);
        assert_eq!(c.read(0), 0x80, "only our ID: we won");
        c.write(1, icr::SEL);
        assert_eq!(c.read(1) & icr::LA, 0, "nobody else raised SEL");
        c.write(1, icr::SEL | icr::BSY | icr::DBUS);
        c.write(0, 0x81);
        c.write(2, 0);
        assert_eq!(c.read(1) & icr::AIP, 0, "AIP follows ARBITRATE");
        c.write(1, icr::SEL | icr::DBUS);
        assert_eq!(c.read(4) & cbs::BSY, cbs::BSY, "the target holds BSY");
        c.write(1, 0);
        assert_eq!(phase(c), Phase::Command);
        assert_eq!(c.read(4) & cbs::REQ, cbs::REQ);
    }

    #[test]
    fn ncr5380_arbitration_waits_for_bus_free() {
        let mut r = rig();
        let c = &mut r.c;
        select(c, false); // the target holds BSY
        c.write(0, 0x80);
        c.write(2, mode::ARBITRATE);
        assert_eq!(c.read(1) & icr::AIP, 0, "[DS p13] waits for a bus free condition");
    }

    #[test]
    fn ncr5380_pio_command_data_in_status_message() {
        let mut r = rig();
        let c = &mut r.c;
        select(c, false);
        for b in [0x08, 0, 0, 0, 5, 0] {
            pio_out(c, Phase::Command, b, false);
        }
        let got: Vec<u8> = (0..5).map(|_| pio_in(c, Phase::DataIn)).collect();
        assert_eq!(got, [0, 1, 2, 3, 4]);
        assert_eq!(pio_in(c, Phase::Status), GOOD);
        assert_eq!(pio_in(c, Phase::MsgIn), 0x00, "COMMAND COMPLETE");
        assert_eq!(c.read(4) & cbs::BSY, 0, "bus free");
    }

    #[test]
    fn ncr5380_selection_with_atn_takes_a_message_out_first() {
        let mut r = rig();
        let c = &mut r.c;
        select(c, true);
        assert_eq!(phase(c), Phase::MsgOut);
        // [SCSI] the initiator drops ATN before ACKing the last message byte.
        pio_out(c, Phase::MsgOut, 0x80, false); // IDENTIFY, LUN 0
        assert_eq!(*r.msgs.lock().unwrap(), [0x80]);
        assert_eq!(phase(c), Phase::Command);
    }

    /// Start a command whose data phase follows, by PIO.
    fn command(c: &mut Ncr5380, cdb: [u8; 6]) {
        select(c, false);
        for b in cdb {
            pio_out(c, Phase::Command, b, false);
        }
    }

    #[test]
    fn ncr5380_dma_initiator_receive_raises_drq_per_byte_and_dack_clears_it() {
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x08, 0, 0, 0, 4, 0]);
        c.write(3, Phase::DataIn as u8);
        c.write(2, mode::DMA);
        assert!(!c.drq(), "[DS p6] DRQ only once a DMA is started");
        c.write(7, 0);
        let mut got = Vec::new();
        for _ in 0..4 {
            // [DS p11] REQ latched the byte into Input Data; DRQ says so.
            assert!(c.drq());
            assert_eq!(c.read(5) & bas::DRQ, bas::DRQ);
            got.push(c.dack_read(false));
        }
        assert_eq!(got, [0, 1, 2, 3]);
        // The target went to STATUS: REQ in a phase that doesn't match.
        assert!(!c.drq(), "no DRQ on a mismatched phase");
        assert_eq!(phase(c), Phase::Status);
        // [DS p22 §8.5] REQ false->true with a phase mismatch in DMA mode: IRQ.
        assert!(c.irq());
        assert_eq!(c.read(5) & (bas::IRQ | bas::PHASE_MATCH), bas::IRQ);
        c.read(7);
        assert!(!c.irq(), "[DS p17] reading port 7 resets the interrupt");
        c.write(2, 0);
        assert_eq!(pio_in(c, Phase::Status), GOOD);
        assert_eq!(pio_in(c, Phase::MsgIn), 0);
    }

    #[test]
    fn ncr5380_dack_without_drq_moves_nothing() {
        // Mailbox #6: a DACK cycle with DRQ low moves no byte and advances
        // nothing. [DS p24] "DACK should not be allowed to cycle unless a
        // transfer is taking place"; what the chip does then isn't stated.
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x08, 0, 0, 0, 2, 0]);
        c.write(3, Phase::DataIn as u8);
        c.write(2, mode::DMA);
        c.dack_read(false); // no DMA started yet: no DRQ
        c.write(7, 0);
        assert_eq!(c.dack_read(false), 0);
        assert_eq!(c.dack_read(false), 1, "the stray cycle took nothing");
    }

    #[test]
    fn ncr5380_dma_send_holds_ack_on_the_last_byte_until_dma_mode_drops() {
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x0A, 0, 0, 0, 3, 0]);
        assert_eq!(phase(c), Phase::DataOut);
        c.write(3, Phase::DataOut as u8);
        c.write(1, icr::DBUS); // [DS p13] ASSERT DATA BUS for all DMA sends
        c.write(2, mode::DMA);
        c.write(5, 0);
        for v in [0xA1, 0xB2, 0xC3] {
            assert!(c.drq(), "[DS p24] DRQ: ready for a byte");
            c.dack_write(v, false);
        }
        // [DS p25 §10.5.2] "the NCR 5380 requires DACK to cycle before ACK
        // goes inactive": the last byte's ACK is still up, so the target
        // can't leave DATA OUT yet.
        assert_eq!(c.read(5) & bas::ACK, bas::ACK);
        assert_eq!(phase(c), Phase::DataOut);
        // Resetting DMA MODE halts the DMA [DS p25 §10.5.3] and releases ACK.
        c.write(2, 0);
        assert_eq!(c.read(5) & bas::ACK, 0);
        assert_eq!(*r.got.lock().unwrap(), [0xA1, 0xB2, 0xC3]);
        assert_eq!(phase(c), Phase::Status);
        c.write(1, 0);
        assert_eq!(pio_in(c, Phase::Status), GOOD);
    }

    #[test]
    fn ncr5380_eop_ends_the_dma_and_dma_mode_reset_clears_end_of_dma() {
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x08, 0, 0, 0, 4, 0]);
        c.write(3, Phase::DataIn as u8);
        c.write(2, mode::DMA | mode::EOP_INT);
        c.write(7, 0);
        c.dack_read(false);
        assert!(!c.irq());
        // [DS p20 §8.2] EOP with DACK and IOR: END OF DMA, and the
        // interrupt if enabled. [DS p6] no more bytes are requested.
        assert_eq!(c.dack_read(true), 1);
        assert_eq!(c.read(5) & bas::END_DMA, bas::END_DMA);
        assert!(c.irq());
        assert!(!c.drq(), "the target's next REQ isn't requested");
        assert_eq!(c.read(4) & cbs::REQ, cbs::REQ, "though it is asking");
        // [DS p15] END OF DMA "is reset when the DMA MODE bit is reset".
        c.write(2, 0);
        assert_eq!(c.read(5) & bas::END_DMA, 0);
        assert_eq!(pio_in(c, Phase::DataIn), 2, "the rest by PIO");
    }

    #[test]
    fn ncr5380_dma_mode_reset_clears_drq() {
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x08, 0, 0, 0, 4, 0]);
        c.write(3, Phase::DataIn as u8);
        c.write(2, mode::DMA);
        c.write(7, 0);
        assert!(c.drq());
        c.write(2, 0);
        assert!(!c.drq(), "[DS p15] resetting DMA MODE clears DRQ");
        assert_eq!(c.read(6), 0, "[DS p25] the latched byte stays in Input Data");
    }

    #[test]
    fn ncr5380_loss_of_bsy_with_monitor_busy_interrupts() {
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x00, 0, 0, 0, 0, 0]);
        c.write(3, Phase::Status as u8);
        c.write(2, mode::MONITOR_BSY);
        assert_eq!(pio_in(c, Phase::Status), GOOD);
        assert!(!c.irq());
        // MESSAGE IN by hand, with ATN up: when ACK drops the target
        // releases BSY.
        assert_eq!(c.read(4) & cbs::REQ, cbs::REQ);
        c.write(3, Phase::MsgIn as u8);
        c.write(1, icr::ACK | icr::ATN);
        c.write(1, icr::ATN);
        assert!(c.irq());
        assert_eq!(c.read(5) & (bas::BUSY_ERR | bas::IRQ), bas::BUSY_ERR | bas::IRQ);
        assert_eq!(c.read(1) & 0x3F, 0);
        assert_eq!(c.read(4), 0);
        c.write(2, 0);
        c.read(7);
        assert_eq!(c.read(5) & (bas::BUSY_ERR | bas::IRQ), 0);
        assert!(!c.irq());
    }

    #[test]
    fn ncr5380_busy_loss_drops_dma_mode() {
        // [DS p16] "An unexpected loss of BSY will ... reset the DMA MODE bit".
        let mut r = rig();
        let c = &mut r.c;
        command(c, [0x00, 0, 0, 0, 0, 0]);
        c.write(2, mode::DMA | mode::MONITOR_BSY);
        assert_eq!(c.read(2) & mode::DMA, mode::DMA);
        pio_in(c, Phase::Status);
        pio_in(c, Phase::MsgIn);
        assert_eq!(c.read(2) & mode::DMA, 0);
    }

    #[test]
    fn ncr5380_assert_rst_resets_the_chip_and_the_targets() {
        let mut r = rig();
        let c = &mut r.c;
        select(c, false);
        c.write(2, mode::PARITY_CHECK);
        c.write(1, icr::RST);
        // [DS p23 §9.3] RST on the bus, IRQ, and everything cleared but
        // the interrupt latch and ASSERT RST.
        assert_eq!(c.read(4) & cbs::RST, cbs::RST);
        assert_eq!(c.read(4) & cbs::BSY, 0, "the target let go");
        assert!(c.irq());
        assert_eq!(c.read(1), icr::RST);
        assert_eq!(c.read(2), 0);
        c.write(1, 0);
        assert_eq!(c.read(4), 0);
        assert!(c.irq(), "until port 7 is read");
        c.read(7);
        assert!(!c.irq());
        select(c, false);
        assert_eq!(phase(c), Phase::Command, "the target starts afresh");
    }

    #[test]
    fn ncr5380_hardware_reset_clears_the_interrupt_too() {
        let mut c = Ncr5380::new();
        c.write(1, icr::RST);
        assert!(c.irq());
        c.reset();
        assert!(!c.irq(), "[DS p19] or by an external chip reset");
        assert_eq!(c.read(1), 0, "[DS p6] RESET clears all registers");
    }

    #[test]
    fn ncr5380_select_enable_interrupts_on_its_id() {
        // [DS p19 §8.1] SEL true, BSY false, a Select Enable bit on the data bus.
        let mut c = Ncr5380::new();
        c.write(4, 0x40);
        c.write(0, 0x01);
        c.write(1, icr::DBUS | icr::SEL);
        assert!(!c.irq(), "ID 0 isn't enabled");
        c.write(1, 0);
        c.write(0, 0x41);
        c.write(1, icr::DBUS | icr::SEL);
        assert!(c.irq());
        c.read(7);
        c.write(4, 0);
        c.write(1, 0);
        c.write(1, icr::DBUS | icr::SEL);
        assert!(!c.irq(), "all zeros disables it");
    }

    #[test]
    fn ncr5380_targets_are_keyed_by_a_stable_id() {
        // Mailbox #15.
        let stub = || Stub { got: Default::default(), msgs: Default::default() };
        let mut c = Ncr5380::new();
        for id in [0, 2, 5] {
            c.attach(Box::new(Target::new(id, stub()))).unwrap();
        }
        assert!(c.attach(Box::new(Target::new(2, stub()))).is_err(), "a duplicate ID");
        assert!(c.attach(Box::new(Target::new(8, stub()))).is_err());
        assert_eq!(c.detach(2).unwrap().id(), 2);
        assert_eq!(c.ids(), [0, 5]);
        assert!(c.detach(2).is_err());
        c.attach(Box::new(Target::new(2, stub()))).unwrap();
        assert_eq!(c.ids(), [0, 2, 5]);
        for id in [0, 2, 5] {
            assert_eq!(c.target_mut(id).unwrap().id(), id);
        }
        assert!(c.target_mut(3).is_none());
        // Mid-transfer: the target holds BSY, so it stays.
        c.write(0, 0x80 | 0x20);
        c.write(1, icr::DBUS | icr::SEL);
        c.write(1, 0);
        assert_eq!(c.read(4) & cbs::BSY, cbs::BSY);
        assert!(c.detach(5).err().unwrap().contains("busy"));
        assert!(c.detach(0).is_ok(), "an idle target can go");
    }
}

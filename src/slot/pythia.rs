//! Pythia: an inference + agent card (docs/inquiry/ai-card.md).
//!
//! Registers at $C080+n*16 (n = slot), per §2 of the inquiry:
//!
//! | reg | read | write |
//! |---|---|---|
//! | 0 STATUS  | b7 event pending · b6 response ready · b5 busy · b4 proposal waiting · b3 error · b2 link up · b1 DMA live · b0 killed | — |
//! | 1 CONTROL | current value | b7 IRQ enable (0 at reset) · b6 soft reset · b0 ack (clear all CAUSE) |
//! | 2 DOORBELL | last opcode | opcode |
//! | 3 PAGE    | page | 2K mailbox page at $C800-$CFFE |
//! | 4 CAUSE   | cause bits | write-1-to-clear (reg 5 reserved, reads 0) |
//! | 6 SEQ     | low byte of the last response's seq | — |
//! | F ID      | 'P', then version, alternating | — |
//!
//! /IRQ = CONTROL.b7 and any CAUSE bit. STATUS.b7 shows a pending event
//! whether or not IRQs are enabled, so a polled driver works too.

use crate::slot::SlotCard;

pub const VERSION: u8 = 1;
pub const MAILBOX: usize = 16 * 1024;
pub const PAGE: usize = 0x800;

pub mod reg {
    pub const STATUS: u8 = 0;
    pub const CONTROL: u8 = 1;
    pub const DOORBELL: u8 = 2;
    pub const PAGE: u8 = 3;
    pub const CAUSE: u8 = 4;
    pub const SEQ: u8 = 6;
    pub const ID: u8 = 0xF;
}

pub mod status {
    pub const PENDING: u8 = 0x80;
    pub const RESPONSE: u8 = 0x40;
    pub const BUSY: u8 = 0x20;
    pub const PROPOSAL: u8 = 0x10;
    pub const ERROR: u8 = 0x08;
    pub const LINK: u8 = 0x04;
    pub const DMA_LIVE: u8 = 0x02;
    pub const KILLED: u8 = 0x01;
}

pub mod control {
    pub const IRQ_ENABLE: u8 = 0x80;
    pub const SOFT_RESET: u8 = 0x40;
    pub const ACK: u8 = 0x01;
}

/// CAUSE bits: why the card wants attention.
pub mod cause {
    pub const RESPONSE: u8 = 0x01;
    pub const PROPOSAL: u8 = 0x02;
    pub const ERROR: u8 = 0x04;
    pub const LINK: u8 = 0x08;
}

pub struct Pythia {
    rom: Vec<u8>,
    mailbox: Vec<u8>,
    control: u8,
    cause: u8,
    page: u8,
    doorbell: u8,
    seq: u16,
    id_phase: bool,
    link: bool,
}

/// Slot ROM. Deliberately not a ProDOS block device ($Cn01/$03/$05 are not
/// $20/$00/$03), so the boot scan skips the card. An entry table at $Cn10
/// gives page offsets of identify, init (IRQs off, soft reset) and poll
/// (A = STATUS), each returning carry clear.
fn slot_rom(slot: u8) -> Vec<u8> {
    let src = format!(r#"
        .org ${base:04X}
        sec             ; $Cn00: PR#n / IN#n land here and go straight back
        rts             ; $Cn01 = $60, never the $20 of a block device
        .byte 0, 0, 0, 0
        .org ${base:04X}+8
        .byte "PYTHIA", 0, {ver}
        .org ${base:04X}+$10
        .byte <identify, <init, <poll
identify:
        lda #'P'
        clc
        rts
init:
        lda #$40
        sta ${dev:04X}+1
        clc
        rts
poll:
        lda ${dev:04X}
        clc
        rts
    "#, base = 0xC000 + 0x100 * slot as u32, dev = 0xC080 + 16 * slot as u32, ver = VERSION);
    crate::asm::assemble(&src, 0xC000 + 0x100 * slot as u32, 0x100, 0)
        .unwrap_or_else(|e| panic!("Pythia slot ROM: {e:?}"))
        .bytes
}

impl Pythia {
    pub fn new(slot: u8) -> Self {
        assert!((1..=7).contains(&slot), "slot 1-7");
        Pythia {
            rom: slot_rom(slot),
            mailbox: vec![0; MAILBOX],
            control: 0,
            cause: 0,
            page: 0,
            doorbell: 0,
            seq: 0,
            id_phase: false,
            link: true,
        }
    }

    fn status(&self) -> u8 {
        let mut s = 0;
        if self.cause != 0 { s |= status::PENDING; }
        if self.cause & cause::RESPONSE != 0 { s |= status::RESPONSE; }
        if self.cause & cause::PROPOSAL != 0 { s |= status::PROPOSAL; }
        if self.cause & cause::ERROR != 0 { s |= status::ERROR; }
        if self.link { s |= status::LINK; }
        s
    }

    fn soft_reset(&mut self) {
        self.control = 0;
        self.page = 0;
        self.doorbell = 0;
        self.id_phase = false;
        // The host link comes up with the card: that's an event a driver
        // will want to hear about, so it is pending from the start.
        self.cause = if self.link { cause::LINK } else { 0 };
    }
}

impl SlotCard for Pythia {
    fn devsel(&mut self, r: u8, write: Option<u8>, _now: u64) -> u8 {
        if r != reg::ID { self.id_phase = false; }
        match (r, write) {
            (reg::STATUS, None) => self.status(),
            (reg::CONTROL, None) => self.control,
            (reg::CONTROL, Some(v)) => {
                if v & control::SOFT_RESET != 0 { self.soft_reset(); }
                if v & control::ACK != 0 { self.cause = 0; }
                self.control = v & control::IRQ_ENABLE;
                0
            }
            (reg::DOORBELL, None) => self.doorbell,
            (reg::DOORBELL, Some(v)) => { self.doorbell = v; 0 }
            (reg::PAGE, None) => self.page,
            (reg::PAGE, Some(v)) => { self.page = v & 7; 0 }
            (reg::CAUSE, None) => self.cause,
            (reg::CAUSE, Some(v)) => { self.cause &= !v; 0 }
            (reg::SEQ, None) => self.seq as u8,
            (reg::ID, None) => {
                self.id_phase = !self.id_phase;
                if self.id_phase { b'P' } else { VERSION }
            }
            _ => 0,
        }
    }

    fn iosel(&mut self, off: u8, _write: Option<u8>, _now: u64) -> u8 {
        self.rom[off as usize]
    }

    fn iostrobe(&mut self, off: u16, write: Option<u8>, _now: u64) -> u8 {
        if off >= 0x7FF { return 0; } // $CFFF: the release strobe, not mailbox
        let i = self.page as usize * PAGE + off as usize;
        if let Some(v) = write { self.mailbox[i] = v; }
        self.mailbox[i]
    }

    fn irq(&self) -> bool {
        self.control & control::IRQ_ENABLE != 0 && self.cause != 0
    }

    fn reset(&mut self) {
        self.soft_reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::system::System;

    fn sys() -> System {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::new(4)));
        s.write(0x00_C02D, 0x10);
        s
    }

    #[test]
    fn slot_rom_identifies_and_is_not_bootable() {
        let mut s = sys();
        let rom: Vec<u8> = (0..0x100).map(|i| s.read(0x00_C400 + i)).collect();
        let block_device = rom[1] == 0x20 && rom[3] == 0x00 && rom[5] == 0x03;
        assert!(!block_device, "ProDOS boot signature");
        assert_eq!(&rom[8..14], b"PYTHIA");
        assert_eq!(rom[15], VERSION);
    }

    #[test]
    fn id_register_reads_p_then_version() {
        let mut s = sys();
        assert_eq!(s.read(0x00_C0CF), b'P');
        assert_eq!(s.read(0x00_C0CF), VERSION);
        assert_eq!(s.read(0x00_C0CF), b'P');
    }

    #[test]
    fn irq_enable_is_zero_after_reset_even_with_an_event_pending() {
        let mut s = sys();
        assert_eq!(s.read(0x00_C0C0) & status::PENDING, status::PENDING, "link-up event");
        assert_eq!(s.read(0x00_C0C1) & control::IRQ_ENABLE, 0);
        assert!(!s.irq_line(), "card must not pull /IRQ before a driver enables it");
        s.write(0x00_C0C1, control::IRQ_ENABLE);
        assert!(s.irq_line());
        s.write(0x00_C0C4, cause::LINK);
        assert!(!s.irq_line(), "write-1-to-clear");
        s.write(0x00_C0C1, control::IRQ_ENABLE | control::SOFT_RESET);
        s.reset();
        assert!(!s.irq_line(), "/RST clears the enable");
    }

    #[test]
    fn page_register_maps_mailbox_into_c800() {
        let mut s = sys();
        s.read(0x00_C400);
        s.write(0x00_C0C3, 2);
        s.write(0x00_C800, 0xAB);
        s.write(0x00_C0C3, 0);
        assert_eq!(s.read(0x00_C800), 0x00);
        s.write(0x00_C0C3, 2);
        assert_eq!(s.read(0x00_C800), 0xAB);
    }
}

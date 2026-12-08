//! The slot bus: seven peripheral slots on the Mega II side.
//!
//! [SCH] sheet 6: SLOTMAKER (UE11) decodes the Mega II's S0-S5 into /DEV1-7,
//! /IOSEL1-7, /IOSTRB and the per-slot internal-vs-card selects; sheets 2/6:
//! slot cycles run on the Mega II's 1 MHz clocks, so every card access is
//! charged as a slow cycle.
//!
//! NOT-FROM-SCHEMATIC [GK, verify against ROM]: `$C02D` bit *n* = 1 hands
//! slot *n*'s $C0n0, $Cn00 and $C800 spaces to the card; 0 keeps the
//! built-in port. INTCXROM ($C007) forces internal ROM for $C100-$CFFF.
//! The $C800 window follows the Apple II convention: it belongs to whichever
//! slot's $Cn00 page was touched last, and an access to $CFFF releases it.

pub mod pythia;
pub mod scsi;

/// A driven program as the machine shows it, once a frame while a card holds
/// one open (`Slot::wants_live`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveStatus {
    /// A driven program is running (`rom::PY_INEXEC` is 2).
    pub running: bool,
    /// It's waiting in input().
    pub in_input: bool,
    /// The type-ahead queue holds a key nothing has read yet.
    pub key_unread: bool,
}

/// A peripheral card. Each access method is one bus cycle of the matching
/// select line; `write` is `Some(v)` on a write cycle, and the returned byte
/// is what the card drives onto the data bus on a read cycle.
pub trait SlotCard {
    /// /DEVSEL: $C080+n*16 .. +15. `reg` is 0-15.
    fn devsel(&mut self, reg: u8, write: Option<u8>, now: u64) -> u8;
    /// /IOSEL: $Cn00-$CnFF. `off` is the low byte.
    fn iosel(&mut self, off: u8, write: Option<u8>, now: u64) -> u8;
    /// /IOSTROBE: $C800-$CFFF while this card owns the window. `off` is 0-$7FF.
    fn iostrobe(&mut self, off: u16, write: Option<u8>, now: u64) -> u8;
    /// /IRQ (open collector, wire-OR).
    fn irq(&self) -> bool {
        false
    }
    /// /DMA: one bus cycle the card wants as master, taken between CPU
    /// instructions. Write-only for now.
    fn dma(&mut self) -> Option<DmaRequest> {
        None
    }
    /// True only when the card needs this frame (its agent/GENERATE is
    /// looking). System skips the copy otherwise, so an idle card is free.
    fn wants_frame(&self) -> bool { false }
    /// Vision tap: a finished frame of the display output (the same pixels
    /// as `System::fb`, 0x00RRGGBB, `w` x `h`), delivered only when
    /// `wants_frame` is true. Passive, like a grabber on the RGB port.
    fn video_frame(&mut self, _px: &[u32], _w: usize, _h: usize) {}
    /// What the display is showing (bits of `vmode`), sent with each frame.
    fn video_mode(&mut self, _mode: u8) {}
    /// Called as emulated time advances (once per scanline).
    fn tick(&mut self, _now: u64) {}
    /// A physical control on the card the host/UI can throw (the DMA switch).
    /// Not reachable from the bus; no register maps to it.
    fn set_dma_switch(&mut self, _on: bool) {}
    /// The host asks the guest to start the card's driver (Pythia's ATTACH
    /// register; Palimpsest's prompt takes it: mailbox #54). Like the
    /// switch, not reachable from the bus.
    fn request_attach(&mut self) {}
    /// The host resumes a conversation's session (Pythia): the card is busy
    /// with it again, as from AGENT, until its next last TOKENS. Not
    /// reachable from the bus.
    fn resume_turn(&mut self) {}
    /// Once a frame: whether any drive motor runs (a load or a save that
    /// no screen shows). Not bus-visible. NOT-FROM-SCHEMATIC: an emulator
    /// signal, read by the host from the IWM; nothing on the slot bus
    /// carries it, so a physical card has no such input.
    /// Wants each drive's catalog (an agent about to observe).
    fn wants_catalog(&self) -> bool { false }
    /// What each drive holds, a line a drive with a disk (`prodos::catalog`).
    fn disk_catalog(&mut self, _text: &str) {}
    /// Wants a text picture of the super hi-res screen (an agent's look).
    /// NOT-FROM-SCHEMATIC: an emulator tap, as the catalog's.
    fn wants_picture(&self) -> bool { false }
    /// The picture (`slot::pythia::picture`), or "" when super hi-res is off.
    fn screen_picture(&mut self, _text: &str) {}
    /// Wants the text screen (an agent's look at a program it's driving).
    /// NOT-FROM-SCHEMATIC: an emulator tap, as the rest.
    fn wants_text(&self) -> bool { false }
    /// The text screen's 24 lines (`System::text_screen`), newline-separated.
    fn screen_text(&mut self, _text: &str) {}
    /// Holds a driven program open across the agent's turns: its clock is
    /// kept at 0 while this is true, and `next_key` and `live_status` are
    /// called once a frame. NOT-FROM-SCHEMATIC: an emulator tap, so that
    /// keys reach a program while the guest's driver can't answer.
    fn wants_live(&self) -> bool { false }
    /// The agent's next key, asked only while a driven program runs and the
    /// type-ahead queue is empty.
    fn next_key(&mut self) -> Option<u8> { None }
    fn live_status(&mut self, _status: &LiveStatus) {}
    /// Wants the agent's code in flight stopped now, by the ROM's own
    /// exec timeout (Pythia's run). NOT-FROM-SCHEMATIC: an emulator tap.
    fn wants_stop(&self) -> bool { false }
    /// Whether there was code to stop.
    fn code_stopped(&mut self, _running: bool) {}
    fn drive_busy(&mut self, _on: bool) {}
    /// /RST.
    fn reset(&mut self) {}
    /// The card pulls /RES low (a slot's /RES is bidirectional on the IIgs
    /// bus): the machine resets as from Ctrl-Reset. Pythia does after a KILL
    /// nobody acknowledged. NOT-FROM-SCHEMATIC: the emulator samples it once
    /// per frame.
    fn reset_line(&self) -> bool {
        false
    }
    /// One-line internal state for debugging tools (not bus-visible).
    fn debug_state(&self) -> String {
        String::new()
    }
    /// The card itself, for host code that knows its type (downcast). Not
    /// bus-visible; a card opts in.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
    /// The same, mutable (attach, detach and save a SCSI card's disks).
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

pub type Card = Box<dyn SlotCard + Send>;

/// One DMA write cycle. The card drives A0-A15 and D0-D7; the bank is
/// System's DMA bank register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DmaRequest {
    pub addr: u16,
    pub data: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::system::{System, TICKS_SLOW};

    /// A plain card: ROM page of `0x40 ^ off`, 2K of $C800 RAM, devsel reg 0
    /// reads the reset count, a write to reg 1 sets /IRQ to bit 0.
    #[derive(Default)]
    struct Plain {
        ram: Vec<u8>,
        resets: u8,
        irq: bool,
    }

    impl SlotCard for Plain {
        fn devsel(&mut self, reg: u8, write: Option<u8>, _now: u64) -> u8 {
            match (reg, write) {
                (1, Some(v)) => { self.irq = v & 1 != 0; 0 }
                (0, None) => self.resets,
                _ => 0x5A,
            }
        }
        fn iosel(&mut self, off: u8, _write: Option<u8>, _now: u64) -> u8 {
            0x40 ^ off
        }
        fn iostrobe(&mut self, off: u16, write: Option<u8>, _now: u64) -> u8 {
            if self.ram.is_empty() { self.ram = vec![0; 0x800]; }
            if let Some(v) = write { self.ram[off as usize] = v; }
            self.ram[off as usize]
        }
        fn irq(&self) -> bool {
            self.irq
        }
        fn reset(&mut self) {
            self.resets += 1;
            self.irq = false;
        }
    }

    /// Internal ROM filled with $EE so card bytes are distinguishable.
    fn sys() -> System {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Plain::default())).unwrap();
        s
    }

    #[test]
    fn c02d_bit_selects_card_rom_page() {
        let mut s = sys();
        s.write(0x00_C02D, 0x00);
        assert_eq!(s.read(0x00_C400), 0xEE, "bit 4 clear: internal ROM");
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C400), 0x40, "bit 4 set: card ROM");
        assert_eq!(s.read(0xE0_C405), 0x45, "bank E0 sees the slots too");
        assert_eq!(s.read(0x00_C500), 0xEE, "empty slot 5 stays internal");
    }

    #[test]
    fn intcxrom_overrides_slot_select() {
        let mut s = sys();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C007, 0);
        assert_eq!(s.read(0x00_C400), 0xEE);
        s.write(0x00_C006, 0);
        assert_eq!(s.read(0x00_C400), 0x40);
    }

    #[test]
    fn c800_window_selected_by_cn00_and_released_by_cfff() {
        let mut s = sys();
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C800), 0xEE, "no owner yet");
        s.write(0x00_C800, 0x77);
        s.read(0x00_C4FF);
        s.write(0x00_C800, 0x99);
        assert_eq!(s.read(0x00_C800), 0x99, "card RAM after $C4xx access");
        assert_eq!(s.read(0x00_CFFE), 0x00);
        s.read(0x00_CFFF);
        assert_eq!(s.read(0x00_C800), 0xEE, "$CFFF released the window");
        s.read(0x00_C400);
        assert_eq!(s.read(0x00_C800), 0x99, "reselected; the earlier write went nowhere");
        s.read(0x00_C300);
        assert_eq!(s.read(0x00_C800), 0xEE, "touching another slot's page moves the window");
        s.read(0x00_C400);
        s.write(0x00_CFFF, 0);
        assert_eq!(s.read(0x00_C800), 0xEE, "a write to $CFFF releases it too");
        s.write(0x00_C02D, 0x00);
        s.read(0x00_C400);
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C800), 0xEE, "deselected $C4xx access doesn't arm the card");
        s.write(0x00_C006 + 1, 0);
        s.read(0x00_C400);
        s.write(0x00_C006, 0);
        assert_eq!(s.read(0x00_C800), 0xEE, "INTCXROM $C4xx access doesn't arm the card");
    }

    #[test]
    fn c800_window_outlives_a_c02d_change() {
        // The Apple SCSI card's ROM (341-0437-A bank 12 FN_8C) runs from
        // $CF62-$CF9D, writes $54 to $C02D (slot 4's bit set here, but
        // the card's own bit clear) and reads it back, then restores it.
        // It works on a real IIgs, so the window belongs to the card whose
        // $Cn00 was touched until $CFFF or another $Cn00, whatever $C02D
        // says meanwhile.
        let mut s = sys();
        s.write(0x00_C02D, 0x10);
        s.read(0x00_C400);
        s.write(0x00_C800, 0x42);
        s.write(0x00_C02D, 0x00);
        assert_eq!(s.read(0x00_C800), 0x42, "still the card's");
        assert_eq!(s.read(0x00_C400), 0xEE, "its $Cn00 page is internal now");
        assert_eq!(s.read(0x00_C800), 0xEE, "and that access took the window");
        s.write(0x00_C02D, 0x10);
        s.read(0x00_C400);
        s.write(0x00_C006 + 1, 0);
        assert_eq!(s.read(0x00_C800), 0xEE, "INTCXROM still wins");
    }

    #[test]
    fn a_taken_slot_is_refused_not_replaced() {
        // Mailbox #5: one seam refuses a conflict for every front end.
        let mut s = sys();
        let e = s.insert_card(4, Box::new(Plain::default())).unwrap_err();
        assert!(e.contains("slot 4"), "{e}");
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C0C0), 1, "the first card is still there (one reset)");
        assert!(s.insert_card(5, Box::new(Plain::default())).is_ok());
        assert!(s.remove_card(4).is_some(), "a swap is a remove, then an insert");
        assert!(s.insert_card(4, Box::new(Plain::default())).is_ok());
        assert!(s.remove_card(6).is_none());
        assert!(s.insert_card(0, Box::new(Plain::default())).is_err(), "slots are 1-7");
    }

    #[test]
    fn devsel_routes_c0c0_when_selected() {
        let mut s = sys();
        assert_eq!(s.read(0x00_C0C2), 0, "deselected: card not addressed");
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C0C2), 0x5A);
        assert_eq!(s.read(0x00_C0D2), 0, "slot 5 empty");
    }

    #[test]
    fn card_accesses_are_slow_cycles() {
        let mut s = sys();
        s.write(0x00_C02D, 0x10);
        let t = s.ticks;
        s.read(0x00_C400);
        assert!(s.ticks - t >= TICKS_SLOW, "{}", s.ticks - t);
    }

    #[test]
    fn card_irq_is_ored_into_the_line_and_reset_reaches_cards() {
        let mut s = sys();
        s.write(0x00_C02D, 0x10);
        assert!(!s.irq_line());
        s.write(0x00_C0C1, 1);
        assert!(s.irq_line());
        // /IRQ is wired to the slot whatever $C02D says.
        s.write(0x00_C02D, 0x00);
        assert!(s.irq_line());
        s.reset();
        assert!(!s.irq_line());
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C0C0), 2, "reset at insert and once more");
    }

    #[test]
    fn idle_system_without_cards_decodes_as_before() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.write(0x00_C02D, 0xFF);
        assert_eq!(s.read(0x00_C400), 0xEE);
        assert_eq!(s.read(0x00_C800), 0xEE);
    }
}

/// Display-mode bits sent with each vision frame (`SlotCard::video_mode`).
pub mod vmode {
    pub const TEXT: u8 = 0x01;
    pub const MIXED: u8 = 0x02;
    pub const COL80: u8 = 0x04;
    pub const PAGE2: u8 = 0x08;
    pub const SHR: u8 = 0x10;
    pub const DHIRES: u8 = 0x20;
    pub const HIRES: u8 = 0x40;
}

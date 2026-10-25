//! Address decode for the FPI (fast side) and Mega II (slow side).
//!
//! From the schematic: banks $00-$01 are the FPI's 128 KB of fast DRAM,
//! banks $E0-$E1 are the Mega II's 128 KB, the 128 KB ROM is selected by
//! LROMSEL with ROMOE/A16 as A16 (banks $FE-$FF), and J29 extends fast RAM.
//!
//! NOT-FROM-SCHEMATIC: the aux-memory switches, language card, I/O window and
//! shadowing rules below are the documented IIgs behaviour of the FPI/Mega II.

pub const BANK: usize = 0x1_0000;

/// Where one CPU access lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Fast(u32),
    Slow(u32),
    Rom(u32),
    Io(u16),
    /// A card's $Cn00 page or (while it owns the window) $C800-$CFFF:
    /// (slot, full address).
    Slot(u8, u16),
    /// Write that goes nowhere (ROM, write-protected LC, missing RAM).
    None,
}

/// Soft-switch state the decoder depends on.
#[derive(Clone, Debug, Default)]
pub struct MapState {
    pub ramrd: bool,
    pub ramwrt: bool,
    pub altzp: bool,
    pub store80: bool,
    pub page2: bool,
    pub hires: bool,
    pub intcxrom: bool,
    pub slotc3rom: bool,
    /// Language card: read RAM instead of ROM at $D000-$FFFF.
    pub lc_read_ram: bool,
    pub lc_write: bool,
    pub lc_prewrite: bool,
    /// true = LC bank 2 at $D000 (the power-up default).
    pub lc_bank2: bool,
    /// $C035 SHADOW register.
    pub shadow: u8,
    /// $C036 bit 4: shadow every RAM bank, not just $00/$01.
    pub shadow_all: bool,
}

pub struct Memory {
    pub fast: Vec<u8>,
    pub slow: Vec<u8>,
    pub rom: Vec<u8>,
    /// First ROM bank ($FE for 128 KB, $FC for 256 KB).
    pub rom_base: u8,
    pub map: MapState,
    /// $C02D SLTROMSEL: bit n set = slot n's card instead of the built-in port.
    pub slotromsel: u8,
    /// Bit n set = a card is plugged into slot n.
    pub slot_cards: u8,
    /// Slot whose card owns $C800-$CFFF (None: internal ROM).
    pub c8_owner: Option<u8>,
}

impl Memory {
    /// `fast_banks` includes the two on-board banks.
    pub fn new(fast_banks: usize, rom: Vec<u8>) -> Self {
        assert!(rom.len() % BANK == 0 && !rom.is_empty(), "ROM must be whole 64K banks");
        let rom_base = (0x100 - rom.len() / BANK) as u8;
        Memory {
            fast: vec![0; fast_banks.clamp(2, 128) * BANK],
            slow: vec![0; 2 * BANK],
            rom,
            rom_base,
            map: MapState { lc_bank2: true, ..Default::default() },
            slotromsel: 0,
            slot_cards: 0,
            c8_owner: None,
        }
    }

    fn rom_off(&self, bank: u8, a: u16) -> u32 {
        (bank.wrapping_sub(self.rom_base) as u32) * BANK as u32 + a as u32
    }

    /// Bank $FF offset, used for the ROM seen through bank $00 and the slots.
    fn sys_rom(&self, a: u16) -> Target {
        Target::Rom(self.rom_off(0xFF, a))
    }

    fn io_enabled(&self, bank: u8) -> bool {
        bank >= 0xE0 || self.map.shadow & 0x40 == 0
    }

    /// Language-card RAM offset inside a 64K bank for `a` in $D000-$FFFF.
    fn lc_off(&self, a: u16) -> u32 {
        // NOT-FROM-SCHEMATIC: LC bank 1 lives in the otherwise hidden $C000-$CFFF.
        if a < 0xE000 && !self.map.lc_bank2 { a as u32 - 0x1000 } else { a as u32 }
    }

    /// Which physical bank of the $00/$01 pair an access to bank 0 uses.
    fn aux_bank(&self, a: u16, write: bool) -> u32 {
        let m = &self.map;
        let aux = match a {
            0x0000..=0x01FF | 0xC000..=0xFFFF => m.altzp,
            0x0400..=0x07FF if m.store80 => m.page2,
            0x2000..=0x3FFF if m.store80 && m.hires => m.page2,
            _ => if write { m.ramwrt } else { m.ramrd },
        };
        aux as u32
    }

    /// Does slot `n`'s card answer instead of the built-in port?
    /// NOT-FROM-SCHEMATIC [GK]: slot 3 follows SLOTC3ROM, the rest $C02D.
    pub fn card_selected(&self, n: u8) -> bool {
        let sel = if n == 3 { self.map.slotc3rom } else { self.slotromsel & (1 << n) != 0 };
        sel && self.slot_cards & (1 << n) != 0
    }

    /// $C100-$CFFF when the I/O window is mapped in.
    fn cx_space(&self, a: u16, write: bool) -> Target {
        let internal = if write { Target::None } else { self.sys_rom(a) };
        if self.map.intcxrom { return internal; }
        if a < 0xC800 {
            let n = (a >> 8) as u8 & 7;
            if self.card_selected(n) { return Target::Slot(n, a); }
        } else if let Some(n) = self.c8_owner {
            // The owner was a selected card when its $Cn00 was touched; a
            // later $C02D change doesn't take the window back (the Apple
            // SCSI card's ROM, bank 12 FN_8C, runs from $CFxx while it
            // clears its own $C02D bit; slot.rs c800_window_outlives_...).
            return Target::Slot(n, a);
        }
        internal
    }

    /// Bookkeeping for the $C800 window after a bus cycle to `addr`.
    /// NOT-FROM-SCHEMATIC [GK]: any $Cn00 access hands the window to slot n
    /// (card or built-in); $CFFF releases it.
    pub fn cx_touch(&mut self, addr: u32) {
        let bank = (addr >> 16) as u8;
        let a = addr as u16;
        if !matches!(bank, 0x00 | 0x01 | 0xE0 | 0xE1) || !self.io_enabled(bank) { return; }
        match a {
            0xC100..=0xC7FF => {
                let n = (a >> 8) as u8 & 7;
                self.c8_owner = (!self.map.intcxrom && self.card_selected(n)).then_some(n);
            }
            0xCFFF => self.c8_owner = None,
            _ => {}
        }
    }

    pub fn decode(&self, addr: u32, write: bool) -> Target {
        let bank = (addr >> 16) as u8;
        let a = addr as u16;
        let ram = |phys_bank: u32, off: u32| {
            if bank >= 0xE0 { Target::Slow(phys_bank * BANK as u32 + off) }
            else { Target::Fast(phys_bank * BANK as u32 + off) }
        };
        match bank {
            0x00 | 0x01 | 0xE0 | 0xE1 => {
                let phys = if bank == 0 { self.aux_bank(a, write) } else { (bank & 1) as u32 };
                match a {
                    0xC000..=0xCFFF if self.io_enabled(bank) => {
                        if a < 0xC100 { Target::Io(a) } else { self.cx_space(a, write) }
                    }
                    0xD000..=0xFFFF if self.io_enabled(bank) => {
                        if write {
                            if self.map.lc_write { ram(phys, self.lc_off(a)) } else { Target::None }
                        } else if self.map.lc_read_ram {
                            ram(phys, self.lc_off(a))
                        } else {
                            self.sys_rom(a)
                        }
                    }
                    _ => ram(phys, a as u32),
                }
            }
            b if b >= self.rom_base => {
                if write { Target::None } else { Target::Rom(self.rom_off(b, a)) }
            }
            b if (b as usize) * BANK < self.fast.len() => Target::Fast(addr & 0xFF_FFFF),
            _ => Target::None,
        }
    }

    /// Mega II shadow copy for a write that landed in fast RAM.
    /// NOT-FROM-SCHEMATIC: $C035 bit meanings.
    pub fn shadow_target(&self, fast_off: u32) -> Option<u32> {
        let bank = fast_off >> 16;
        if bank > 1 && !self.map.shadow_all { return None; }
        let odd = bank & 1 == 1;
        let a = fast_off as u16;
        let s = self.map.shadow;
        let hit = match a {
            0x0400..=0x07FF => s & 0x01 == 0,
            // NOT-FROM-SCHEMATIC: text page 2 and its shadow bit ($C035
            // bit 5) came with ROM 03's FPI. A 256 KB ROM means that board
            // (rom_base $FC); ROM 01's, with 128 KB, has neither.
            0x0800..=0x0BFF => self.rom_base == 0xFC && s & 0x20 == 0,
            0x2000..=0x3FFF => (s & 0x02 == 0 && !(odd && s & 0x10 != 0)) || (odd && s & 0x08 == 0),
            0x4000..=0x5FFF => (s & 0x04 == 0 && !(odd && s & 0x10 != 0)) || (odd && s & 0x08 == 0),
            0x6000..=0x9FFF => odd && s & 0x08 == 0,
            _ => false,
        };
        hit.then(|| (odd as u32) << 16 | a as u32)
    }

    /// Language-card soft switches $C080-$C08F.
    pub fn lc_access(&mut self, a: u16, write: bool) {
        let m = &mut self.map;
        m.lc_bank2 = a & 0x08 == 0;
        m.lc_read_ram = matches!(a & 3, 0 | 3);
        if a & 1 == 0 {
            m.lc_write = false;
            m.lc_prewrite = false;
        } else if write {
            m.lc_prewrite = false;
        } else {
            if m.lc_prewrite { m.lc_write = true; }
            m.lc_prewrite = true;
        }
    }

    /// $C068 STATEREG read.
    pub fn state_reg(&self) -> u8 {
        let m = &self.map;
        (m.altzp as u8) << 7 | (m.page2 as u8) << 6 | (m.ramrd as u8) << 5 | (m.ramwrt as u8) << 4
            | (!m.lc_read_ram as u8) << 3 | (m.lc_bank2 as u8) << 2 | (m.intcxrom as u8)
    }

    pub fn set_state_reg(&mut self, v: u8) {
        let m = &mut self.map;
        m.altzp = v & 0x80 != 0;
        m.page2 = v & 0x40 != 0;
        m.ramrd = v & 0x20 != 0;
        m.ramwrt = v & 0x10 != 0;
        m.lc_read_ram = v & 0x08 == 0;
        m.lc_bank2 = v & 0x04 != 0;
        m.intcxrom = v & 0x01 != 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Memory {
        Memory::new(2, vec![0; 2 * BANK])
    }

    #[test]
    fn banks_land_on_their_chips() {
        let m = mem();
        assert_eq!(m.decode(0x00_1234, false), Target::Fast(0x1234));
        assert_eq!(m.decode(0x01_1234, false), Target::Fast(0x1_1234));
        assert_eq!(m.decode(0xE0_1234, false), Target::Slow(0x1234));
        assert_eq!(m.decode(0xE1_1234, false), Target::Slow(0x1_1234));
        assert_eq!(m.decode(0xFE_0000, false), Target::Rom(0));
        assert_eq!(m.decode(0xFF_FFFC, false), Target::Rom(0x1_FFFC));
        assert_eq!(m.decode(0xFF_FFFC, true), Target::None);
        assert_eq!(m.decode(0x05_0000, false), Target::None);
    }

    #[test]
    fn expansion_ram_extends_fast_banks() {
        let m = Memory::new(16, vec![0; 2 * BANK]);
        assert_eq!(m.decode(0x0F_0010, true), Target::Fast(0xF_0010));
        assert_eq!(m.decode(0x10_0010, true), Target::None);
    }

    #[test]
    fn bank0_top_is_rom_until_language_card_switched() {
        let mut m = mem();
        assert_eq!(m.decode(0x00_FFFC, false), Target::Rom(0x1_FFFC));
        assert_eq!(m.decode(0x00_C030, false), Target::Io(0xC030));
        assert_eq!(m.decode(0xE1_C030, false), Target::Io(0xC030));
        assert_eq!(m.decode(0x00_C600, false), Target::Rom(0x1_C600));
        // C083 twice: read RAM, write enabled, bank 2.
        m.lc_access(0xC083, false);
        m.lc_access(0xC083, false);
        assert_eq!(m.decode(0x00_D000, false), Target::Fast(0xD000));
        assert_eq!(m.decode(0x00_D000, true), Target::Fast(0xD000));
        // C08B: bank 1 maps $D000 onto hidden $C000.
        m.lc_access(0xC08B, false);
        assert_eq!(m.decode(0x00_D010, false), Target::Fast(0xC010));
        assert_eq!(m.decode(0xE0_E000, false), Target::Slow(0xE000));
        // C082: ROM, write protect.
        m.lc_access(0xC082, false);
        assert_eq!(m.decode(0x00_D000, true), Target::None);
    }

    #[test]
    fn single_read_of_odd_switch_does_not_write_enable() {
        let mut m = mem();
        m.lc_access(0xC081, false);
        assert!(!m.map.lc_write);
        m.lc_access(0xC081, false);
        assert!(m.map.lc_write);
    }

    #[test]
    fn aux_switches_route_bank0() {
        let mut m = mem();
        m.map.ramrd = true;
        assert_eq!(m.decode(0x00_3000, false), Target::Fast(0x1_3000));
        assert_eq!(m.decode(0x00_3000, true), Target::Fast(0x3000));
        m.map.altzp = true;
        assert_eq!(m.decode(0x00_0080, true), Target::Fast(0x1_0080));
        m.map.store80 = true;
        m.map.page2 = true;
        m.map.ramrd = false;
        assert_eq!(m.decode(0x00_0400, false), Target::Fast(0x1_0400));
        assert_eq!(m.decode(0x00_2000, false), Target::Fast(0x2000));
        m.map.hires = true;
        assert_eq!(m.decode(0x00_2000, false), Target::Fast(0x1_2000));
    }

    #[test]
    fn io_window_can_be_inhibited_in_fast_banks_only() {
        let mut m = mem();
        m.map.shadow = 0x40;
        assert_eq!(m.decode(0x00_C030, false), Target::Fast(0xC030));
        assert_eq!(m.decode(0x00_F000, false), Target::Fast(0xF000));
        assert_eq!(m.decode(0xE0_C030, false), Target::Io(0xC030));
    }

    #[test]
    fn the_rom_01_board_has_no_text_page_2_shadow() {
        // $C035 bit 5 (text page 2) arrived with ROM 03's FPI. ROM 01's own
        // self-test leaves it clear and expects bank $00 writes at $0800 to
        // stay out of $E0.
        let mut m = mem();
        m.map.shadow = 0x5F;
        assert_eq!(m.shadow_target(0x0800), None);
        m.map.shadow = 0x00;
        assert_eq!(m.shadow_target(0x0800), None);
        assert_eq!(m.shadow_target(0x1_0BFF), None);
    }

    #[test]
    fn the_rom_03_board_shadows_text_page_2_unless_c035_bit_5() {
        let mut m = Memory::new(2, vec![0; 0x4_0000]);
        m.map.shadow = 0x08;
        assert_eq!(m.shadow_target(0x0800), Some(0x0800));
        assert_eq!(m.shadow_target(0x1_0BFF), Some(0x1_0BFF));
        assert_eq!(m.shadow_target(0x0C00), None);
        m.map.shadow = 0x28;
        assert_eq!(m.shadow_target(0x0800), None);
        assert_eq!(m.shadow_target(0x1_0BFF), None);
    }

    #[test]
    fn shadowing_follows_c035() {
        let mut m = mem();
        assert_eq!(m.shadow_target(0x0400), Some(0x0400));
        assert_eq!(m.shadow_target(0x1_0400), Some(0x1_0400));
        assert_eq!(m.shadow_target(0x2000), Some(0x2000));
        assert_eq!(m.shadow_target(0x1_8000), Some(0x1_8000));
        assert_eq!(m.shadow_target(0x8000), None);
        assert_eq!(m.shadow_target(0x0300), None);
        m.map.shadow = 0x08;
        assert_eq!(m.shadow_target(0x1_8000), None);
        assert_eq!(m.shadow_target(0x1_2000), Some(0x1_2000));
        m.map.shadow = 0x1E;
        assert_eq!(m.shadow_target(0x1_2000), None);
        assert_eq!(m.shadow_target(0x2000), None);
        assert_eq!(m.shadow_target(0x0400), Some(0x0400));
        m.map.shadow = 0x01;
        assert_eq!(m.shadow_target(0x0400), None);
        assert_eq!(m.shadow_target(0x3_2000), None);
        m.map.shadow_all = true;
        m.map.shadow = 0;
        assert_eq!(m.shadow_target(0x3_2000), Some(0x1_2000));
    }

    #[test]
    fn statereg_lcbnk2_bit_set_means_bank2() {
        let mut m = mem();
        m.set_state_reg(0x04);
        assert!(m.map.lc_bank2);
        m.set_state_reg(0x00);
        assert!(!m.map.lc_bank2);
        m.map.lc_bank2 = true;
        assert_eq!(m.state_reg() & 0x04, 0x04);
    }

    #[test]
    fn state_register_roundtrips() {
        let mut m = mem();
        for v in [0x00u8, 0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x01, 0xFD] {
            m.set_state_reg(v);
            assert_eq!(m.state_reg(), v & 0xFD);
        }
    }
}

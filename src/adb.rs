//! ADB GLU (sheet 5) seen through /KSEL1, /KSEL2 on the Mega II data bus,
//! with the M50740 ADB microcontroller behind it.
//!
//! NOT-FROM-SCHEMATIC: register layout ($C000/$C010/$C024-$C027/$C061-62)
//! and the ADB micro command protocol. The micro's firmware is mask ROM, so
//! it is modelled at the command level, not as an M50740 core.

use std::collections::VecDeque;

/// See `timing::ADB_REPLY_TICKS` for what bounds this.
pub const RESPONSE_TICKS: u64 = crate::timing::ADB_REPLY_TICKS;

pub mod modkey {
    pub const SHIFT: u8 = 0x01;
    pub const CONTROL: u8 = 0x02;
    pub const CAPS: u8 = 0x04;
    pub const REPEAT: u8 = 0x08;
    pub const KEYPAD: u8 = 0x10;
    pub const OPTION: u8 = 0x40;
    pub const COMMAND: u8 = 0x80;
}

/// The micro's status byte for Control-Command-Escape (see `Adb::key_down`).
const DESK_ACC: u8 = 0x20;

#[derive(Default)]
pub struct Adb {
    /// $C000: bit 7 = strobe.
    pub kbd: u8,
    pub keys_down: u32,
    pub modifiers: u8,
    status_ie: u8,
    mouse: VecDeque<(i8, i8)>,
    mouse_button: bool,
    mouse_y_next: Option<i8>,
    cmd: Vec<u8>,
    need: usize,
    reply: VecDeque<u8>,
    /// Current time in 14M ticks, kept up to date by the system bus.
    pub now: u64,
    reply_at: u64,
    ram: Vec<u8>,
    modes: u8,
    config: [u8; 3],
    /// The M50740's internal 3K ROM at $1400-$1FFF, when a dump is loaded.
    /// The micro's behaviour is modelled, not run; this only answers "read
    /// memory" (the ROM self-test checksums it, test 09).
    rom: Option<Vec<u8>>,
}

/// Bytes of arguments each ADB micro command takes, and its canned reply.
fn command(op: u8) -> (usize, &'static [u8]) {
    match op {
        0x04 | 0x05 | 0x11 => (1, &[]),
        0x06 => (3, &[]),
        0x07 => (4, &[]),
        0x08 => (2, &[]),
        0x09 => (2, &[0]),
        0x0A => (0, &[0]),
        0x0B => (0, &[0, 0, 0]),
        0x0C => (0, &[0]),
        0x0D => (0, &[0x05]), // firmware version: ROM 01 era
        0x0E | 0x0F => (0, &[0, 0]),
        _ => (0, &[]),
    }
}

impl Adb {
    /// A dump of the ADB micro's ROM: 3K ($1400-$1FFF) or 4K ($1000-$1FFF).
    pub fn load_rom(&mut self, bytes: &[u8]) -> Result<(), String> {
        match bytes.len() {
            0xC00 => self.rom = Some(bytes.to_vec()),
            0x1000 => self.rom = Some(bytes[0x400..].to_vec()),
            n => return Err(format!("ADB micro ROM must be 3K or 4K, got {n} bytes")),
        }
        Ok(())
    }

    pub fn new() -> Self {
        Adb { ram: vec![0; 0x100], config: [0, 0, 0], ..Default::default() }
    }

    /// Host keypress, already translated to Apple II ASCII.
    pub fn key_down(&mut self, ascii: u8) {
        self.kbd = ascii | 0x80;
        self.keys_down += 1;
        // NOT-FROM-SCHEMATIC: the keyboard micro's firmware, at the command
        // level. Control-Command-Escape is the desk-accessory chord: the
        // micro hands the GLU a status byte for $C026. Its bits, as ROM 01's
        // ADB data interrupt handler ($FF/B9A9) dispatches them: 7 response
        // -> $E1/0040, 3 SRQ -> $E1/0044, 5 desk accessory -> $E1/0048
        // (the CDA menu), 4 flush -> $E1/004C, exactly $40 micro abort ->
        // $E1/0050 (which re-syncs the micro; it is not the CDA menu).
        // Whether the real micro also posts the Escape to $C000 is a guess:
        // we do, as for any key.
        let chord = modkey::CONTROL | modkey::COMMAND;
        if ascii == 0x1B && self.modifiers & chord == chord {
            self.post(&[DESK_ACC]);
        }
    }

    /// The micro puts bytes in the GLU's data register ($C026), after the
    /// time it takes to answer.
    fn post(&mut self, bytes: &[u8]) {
        if bytes.is_empty() { return; }
        self.reply_at = self.now + RESPONSE_TICKS;
        self.reply.extend(bytes);
    }

    pub fn key_up(&mut self) {
        self.keys_down = self.keys_down.saturating_sub(1);
    }

    pub fn mouse_move(&mut self, dx: i32, dy: i32, button: bool) {
        self.mouse_button = button;
        let c = |v: i32| v.clamp(-64, 63) as i8;
        if self.mouse.len() < 8 {
            self.mouse.push_back((c(dx), c(dy)));
        }
    }

    pub fn read_c010(&mut self) -> u8 {
        self.kbd &= 0x7F;
        self.kbd | if self.keys_down > 0 { 0x80 } else { 0 }
    }

    pub fn clear_strobe(&mut self) {
        self.kbd &= 0x7F;
    }

    /// How many more mouse reports the queue takes (it holds 8).
    pub fn mouse_move_room(&self) -> usize {
        8 - self.mouse.len()
    }

    pub fn mouse_button(&self) -> bool {
        self.mouse_button
    }

    /// No mouse report waiting for the guest to read.
    pub fn mouse_idle(&self) -> bool {
        self.mouse.is_empty() && self.mouse_y_next.is_none()
    }

    /// $C024: X delta, then Y delta, as ADB mouse register 0 carries them:
    /// the button (0 = down) is bit 7 of the Y byte; bit 7 of the X byte is
    /// a second button, always up (1) on the one-button mouse.
    pub fn read_mouse(&mut self) -> u8 {
        if let Some(y) = self.mouse_y_next.take() {
            return (y as u8 & 0x7F) | if self.mouse_button { 0 } else { 0x80 };
        }
        match self.mouse.pop_front() {
            Some((x, y)) => {
                self.mouse_y_next = Some(y);
                (x as u8 & 0x7F) | 0x80
            }
            None => 0x80,
        }
    }

    /// $C027 KMSTATUS.
    pub fn status(&self) -> u8 {
        let mouse_full = !self.mouse.is_empty() || self.mouse_y_next.is_some();
        (mouse_full as u8) << 7
            | (self.reply_ready() as u8) << 5
            | (self.kbd >> 7) << 3
            | (self.mouse_y_next.is_some() as u8) << 1
            | (self.status_ie & 0x54)
    }

    pub fn write_status(&mut self, v: u8) {
        self.status_ie = v & 0x54;
    }

    pub fn irq(&self) -> bool {
        let s = self.status();
        (s & 0x80 != 0 && s & 0x40 != 0) || (s & 0x20 != 0 && s & 0x10 != 0) || (s & 0x08 != 0 && s & 0x04 != 0)
    }

    fn reply_ready(&self) -> bool {
        !self.reply.is_empty() && self.now >= self.reply_at
    }

    /// $C026 read: next reply byte from the micro.
    pub fn read_data(&mut self) -> u8 {
        if !self.reply_ready() { return 0; }
        self.reply.pop_front().unwrap_or(0)
    }

    /// $C026 write: command or argument byte to the micro.
    pub fn write_data(&mut self, v: u8) {
        if self.cmd.is_empty() {
            let (n, _) = command(v);
            self.cmd.push(v);
            self.need = n;
        } else {
            self.cmd.push(v);
            self.need -= 1;
        }
        if self.need == 0 {
            self.execute();
            self.cmd.clear();
        }
    }

    fn execute(&mut self) {
        let c = &self.cmd;
        let reply: Vec<u8> = match c[0] {
            0x01 | 0x03 => { self.reply.clear(); vec![] }
            0x04 => { self.modes |= c[1]; vec![] }
            0x05 => { self.modes &= !c[1]; vec![] }
            0x06 => { self.config.copy_from_slice(&c[1..4]); vec![] }
            0x08 => { self.ram[c[1] as usize] = c[2]; vec![] }
            0x09 => {
                let addr = c[1] as usize | (c[2] as usize) << 8;
                vec![match (&self.rom, addr) {
                    (_, 0..=0xFF) => self.ram[addr],
                    (Some(rom), 0x1400..=0x1FFF) => rom[addr - 0x1400],
                    _ => 0,
                }]
            }
            0x0A => vec![self.modes],
            0x0B => self.config.to_vec(),
            op => command(op).1.to_vec(),
        };
        self.post(&reply);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypress_sets_strobe_and_c010_clears_it() {
        let mut a = Adb::new();
        a.key_down(b'A');
        assert_eq!(a.kbd, 0xC1);
        assert_eq!(a.status() & 0x08, 0x08);
        assert_eq!(a.read_c010(), 0xC1, "any-key-down while held");
        assert_eq!(a.kbd, 0x41);
        a.key_up();
        assert_eq!(a.read_c010(), 0x41);
    }

    #[test]
    fn mouse_reads_x_then_y_with_the_button_in_the_y_byte() {
        // ADB mouse register 0: the button is bit 7 of the byte with the Y
        // move; bit 7 of the X byte is a second button, up (1) on a
        // one-button mouse. Reporting it down made every click two.
        let mut a = Adb::new();
        a.mouse_move(3, -2, true);
        assert_eq!(a.status() & 0x82, 0x80);
        assert_eq!(a.read_mouse(), 0x80 | 0x03, "X: second button up");
        assert_eq!(a.status() & 0x02, 0x02, "Y pending");
        assert_eq!(a.read_mouse(), 0x7E, "Y: button down");
        assert_eq!(a.status() & 0x80, 0);
        a.mouse_move(100, 0, false);
        assert_eq!(a.read_mouse(), 0x80 | 63);
        assert_eq!(a.read_mouse(), 0x80, "Y: button up");
    }

    fn read_mem(a: &mut Adb, addr: u16) -> u8 {
        a.write_data(0x09);
        a.write_data(addr as u8);
        a.write_data((addr >> 8) as u8);
        a.now += RESPONSE_TICKS;
        a.read_data()
    }

    #[test]
    fn the_micros_rom_answers_read_memory_when_we_have_a_dump() {
        // The ROM 01 self-test (test 09) checksums $1400-$1FFF this way.
        let mut a = Adb::new();
        assert_eq!(read_mem(&mut a, 0x1400), 0x00, "no dump: nothing there");
        let dump: Vec<u8> = (0..0xC00u32).map(|i| (i * 7 + 3) as u8).collect();
        a.load_rom(&dump).unwrap();
        assert_eq!(read_mem(&mut a, 0x1400), dump[0]);
        assert_eq!(read_mem(&mut a, 0x1FFF), dump[0xBFF]);
        assert_eq!(read_mem(&mut a, 0x13FF), 0x00, "below the ROM");
        // A 4K dump is the whole $1000-$1FFF page; its last 3K is the same ROM.
        let mut b = Adb::new();
        let mut four = vec![0xEE; 0x400];
        four.extend(&dump);
        b.load_rom(&four).unwrap();
        assert_eq!(read_mem(&mut b, 0x1400), dump[0]);
        assert!(Adb::new().load_rom(&[0; 100]).is_err());
    }

    #[test]
    fn commands_consume_args_and_reply() {
        let mut a = Adb::new();
        a.write_data(0x0D);
        assert_eq!(a.status() & 0x20, 0, "the micro hasn't answered yet");
        a.now += RESPONSE_TICKS;
        assert_eq!(a.status() & 0x20, 0x20);
        assert_eq!(a.read_data(), 0x05);
        a.write_data(0x08);
        a.write_data(0x10);
        a.write_data(0x99);
        a.write_data(0x09);
        a.write_data(0x10);
        a.write_data(0x00);
        a.now += RESPONSE_TICKS;
        assert_eq!(a.read_data(), 0x99);
        a.write_data(0x04);
        a.write_data(0x03);
        a.write_data(0x0A);
        a.now += RESPONSE_TICKS;
        assert_eq!(a.read_data(), 0x03);
    }

    #[test]
    fn control_command_escape_posts_the_desk_accessory_status_byte() {
        let mut a = Adb::new();
        a.write_status(0x10);
        a.modifiers = modkey::CONTROL | modkey::COMMAND;
        a.key_down(0x1B);
        assert_eq!(a.kbd, 0x9B, "the Escape still reaches $C000");
        a.now += RESPONSE_TICKS;
        assert!(a.irq(), "data interrupt");
        assert_eq!(a.read_data(), 0x20, "bit 5: desk accessory");
        assert!(!a.irq());
        for (mods, key) in [(0, 0x1B), (modkey::CONTROL, 0x1B), (modkey::COMMAND, 0x1B), (modkey::CONTROL | modkey::COMMAND, b'A')] {
            let mut b = Adb::new();
            b.modifiers = mods;
            b.key_down(key);
            b.now += RESPONSE_TICKS;
            assert_eq!(b.status() & 0x20, 0, "mods {mods:02X} key {key:02X}: nothing from the micro");
        }
    }

    #[test]
    fn data_interrupt_when_enabled() {
        let mut a = Adb::new();
        a.write_status(0x10);
        assert!(!a.irq());
        a.write_data(0x0D);
        assert!(!a.irq(), "no interrupt before the reply arrives");
        a.now += RESPONSE_TICKS;
        assert!(a.irq());
        a.read_data();
        assert!(!a.irq());
    }
}

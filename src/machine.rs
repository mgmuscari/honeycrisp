//! The whole computer: 65C816 plus everything on its bus.

use crate::cpu::Cpu;
use crate::iwm::{Disk525, Order};
use crate::system::System;

/// Put a ROM dump into bank order (lowest bank first, $FF last).
///
/// The ROM's A16 is the FPI's ROMOE/A16 output (sheet 6), and the schematic
/// doesn't say which level selects bank $FF, so dumps read off a chip turn
/// up with bank $FF first. The bank holding the 6502 reset vector is $FF;
/// it is swapped into last place. This also makes `cat` of ROM 03's two
/// chip dumps (FC-FD, then FF-FE) load correctly.
/// Something a test needs is missing (`what`: a ROM or disk under roms/,
/// or python3 for the oracle): a note, and the test skips; but with
/// TS_GATE=1 (scripts/gate.sh) a panic, so a gate can't pass on tests
/// that never ran (Threadsnake T7a U4h, #42, #43).
pub fn gate_missing(what: &str) {
    gate_missing_when(what, std::env::var("TS_GATE").as_deref() == Ok("1"))
}

/// `gate_missing`, with the requirement given.
pub fn gate_missing_when(what: &str, required: bool) {
    if required {
        panic!("TS_GATE=1: needs {what}");
    }
    eprintln!("skipped: needs {what}");
}

pub fn normalize_rom(mut rom: Vec<u8>) -> Vec<u8> {
    let banks = rom.len() / 0x1_0000;
    let reset = |r: &[u8], b: usize| u16::from_le_bytes([r[b * 0x1_0000 + 0xFFFC], r[b * 0x1_0000 + 0xFFFD]]);
    if banks >= 2 && reset(&rom, banks - 1) == 0 {
        if let Some(ff) = (0..banks - 1).find(|&b| reset(&rom, b) >= 0xC000) {
            let (a, b) = rom.split_at_mut((banks - 1) * 0x1_0000);
            a[ff * 0x1_0000..(ff + 1) * 0x1_0000].swap_with_slice(b);
        }
    }
    rom
}

/// A 2IMG container: (byte range of the disk data, ProDOS order?).
/// Header: "2IMG", format at $0C (0 = DOS order, 1 = ProDOS, 2 = nibbles),
/// data offset at $18, data length at $1C, all little-endian.
pub fn two_img_data(f: &[u8]) -> Result<Option<(std::ops::Range<usize>, bool)>, String> {
    if f.len() < 64 || &f[..4] != b"2IMG" { return Ok(None); }
    let le = |o: usize| u32::from_le_bytes([f[o], f[o + 1], f[o + 2], f[o + 3]]) as usize;
    let (format, off, mut len) = (le(0x0C), le(0x18), le(0x1C));
    // Some writers leave the data length 0 for ProDOS images; the block
    // count at $14 gives the size then (else: everything after the header).
    if len == 0 {
        len = if format == 1 && le(0x14) > 0 { le(0x14) * 512 } else { f.len().saturating_sub(off) };
    }
    if format == 2 { return Err("2IMG nibble images are not supported".into()); }
    if off + len > f.len() { return Err("2IMG header points past the end of the file".into()); }
    Ok(Some((off..off + len, format == 1)))
}

/// An image file `old` with its disk data replaced by `img`: a 2IMG keeps
/// its header and trailer, a bare image is just `img`.
pub fn splice_image(old: &[u8], img: Vec<u8>) -> Result<Vec<u8>, String> {
    Ok(match two_img_data(old)? {
        Some((range, _)) => {
            let mut f = old.to_vec();
            f[range].copy_from_slice(&img);
            f
        }
        None => img,
    })
}

pub struct Machine {
    /// Where this frame's audio samples start (the drives' sound mixes in).
    sound_mark: usize,
    pub cpu: Cpu,
    pub sys: System,
    mouse_button: bool,
    /// Host-driver state: pumps a key proposal has been held against a full
    /// input queue (see `pythia_host::pump`).
    pub key_hold: u32,
    /// Host-driver state: Some = agent keys go to the ADB keyboard (disk
    /// software), paced by `pythia_host::feed_keyboard`; None = KSW queue.
    /// Pending (proposal seq, key) pairs.
    pub agent_keys: Option<std::collections::VecDeque<(u16, u8)>>,
    /// The key on the latch now, its seq, and frames it has waited there.
    pub agent_key_inflight: Option<(u16, u32)>,
    /// Frames until the keyboard feed may type again.
    pub agent_key_wait: u32,
    /// Host-driver state: verdicted MOUSE_TO proposals not yet delivered,
    /// (seq, framebuffer x, y, button), and frames the first has waited
    /// (see `pythia_host::feed_mouse`).
    pub agent_mouse: std::collections::VecDeque<(u16, i32, i32, bool)>,
    pub agent_mouse_wait: u32,
    /// Steering the first toward its target: the closest it has come
    /// (guest pixels, x + y), and reports since it came closer.
    pub agent_mouse_steer: (u32, u32),
    /// The last frame's activity lights: lit at any time during it.
    pub leds: crate::leds::Leds,
}

impl Machine {
    /// `ram_banks` counts all fast RAM banks (2 = the stock 128 KB board).
    pub fn new(rom: Vec<u8>, ram_banks: usize) -> Self {
        let mut m = Machine { cpu: Cpu::new(), sys: System::new(rom, ram_banks), mouse_button: false, key_hold: 0, agent_keys: None, agent_key_inflight: None, agent_key_wait: 0, agent_mouse: Default::default(), agent_mouse_wait: 0, agent_mouse_steer: (u32::MAX, 0), sound_mark: 0, leds: Default::default() };
        m.reset();
        m
    }

    pub fn reset(&mut self) {
        self.sys.reset();
        self.cpu.reset(&mut self.sys);
    }

    /// Fit an accelerator card (or take it out: None), as if the machine
    /// were off: the card and the machine power up together (a reset the
    /// card sees as power-on).
    pub fn set_accel(&mut self, card: Option<Box<dyn crate::accel::Accelerator>>) {
        self.sys.accel = card;
        self.reset();
    }

    /// The fitted card, for a status line ("ZipGS 8 MHz 8K").
    pub fn accel_status(&self) -> Option<String> {
        self.sys.accel.as_ref().map(|c| c.describe())
    }

    /// Run until the video beam finishes the current frame.
    pub fn run_frame(&mut self) {
        self.sound_mark = self.sys.sound.samples.len();
        self.sys.frame_done = false;
        while !self.sys.frame_done {
            self.cpu.step(&mut self.sys);
        }
        self.frame_end();
    }

    /// `run_frame`, with `at` run each time the CPU is about to execute
    /// the instruction at long address `bp` (a test's: T7b U10a's live
    /// compare at the VM's dispatch).
    pub fn run_frame_hook(&mut self, bp: u32, at: &mut dyn FnMut(&mut Machine)) {
        self.sound_mark = self.sys.sound.samples.len();
        self.sys.frame_done = false;
        while !self.sys.frame_done {
            if (self.cpu.pbr as u32) << 16 | self.cpu.pc as u32 == bp {
                at(self);
            }
            self.cpu.step(&mut self.sys);
        }
        self.frame_end();
    }

    /// `run_frame`, with `at` run before every instruction (a test's: T7b
    /// U10a's live compare, which watches vm_sp between dispatches).
    pub fn run_frame_each(&mut self, at: &mut dyn FnMut(&mut Machine)) {
        self.sound_mark = self.sys.sound.samples.len();
        self.sys.frame_done = false;
        while !self.sys.frame_done {
            at(self);
            self.cpu.step(&mut self.sys);
        }
        self.frame_end();
    }

    /// What the lights have to show (crate::leds::Present).
    pub fn present(&mut self) -> crate::leds::Present {
        let iwm = &self.sys.iwm;
        let disks = [0, 1].map(|d| if iwm.drives35[d].disk.is_some() { Some(true) } else if iwm.disks[d].is_some() { Some(false) } else { None });
        let hds = self.scsi_mut().map_or(0, |c| c.ids().iter().fold(0u8, |a, &i| a | 1 << i));
        crate::leds::Present { disks, hds }
    }

    /// Take every device's lights lit since the last call into `leds`.
    pub fn collect_leds(&mut self) {
        use crate::leds::Leds;
        let mut l = self.sys.iwm.take_leds();
        if let Some(c) = self.scsi_mut() { l |= (c.take_leds() as u32) << Leds::HD_SHIFT; }
        if let Some(m) = self.sys.modem.as_mut() { l |= m.take_leds(); }
        self.leds = Leds(l);
    }

    fn frame_end(&mut self) {
        self.collect_leds();
        // The hard disks' sound (an external box: after the IIgs's own
        // audio stage), into this frame's samples at their machine ticks.
        let n = self.sys.sound.samples.len().saturating_sub(self.sound_mark);
        if n > 0 {
            let t0 = self.sys.sound.last_sample_tick() - (n - 1) as f64 * crate::sound::TICKS_PER_OUT;
            let (slots, sound) = (&mut self.sys.slots, &mut self.sys.sound);
            if let Some(card) = slots.iter_mut().flatten().find_map(|c| c.as_any_mut()?.downcast_mut::<crate::slot::scsi::ScsiCard>()) {
                card.mix_sound(&mut sound.samples[self.sound_mark..], t0);
            }
        }
        // A card pulling /RES (slot::SlotCard::reset_line): a reset, as
        // from Ctrl-Reset, once per frame.
        if self.sys.slots.iter().flatten().any(|c| c.reset_line()) {
            self.reset();
        }
        // A worn audio stage hears the video circuit's current draw.
        if self.sys.sound.aging.wants_load() {
            let sum: u64 = self.sys.fb.iter().map(|&p| ((p >> 16 & 0xFF) + (p >> 8 & 0xFF) + (p & 0xFF)) as u64).sum();
            self.sys.sound.beam_load = sum as f32 / (self.sys.fb.len() as f32 * 765.0);
        }
    }

    /// Current contents of the disk in `drive` (3.5" drives first, then
    /// 5.25"), decoded back to an image file's byte layout.
    /// Fit the Apple II SCSI Card in slot `slot` with `rom` and the hard
    /// disks `disks` at their SCSI IDs. With no disk, nothing is fitted:
    /// the card's empty-bus scan costs about 12 s every boot (mailbox
    /// #24.2), and a card with nothing on it does nothing for anyone.
    pub fn fit_scsi(&mut self, slot: usize, rom: Vec<u8>, disks: Vec<(u8, Vec<u8>)>) -> Result<(), String> {
        if disks.is_empty() { return Ok(()); }
        let mut card = crate::slot::scsi::ScsiCard::new(rom)?;
        for (id, d) in disks {
            card.attach(id, d).map_err(|e| format!("hard disk {id}: {e}"))?;
        }
        self.sys.insert_card(slot, Box::new(card)).map_err(|e| format!("the SCSI card: {e}"))
    }

    /// The SCSI card, in whichever slot it's in.
    pub fn scsi_mut(&mut self) -> Option<&mut crate::slot::scsi::ScsiCard> {
        self.sys.slots.iter_mut().flatten().find_map(|c| c.as_any_mut()?.downcast_mut::<crate::slot::scsi::ScsiCard>())
    }

    pub fn disk_image(&mut self, drive: usize) -> Option<Vec<u8>> {
        if let Some(d) = self.sys.iwm.drives35[drive].disk.as_mut() {
            return Some(d.to_image());
        }
        self.sys.iwm.disks[drive].as_ref().map(|d| d.to_image())
    }

    /// Where the guest's mouse firmware has the pointer: the slot 4 mouse
    /// screen holes ($047C/$057C X, $04FC/$05FC Y), which GS/OS keeps in
    /// super hi-res pixels (0-639 x 0-199 in 640 mode). None outside SHR.
    /// Read from physical bank 0. The agent's observation (profile.rs) reads
    /// the same bytes through the bus (READ_MEM), where 80STORE/PAGE2 or
    /// RAMRD could redirect page 4 to aux; on the GS/OS desktop they don't,
    /// and the P5 Finder test asserts the two agree at every look.
    pub fn guest_pointer(&self) -> Option<(u16, u16)> {
        if self.sys.video.newvideo & 0x80 == 0 { return None; }
        let f = &self.sys.mem.fast;
        Some((u16::from_le_bytes([f[0x047C], f[0x057C]]), u16::from_le_bytes([f[0x04FC], f[0x05FC]])))
    }

    /// Framebuffer position (`x`, `y`) in the guest pointer's units (super
    /// hi-res pixels: 320-pixel units on a 320-mode line), clamped to the
    /// picture. None outside super hi-res.
    pub fn guest_target(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        use crate::video::{ACTIVE_H, ACTIVE_W, BORDER_X, BORDER_Y};
        self.guest_pointer()?;
        let ty = (y - BORDER_Y as i32).clamp(0, ACTIVE_H as i32 - 1);
        let line = self.sys.mem.slow[0x1_9D00 + ty as usize];
        let mut tx = (x - BORDER_X as i32).clamp(0, ACTIVE_W as i32 - 1);
        if line & 0x80 == 0 { tx /= 2; } // 320 mode: pointer in 320-pixel units
        Some((tx, ty))
    }

    /// Steer the guest pointer toward framebuffer position (`x`, `y`): send
    /// the difference to where the guest has it, one ADB report at a time
    /// so nothing overshoots. Outside super hi-res there is no known guest
    /// position, so only the button is passed through.
    pub fn mouse_to(&mut self, x: i32, y: i32, button: bool) {
        if !self.sys.adb.mouse_idle() { return; }
        let pressed_changed = button != self.mouse_button;
        self.mouse_button = button;
        let (Some((gx, gy)), Some((tx, ty))) = (self.guest_pointer(), self.guest_target(x, y)) else {
            if pressed_changed { self.sys.adb.mouse_move(0, 0, button); }
            return;
        };
        let (dx, dy) = (tx - gx as i32, ty - gy as i32);
        if dx != 0 || dy != 0 || pressed_changed {
            self.sys.adb.mouse_move(dx, dy, button);
        }
    }

    pub fn insert_disk(&mut self, drive: usize, image: &[u8], name: &str) -> Result<(), String> {
        if let Some((range, prodos)) = two_img_data(image)? {
            let name = if prodos { "x.po" } else { "x.do" };
            return self.insert_disk(drive, &image[range], name);
        }
        if image.len() == crate::drive35::BLOCKS_800K * 512 {
            let d = crate::drive35::Disk35::from_image(image)?;
            self.sys.iwm.drives35[drive].insert(d);
            return Ok(());
        }
        let lower = name.to_ascii_lowercase();
        let order = if lower.ends_with(".po") { Order::ProDos } else { Order::Dos };
        self.sys.iwm.disks[drive] = Some(Disk525::from_image(image, order)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_scsi_card_is_fitted_only_with_a_disk() {
        let rom = vec![0; crate::slot::scsi::ROM_SIZE];
        let mut m = Machine::new(vec![0xEE; 0x2_0000], 2);
        m.fit_scsi(7, rom.clone(), vec![]).unwrap();
        assert!(m.scsi_mut().is_none() && m.sys.slots[7].is_none(), "#24.2: a ROM alone fits nothing");
        let vol = crate::prodos::build(&[], "ONE", 280).unwrap();
        m.fit_scsi(7, rom.clone(), vec![(0, vol.clone()), (2, vol.clone())]).unwrap();
        assert_eq!(m.scsi_mut().unwrap().ids(), [0, 2]);
        let e = m.fit_scsi(7, rom.clone(), vec![(1, vol.clone())]).unwrap_err();
        assert!(e.contains("slot 7"), "{e}");
        let mut m = Machine::new(vec![0xEE; 0x2_0000], 2);
        assert!(m.fit_scsi(5, rom.clone(), vec![(7, vol.clone())]).unwrap_err().contains("hard disk 7"));
        assert!(m.fit_scsi(5, vec![0; 100], vec![(0, vol)]).is_err(), "a bad ROM");
    }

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
    fn two_img_header_locates_the_data() {
        let mut f = b"2IMGRVLW".to_vec();
        f.resize(64, 0);
        f[0x0C] = 1;
        f[0x18] = 0x40;
        f[0x1C..0x20].copy_from_slice(&(819_200u32).to_le_bytes());
        f.resize(64 + 819_200 + 7, 0);
        assert_eq!(two_img_data(&f).unwrap(), Some((64..64 + 819_200, true)));
        assert_eq!(two_img_data(&[0u8; 100]).unwrap(), None);
        // Data length 0 with a block count (as some tools write it).
        let mut g = f.clone();
        g[0x1C..0x20].copy_from_slice(&0u32.to_le_bytes());
        g[0x14..0x18].copy_from_slice(&1600u32.to_le_bytes());
        assert_eq!(two_img_data(&g).unwrap(), Some((64..64 + 819_200, true)));
        let mut m = Machine::new(rom_with(&[0xDB]), 2);
        m.insert_disk(0, &f, "x.2mg").unwrap();
        assert!(m.sys.iwm.drives35[0].disk.is_some());
    }

    #[test]
    fn a_saved_image_keeps_its_2img_header_and_trailer() {
        let mut f = b"2IMGRVLW".to_vec();
        f.resize(64, 0);
        f[0x0C] = 1;
        f[0x18] = 0x40;
        f[0x1C..0x20].copy_from_slice(&4u32.to_le_bytes());
        f.extend([1, 2, 3, 4, 0xAA, 0xBB]);
        let out = splice_image(&f, vec![9, 8, 7, 6]).unwrap();
        assert_eq!(&out[..64], &f[..64]);
        assert_eq!(&out[64..], &[9, 8, 7, 6, 0xAA, 0xBB]);
        assert_eq!(splice_image(&[0; 10], vec![5; 3]).unwrap(), vec![5; 3], "a bare image is just the data");
    }

    #[test]
    fn rom_dumps_in_chip_order_are_put_in_bank_order() {
        let mut swapped = vec![0u8; 0x2_0000];
        swapped[0xFFFC] = 0x62;
        swapped[0xFFFD] = 0xFA;
        swapped[0x1_0000] = 0xFE;
        let r = normalize_rom(swapped);
        assert_eq!((r[0x1_FFFC], r[0x1_FFFD]), (0x62, 0xFA));
        assert_eq!(r[0], 0xFE);
        // ROM 03 as `cat FC-FD FF-FE`: banks FC, FD, FF, FE.
        let mut r3 = vec![0u8; 0x4_0000];
        r3[0x2_FFFC] = 0x62;
        r3[0x2_FFFD] = 0xFA;
        r3[0x3_0000] = 0xFE;
        let r = normalize_rom(r3);
        assert_eq!((r[0x3_FFFC], r[0x3_FFFD]), (0x62, 0xFA));
        assert_eq!(r[0x2_0000], 0xFE);
        let ordered = rom_with(&[0xDB]);
        assert_eq!(normalize_rom(ordered.clone()), ordered);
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

#[cfg(test)]
mod speed_tests {
    use super::*;
    use crate::cpu::Bus;

    /// The Apple IIgs Diagnostic 3.0 speed check: count loops of
    /// `INX / CMP $C02E / BEQ` across one tick of the vertical counter
    /// (two scanlines). Real hardware gives $19-$1A fast, $0E-$0F slow.
    fn measure(fast: bool) -> u16 {
        let src = format!(r#"
            .org $FFE000
            clc
            xce
            sep #$30
            lda #{speed}
            sta $C036
            ldx #0
            lda $C02E
        @w: cmp $C02E
            beq @w
            lda $C02E
        @c: inx
            cmp $C02E
            beq @c
            stp
            .org $FFFFFC
            .word $E000
        "#, speed = if fast { "$80" } else { "$00" });
        let rom = crate::asm::assemble(&src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
        let mut m = Machine::new(rom, 2);
        // Run from fast RAM like the diagnostic does: copy the loop to $00:9400.
        let code = &m.sys.mem.rom[0x1_E000..0x1_E040].to_vec();
        m.sys.mem.fast[0x9400..0x9440].copy_from_slice(code);
        m.cpu.pc = 0x9400;
        m.cpu.pbr = 0;
        let mut results = vec![];
        for start in 0..20u64 {
            let mut mm = Machine::new(m.sys.mem.rom.clone(), 2);
            mm.sys.mem.fast[0x9400..0x9440].copy_from_slice(code);
            mm.cpu.pc = 0x9400;
            for _ in 0..start * 7 { mm.sys.idle(0); } // vary the starting phase
            while !mm.cpu.stopped { mm.cpu.step(&mut mm.sys); }
            results.push(mm.cpu.x & 0xFF);
        }
        results.sort();
        results[results.len() / 2]
    }

    /// ROM 03's own speed check ($FF:6AF1): the same measurement run from
    /// ROM with long addressing, one more fast cycle per loop. Its pass
    /// windows are $19-$1A fast and $0C-$0D slow.
    fn measure_rom_loop(fast: bool) -> u16 {
        let src = format!(r#"
            .org $FFE000
            clc
            xce
            sep #$30
            lda #{speed}
            sta $C036
            ldx #0
            lda f:$C02E
        @w: cmp f:$C02E
            beq @w
            lda f:$C02E
        @c: inx
            cmp f:$C02E
            beq @c
            stp
            .org $FFFFFC
            .word $E000
        "#, speed = if fast { "$80" } else { "$00" });
        let rom = crate::asm::assemble(&src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
        let mut results = vec![];
        for start in 0..20u64 {
            let mut m = Machine::new(rom.clone(), 2);
            for _ in 0..start * 7 { m.sys.idle(0); }
            while !m.cpu.stopped { m.cpu.step(&mut m.sys); }
            results.push(m.cpu.x & 0xFF);
        }
        results.sort();
        results[results.len() / 2]
    }

    #[test]
    fn rom03_speed_window_fast() {
        let x = measure_rom_loop(true);
        assert!((0x19..=0x1A).contains(&x), "fast count ${x:02X}");
    }

    #[test]
    fn rom03_speed_window_slow() {
        let x = measure_rom_loop(false);
        assert!((0x0C..=0x0D).contains(&x), "slow count ${x:02X}");
    }

    #[test]
    fn diagnostic_speed_window_fast() {
        let x = measure(true);
        assert!((0x19..=0x1A).contains(&x), "fast count ${x:02X}");
    }

    #[test]
    fn diagnostic_speed_window_slow() {
        let x = measure(false);
        assert!((0x0E..=0x0F).contains(&x), "slow count ${x:02X}");
    }

    /// The frame's activity lights, collected at its end from each
    /// device (crate::leds): drives, hard disks by ID, the modem's panel.
    #[test]
    fn the_frame_collects_every_devices_lights() {
        use crate::leds::Leds;
        let mut m = Machine::new(vec![0xEE; 0x2_0000], 2);
        m.collect_leds();
        assert_eq!(m.leds, Leds(0), "dark, and no modem");
        m.sys.iwm.access(0xC0E9, None, 0);
        m.sys.modem = Some(crate::modem::Modem::new(Box::new(crate::modem::Loopback::default())));
        m.collect_leds();
        assert!(m.leds.lit(Leds::DISK525[0]) && m.leds.lit(Leds::MODEM | Leds::MR), "{:?}", m.leds);
    }

    /// What the lights have to show: each floppy drive's kind, the hard
    /// disks' IDs.
    #[test]
    fn present_says_what_sits_on_the_machine() {
        let mut m = Machine::new(vec![0xEE; 0x2_0000], 2);
        assert_eq!(m.present().disks, [None, None]);
        m.insert_disk(1, &vec![0; 143_360], "x.dsk").unwrap();
        m.insert_disk(0, &vec![0; 819_200], "x.po").unwrap();
        assert_eq!(m.present().disks, [Some(true), Some(false)]);
        assert_eq!(m.present().hds, 0);
        let vol = crate::prodos::build(&[], "ONE", 280).unwrap();
        m.fit_scsi(7, vec![0; crate::slot::scsi::ROM_SIZE], vec![(3, vol)]).unwrap();
        assert_eq!(m.present().hds, 1 << 3);
    }
}

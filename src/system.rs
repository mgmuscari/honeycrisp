//! Everything on the far side of the 65C816's pins: FPI timing, the Mega II
//! soft switches, and the chips hanging off the Mega II data bus.
//!
//! Timing is counted in 14M ticks (14.31818 MHz master clock, sheet 2).
//! Fast-side cycles take 5 ticks (2.8 MHz); anything the FPI hands to the
//! Mega II through M2SEL waits for the next 1 MHz edge and takes 14 ticks.
//! A scanline is 64 short cycles + 1 stretched cycle = 912 ticks, 262 lines.

use crate::accel::{Access, Accelerator, BusState, Kind, Spend};
use crate::adb::Adb;
use crate::cpu::Bus;
use crate::iwm::Iwm;
use crate::mem::{Memory, Target};
use crate::rtc::Rtc;
use crate::scc::Scc;
use crate::slot::Card;
use crate::sound::Sound;
use crate::video::{Renderer, VideoState, FB_H, FB_W};

pub use crate::timing::{LINES, REFRESH_TICKS, TICKS_FAST, TICKS_LINE, TICKS_SLOW};
use crate::timing::{paddle_ticks, SYNC_SETUP, TICKS_PER_1SEC};
pub const VBL_LINE: usize = 192;

pub struct System {
    pub mem: Memory,
    /// Cracked joints and failing parts (healthy by default).
    pub board: crate::board::Board,
    pub video: VideoState,
    renderer: Renderer,
    pub fb: Vec<u32>,
    pub adb: Adb,
    pub rtc: Rtc,
    pub sound: Sound,
    pub scc: Scc,
    /// The modem on the SCC's channel A (the modem port), when the machine
    /// has one (off by default: design honeycrisp-modem, Consequences).
    pub modem: Option<crate::modem::Modem>,
    pub iwm: Iwm,
    pub ticks: u64,
    line_start: u64,
    scc_ticks: u64,
    next_second: u64,
    /// Last cycle ended on a Mega II boundary (slow clock running).
    synced: bool,
    next_refresh: u64,
    sound_ticks: u64,
    pub line: usize,
    pub frame: u64,
    pub frame_done: bool,
    /// $C036 CYAREG.
    pub cyareg: u8,
    /// $C041 INTEN.
    inten: u8,
    /// $C046 interrupt flags (bit 4 quarter-second, bit 3 VBL).
    intflags: u8,
    /// $C023 VGC interrupt enables (bits 2,1) and flags (bits 6,5).
    vgc_ie: u8,
    vgc_flags: u8,
    rtc_ctl: u8,
    pdl_trigger: u64,
    pub paddles: [u8; 4],
    pub buttons: [bool; 4],
    /// $C031: bit 7 head select, bit 6 3.5" drive enable (bits 0-5
    /// unused, read 0; reset clears it: lead #19, HW Ref ch. 7).
    pub diskreg: u8,
    /// When Some, every I/O access is logged as (addr, written value or None, value read).
    pub io_log: Option<Vec<(u16, Option<u8>, u8)>>,
    /// $C037 DMA bank: A16-A23 for slot DMA cycles. NOT-FROM-SCHEMATIC [GK, unverified].
    pub dma_bank: u8,
    /// Bus cycles taken by slot DMA.
    pub dma_cycles: u64,
    /// Peripheral cards, indexed by slot number (0 unused).
    pub slots: [Option<Card>; 8],
    /// An accelerator card between the CPU and the FPI (docs/design/
    /// accelerators.md). None = the stock machine: every cycle is `charge`.
    pub accel: Option<Box<dyn Accelerator>>,
    /// With a card: the tick the motherboard bus is next free (the end of
    /// the last FPI cycle, posted or not), and the posted writes in flight.
    bus_free_at: u64,
    posted: std::collections::VecDeque<u64>,
}

/// In `System::disk_catalog`'s text, a library card's first line starts
/// with this, then its path; the card's lines follow.
pub const CARD_MARK: &str = "\u{1}CARD ";

impl System {
    /// A drive is running (the Pythia's `wait` doesn't end on a pause
    /// while one does): the IWM's enable line, which drops when the
    /// software stops the drive. A 3.5" drive's own motor flag stays up
    /// once GS/OS has used it, so it isn't the signal (mailbox #92).
    /// NOT-FROM-SCHEMATIC: the emulator's signal.
    pub fn drive_busy(&self) -> bool {
        self.iwm.motor_on()
    }

    pub fn new(rom: Vec<u8>, ram_banks: usize) -> Self {
        System {
            mem: Memory::new(ram_banks, rom),
            board: Default::default(),
            video: VideoState::default(),
            renderer: Renderer::default(),
            fb: vec![0; FB_W * FB_H],
            adb: Adb::new(),
            rtc: Rtc::default(),
            sound: Sound::default(),
            scc: Scc::new(),
            modem: None,
            iwm: Iwm::default(),
            ticks: 0,
            line_start: 0,
            scc_ticks: 0,
            next_second: TICKS_PER_1SEC,
            synced: false,
            next_refresh: 0,
            sound_ticks: 0,
            line: 0,
            frame: 0,
            frame_done: false,
            cyareg: 0x80,
            inten: 0,
            intflags: 0,
            vgc_ie: 0,
            vgc_flags: 0,
            rtc_ctl: 0,
            pdl_trigger: 0,
            paddles: [128; 4],
            buttons: [false; 4],
            diskreg: 0,
            io_log: None,
            slots: Default::default(),
            dma_cycles: 0,
            dma_bank: 0,
            accel: None,
            bus_free_at: 0,
            posted: Default::default(),
        }
    }

    /// Plug `card` into slot `n` (1-7). The card sees power-on reset. A
    /// slot that already holds a card is refused, never replaced (scsi
    /// mailbox #5): every front end reports this one error.
    pub fn insert_card(&mut self, n: usize, mut card: Card) -> Result<(), String> {
        if !(1..=7).contains(&n) {
            return Err(format!("there is no slot {n}: slots are 1-7"));
        }
        if self.slots[n].is_some() {
            return Err(format!("slot {n} already holds a card"));
        }
        card.reset();
        self.slots[n] = Some(card);
        self.mem.slot_cards |= 1 << n;
        Ok(())
    }

    /// Take slot `n`'s card out (a swap is a remove, then an insert).
    pub fn remove_card(&mut self, n: usize) -> Option<Card> {
        let card = self.slots.get_mut(n)?.take()?;
        self.mem.slot_cards &= !(1 << n);
        if self.mem.c8_owner == Some(n as u8) { self.mem.c8_owner = None; }
        Some(card)
    }

    /// Slot n for a $C090-$C0FF address, if its card is selected.
    fn devsel_slot(&self, a: u16) -> Option<usize> {
        let n = ((a >> 4) & 0x7) as u8;
        (a >= 0xC090 && self.mem.card_selected(n)).then_some(n as usize)
    }

    /// What the display shows now, as `slot::vmode` bits.
    pub fn video_mode(&self) -> u8 {
        use crate::slot::vmode::*;
        let v = &self.video;
        let mut m = 0;
        if v.newvideo & 0x80 != 0 { return SHR; }
        if v.text { m |= TEXT; }
        if v.mixed { m |= MIXED; }
        if v.col80 { m |= COL80; }
        if v.page2 && !v.store80 { m |= PAGE2; }
        if v.hires && !v.text { m |= HIRES; }
        if v.dhires && v.col80 && !v.text { m |= DHIRES; }
        m
    }

    /// Give each card's pending DMA cycles the bus. Each is a Mega II cycle
    /// the CPU waits out.
    fn service_dma(&mut self) {
        if self.mem.slot_cards == 0 { return; }
        for n in 1..8 {
            while let Some(req) = self.slots[n].as_mut().and_then(|c| c.dma()) {
                // The card drives the slot bus; it reaches the system through the 245.
                let data = self.board.slot(req.data);
                self.dma_write((self.dma_bank as u32) << 16 | req.addr as u32, data);
            }
        }
    }

    /// Fit the board with `profile`'s faults, at the current time.
    pub fn set_board(&mut self, profile: &crate::board::Profile) {
        self.board = crate::board::Board::new(profile);
        if self.board.battery_dead() { self.rtc.lose_power(profile.seed.unwrap_or(0)); }
        self.board.update(self.ticks as f32 / crate::timing::TICKS_PER_SECOND as f32);
    }

    pub(crate) fn dma_write(&mut self, addr: u32, val: u8) {
        if self.accel.is_some() {
            // The FPI's cycle on the card's bus model too: it waits for a
            // posted write, and the bus is busy until it ends (#18).
            self.motherboard(true);
        } else {
            self.charge(true);
        }
        self.dma_cycles += 1;
        let t = self.mem.decode(addr, true);
        self.mem.cx_touch(addr);
        match t {
            Target::Fast(o) => {
                if self.board.fast_faulty() { self.board.fast_write(&mut self.mem.fast, o, val); } else { self.mem.fast[self.board.fast_addr(o) as usize] = val; }
                if let Some(s) = self.mem.shadow_target(o) { self.board.slow_write(&mut self.mem.slow, s, val); }
            }
            Target::Slow(o) => self.board.slow_write(&mut self.mem.slow, o, val),
            Target::Io(a) => {
                if let Some(l) = &mut self.io_log { l.push((a, Some(val), 0)); }
                self.io_write(a, val);
            }
            Target::Slot(n, a) => { self.slot_access(n, a, Some(val)); }
            Target::Rom(_) | Target::None => {}
        }
        if let Some(c) = self.accel.as_mut() { c.dma_write(addr, &t, val); }
    }

    /// One bus cycle to a card's /IOSEL or /IOSTROBE space.
    fn slot_access(&mut self, n: u8, a: u16, write: Option<u8>) -> u8 {
        let now = self.ticks;
        let write = write.map(|v| self.board.slot(v));
        let Some(card) = self.slots[n as usize].as_mut() else { return 0 };
        let v = if a < 0xC800 { card.iosel(a as u8, write, now) } else { card.iostrobe(a & 0x7FF, write, now) };
        if write.is_some() { v } else { self.board.slot(v) }
    }

    /// /RESET: soft switches back to power-up state; RAM survives.
    pub fn reset(&mut self) {
        let shadow = 0x08; // NOT-FROM-SCHEMATIC: SHR shadowing off at reset.
        self.mem.map = Default::default();
        self.mem.map.lc_bank2 = true;
        self.mem.map.shadow = shadow;
        self.video = VideoState::default();
        self.cyareg = 0x80;
        self.inten = 0;
        self.intflags = 0;
        self.vgc_ie = 0;
        self.vgc_flags = 0;
        self.iwm.reset();
        self.diskreg = 0; // reset clears $C031's two bits (HW Ref ch. 7), as Iwm::reset does sel35 and SEL
        self.mem.c8_owner = None;
        for card in self.slots.iter_mut().flatten() { card.reset(); }
        if let Some(m) = self.modem.as_mut() { m.power_cycle("reset"); }
        if let Some(c) = self.accel.as_mut() { c.reset(false); }
    }

    /// Mega II 1 MHz cycles since power-on (65 per line, the last one stretched).
    pub fn mega2_cycles(&self) -> u64 {
        (self.line_start / TICKS_LINE) * 65 + ((self.ticks - self.line_start) / TICKS_SLOW).min(64)
    }

    fn fast_mode(&self) -> bool {
        // Disk motor detect bits slow the machine while a slot 4-7 drive spins.
        self.cyareg & 0x80 != 0 && !(self.iwm.motor_on() && !self.iwm.sel35 && self.cyareg & 0x04 != 0)
    }

    /// Next Mega II 1 MHz cycle boundary at or after `t`. A line is 64
    /// cycles of 14 ticks and one stretched cycle of 16.
    fn next_boundary(&self, t: u64) -> u64 {
        let mut ls = self.line_start;
        while t >= ls + TICKS_LINE { ls += TICKS_LINE; }
        let k = (t - ls).div_ceil(TICKS_SLOW);
        if k > 64 { ls + TICKS_LINE } else { ls + k * TICKS_SLOW }
    }

    /// Advance time by one CPU cycle.
    ///
    /// The FPI has only 14M and STRETCH.L (sheet 1), not PH0, so it keeps
    /// the 1 MHz phase itself: 14 ticks per cycle, the 65th stretched to 16.
    /// Slow cycles run in step with that phase. Coming from the fast clock,
    /// the FPI spends one fast cycle decoding M2SEL before it can join the
    /// next 1 MHz cycle; back-to-back slow cycles cost exactly one 1 MHz
    /// cycle. Fast cycles lose one cycle to DRAM refresh every REFRESH_TICKS
    /// (datasheet minimum); a refresh due during a slow cycle is hidden.
    ///
    /// Checked, not fitted: the Diagnostic 3.0 speed loops (8 or 9 fast
    /// cycles + 1 Mega II read) must snap to 5 Mega II cycles, which bounds
    /// the setup to 3..=11 ticks. NOT-FROM-SCHEMATIC: the 14M/5 fast clock
    /// and the one-fast-cycle setup are FPI internals.
    fn charge(&mut self, slow: bool) {
        self.ticks = self.fpi_cycle(self.ticks, slow);
        self.catch_up_lines();
    }

    /// One FPI cycle starting at `t`: the tick it ends on. Moves the FPI's
    /// own state (1 MHz sync, refresh), not `ticks`, so a card's posted
    /// write can run it in the background.
    fn fpi_cycle(&mut self, mut t: u64, slow: bool) -> u64 {
        if slow || !self.fast_mode() {
            let start = if self.synced { t } else { t + SYNC_SETUP };
            let b = self.next_boundary(start);
            t = self.next_boundary(b + 1);
            self.synced = true;
            if t >= self.next_refresh { self.next_refresh = t + REFRESH_TICKS; }
        } else {
            if t >= self.next_refresh {
                t += TICKS_FAST;
                self.next_refresh = t + REFRESH_TICKS;
            }
            t += TICKS_FAST;
            self.synced = false;
        }
        t
    }

    /// When a motherboard cycle the CPU asks for at `at` can start: after
    /// any posted write still on the bus. If the bus sat idle in between
    /// (the CPU ran from the card), the FPI has left the 1 MHz phase, and
    /// refreshes that fell due in the gap ran there, hidden.
    /// NOT-FROM-SCHEMATIC [INF]: the FPI refreshing in bus idle time is
    /// how stock hides a refresh in a slow cycle; the gap rule is ours.
    fn bus_start(&mut self, at: u64) -> u64 {
        if self.bus_free_at >= at { return self.bus_free_at; }
        self.synced = false;
        let mut due = self.next_refresh.max(self.bus_free_at);
        while due + TICKS_FAST <= at {
            self.next_refresh = due + TICKS_FAST + REFRESH_TICKS;
            due = self.next_refresh;
        }
        at
    }

    /// Run `end_line` for every line `ticks` has passed: the one place
    /// device time follows CPU time, for stock and card cycles alike.
    fn catch_up_lines(&mut self) {
        while self.ticks >= self.line_start + TICKS_LINE {
            self.end_line();
        }
    }

    /// One CPU cycle through the accelerator seam. With no card this is
    /// `charge(slow)` and nothing else, so stock timing is unchanged.
    fn spend(&mut self, kind: Kind, addr: u32, target: Target, slow: bool) {
        if self.accel.is_none() { return self.charge(slow); }
        let now = self.ticks;
        while self.posted.front().is_some_and(|&e| e <= now) { self.posted.pop_front(); }
        let bus = BusState { now, fpi_fast: self.fast_mode(), posted: self.posted.len(), oldest_posted: self.posted.front().copied().unwrap_or(now) };
        let access = Access { kind, addr, target, slow };
        let Some(card) = self.accel.as_mut() else { unreachable!() };
        match card.cycle(access, &bus) {
            Spend::Transparent => self.motherboard(slow),
            Spend::Card { until } => {
                debug_assert!(until >= self.ticks, "a card cycle can't end before it starts");
                self.ticks = until.max(self.ticks);
                self.catch_up_lines();
            }
            Spend::Motherboard { slow } => {
                self.motherboard(slow);
                if let Some(c) = self.accel.as_mut() { self.ticks = c.resync(self.ticks); }
                self.catch_up_lines();
            }
            Spend::Posted { slow, until } => {
                let start = self.bus_start(self.ticks);
                let end = self.fpi_cycle(start, slow);
                self.bus_free_at = end;
                self.posted.push_back(end);
                self.ticks = until.max(self.ticks);
                self.catch_up_lines();
            }
        }
    }

    /// A motherboard cycle the CPU waits out, after the bus is free.
    fn motherboard(&mut self, slow: bool) {
        let start = self.bus_start(self.ticks);
        if start > self.ticks {
            self.ticks = start;
            self.catch_up_lines();
        }
        self.charge(slow);
        self.bus_free_at = self.ticks;
        self.posted.clear();
    }

    /// The card answers a CPU read itself (`Accelerator::read`): the value,
    /// with the cycle spent. None (and nothing spent) lets the stock path run.
    fn card_read(&mut self, addr: u32, t: Target, kind: Kind) -> Option<u8> {
        let now = self.ticks;
        let v = self.accel.as_mut()?.read(addr, &t, kind, now)?;
        let slow = matches!(t, Target::Slot(..) | Target::Slow(_) | Target::Io(_));
        self.spend(kind, addr, t, slow);
        if let (Target::Io(a), Some(l)) = (t, &mut self.io_log) { l.push((a, None, v)); }
        Some(v)
    }

    /// `card_read` for writes: true if the card took it.
    fn card_write(&mut self, addr: u32, t: Target, val: u8) -> bool {
        let now = self.ticks;
        if !self.accel.as_mut().is_some_and(|c| c.write(addr, &t, val, now)) { return false; }
        let slow = match t {
            Target::Slot(..) | Target::Slow(_) | Target::Io(_) => true,
            Target::Fast(o) => self.mem.shadow_target(o).is_some(),
            _ => false,
        };
        self.spend(Kind::Write, addr, t, slow);
        if let (Target::Io(a), Some(l)) = (t, &mut self.io_log) { l.push((a, Some(val), 0)); }
        true
    }


    fn end_line(&mut self) {
        if self.board.slow_faulty() {
            let view = crate::board::Faulted { slow: &self.mem.slow, board: &self.board };
            self.renderer.line(&self.video, &view, self.line, self.frame, &mut self.fb);
        } else {
            self.renderer.line(&self.video, &self.mem.slow[..], self.line, self.frame, &mut self.fb);
        }
        self.line_start += TICKS_LINE;
        if !self.board.healthy() {
            self.board.update(self.line_start as f32 / crate::timing::TICKS_PER_SECOND as f32);
        }
        let elapsed = self.line_start - self.sound_ticks;
        self.sound.advance(elapsed);
        self.iwm.advance(elapsed);
        self.adb.now = self.line_start;
        self.sync_scc();
        let now = self.ticks;
        if let Some(m) = self.modem.as_mut() { m.step(&mut self.scc.a, now); }
        for card in self.slots.iter_mut().flatten() { card.tick(now); }
        self.sound_ticks = self.line_start;
        // The clock chip's 1SEC pulse: advances the clock and sets the VGC
        // one-second interrupt flag (sheet 3).
        if self.line_start >= self.next_second {
            self.next_second += TICKS_PER_1SEC;
            self.rtc.tick();
            self.vgc_flags |= 0x40;
        }
        self.line += 1;
        if self.line == VBL_LINE {
            self.intflags |= 0x08;
        }
        if self.line == LINES {
            self.line = 0;
            self.frame += 1;
            self.frame_done = true;
            if !self.board.healthy() { self.board.decay(&mut self.mem.slow, self.frame); }
            if self.frame % 15 == 0 { self.intflags |= 0x10; }
            // The VGC's dead output bits, before anyone sees the frame.
            if self.board.vgc_faulty() { self.board.vgc(&mut self.fb); }
            // Vision tap (pull-based): copy the finished frame only to cards
            // that ask, so an idle card costs nothing on the hot path.
            let mode = self.video_mode();
            let busy = self.drive_busy();
            for card in self.slots.iter_mut().flatten() {
                card.drive_busy(busy);
                if card.wants_frame() {
                    card.video_mode(mode);
                    card.video_frame(&self.fb, FB_W, FB_H);
                }
            }
            // Catalog tap, also pull-based: read only when an agent asks.
            if self.slots.iter().flatten().any(|c| c.wants_catalog()) {
                let text = self.disk_catalog();
                for card in self.slots.iter_mut().flatten() {
                    if card.wants_catalog() { card.disk_catalog(&text); }
                }
            }
            // Picture tap: the super hi-res screen as text, for a look.
            if self.slots.iter().flatten().any(|c| c.wants_picture()) {
                let text = if self.video.newvideo & 0x80 != 0 {
                    crate::slot::pythia::picture::text_picture(&self.mem.slow[0x1_2000..0x1_A000])
                } else {
                    String::new()
                };
                for card in self.slots.iter_mut().flatten() {
                    if card.wants_picture() { card.screen_picture(&text); }
                }
            }
            // Text tap: the text screen, for an agent's look at a running program.
            if self.slots.iter().flatten().any(|c| c.wants_text()) {
                let text = self.text_screen().join("\n");
                for card in self.slots.iter_mut().flatten() {
                    if card.wants_text() { card.screen_text(&text); }
                }
            }
            // Live tap (docs/design/agent-live-keys.md): a driven program a card
            // holds open keeps its clock at 0, and gets the agent's next key when
            // the type-ahead queue is empty, so it never holds more than one.
            // Written directly to bank 0, as a bus write follows RAMWRT; only the
            // producer's tail, so nothing races KEYIN, which owns the head.
            let holds_exec = self.mem.fast.len() > crate::rom::PY_TICKS as usize + 1; // (Threadsnake's RAM)
            if holds_exec && self.slots.iter().flatten().any(|c| c.wants_live()) {
                use crate::rom::{KEYQ_BUF, KEYQ_HEAD, KEYQ_LEN, KEYQ_TAIL, PY_INEXEC, PY_TICKS, RH_NOH};
                let inexec = u16::from_le_bytes([self.mem.fast[PY_INEXEC as usize], self.mem.fast[PY_INEXEC as usize + 1]]);
                let driven = inexec == 2;
                if driven && !self.slots.iter().flatten().any(|c| c.wants_stop()) {
                    self.mem.fast[PY_TICKS as usize..PY_TICKS as usize + 2].fill(0);
                }
                let (head, tail) = (self.mem.fast[KEYQ_HEAD as usize], self.mem.fast[KEYQ_TAIL as usize]);
                let mut unread = head != tail;
                if driven && !unread {
                    if let Some(k) = self.slots.iter_mut().flatten().find_map(|c| c.next_key()) {
                        self.mem.fast[(KEYQ_BUF + tail as u16) as usize] = k;
                        self.mem.fast[KEYQ_TAIL as usize] = ((tail as u16 + 1) & (KEYQ_LEN - 1)) as u8;
                        unread = true;
                    }
                }
                let status = crate::slot::LiveStatus { running: driven, in_input: driven && self.mem.fast[RH_NOH as usize] != 0, key_unread: unread };
                for card in self.slots.iter_mut().flatten() { card.live_status(&status); }
            }
            // Stop tap (Pythia's run): the agent's EXEC, if its code runs,
            // gets the ROM's own timeout at its next frame (rom::PY_TICKS).
            if self.slots.iter().flatten().any(|c| c.wants_stop()) {
                let word = |m: &Vec<u8>, a: u32| m.get(a as usize..a as usize + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                let running = word(&self.mem.fast, crate::rom::PY_INEXEC) != 0;
                if running {
                    let t = crate::rom::PY_TICKS as usize;
                    self.mem.fast[t..t + 2].copy_from_slice(&(crate::rom::PY_LIMIT - 1).to_le_bytes());
                }
                for card in self.slots.iter_mut().flatten() {
                    if card.wants_stop() { card.code_stopped(running); }
                }
            }

        }
        // Scanline interrupt fires as the VGC starts a line whose SCB has bit 6.
        if self.line < 200 && self.video.newvideo & 0x80 != 0
            && crate::board::SlowRam::at(&crate::board::Faulted { slow: &self.mem.slow, board: &self.board }, 0x1_9D00 + self.line) & 0x40 != 0 {
            self.vgc_flags |= 0x20;
        }
    }

    /// What each drive holds, a line a drive with a disk: its kind and
    /// number, then `prodos::catalog` (or that it isn't ProDOS).
    /// After them, each library card on the disks (`prodos::cards`): a
    /// line `CARD_MARK` + its path, then its text (deck, lead #L2).
    pub fn disk_catalog(&mut self) -> String {
        let mut lines = Vec::new();
        let mut cards = Vec::new();
        for i in 0..2 {
            for (kind, img) in [("3.5\"", self.iwm.drives35[i].disk.as_mut().map(|d| d.to_image())),
                                ("5.25\"", self.iwm.disks[i].as_ref().map(|d| d.to_image()))] {
                let Some(img) = img else { continue };
                let what = crate::prodos::catalog(&img).unwrap_or_else(|| "a disk that isn't ProDOS".into());
                lines.push(format!("{kind} drive {}: {what}", i + 1));
                cards.extend(crate::prodos::cards(&img));
            }
        }
        // The hard disks' ProDOS partitions too (Maddy, 2026-10-26: the
        // agent had to stumble on /HD1).
        if let Some(card) = self.slots.iter_mut().flatten().find_map(|c| c.as_any_mut()?.downcast_mut::<crate::slot::scsi::ScsiCard>()) {
            let (l, c) = card.catalog();
            lines.extend(l);
            cards.extend(c);
        }
        if lines.is_empty() { return "no disk in any drive".into(); }
        for (path, text) in cards {
            lines.push(format!("{CARD_MARK}{path}"));
            lines.extend(text.lines().map(str::to_string));
        }
        lines.join("\n")
    }

    /// Bring the SCC up to the current cycle (its timing is finer than a line).
    /// The 40-column text screen as 24 lines of ASCII.
    pub fn text_screen(&self) -> Vec<String> {
        (0..24).map(|r| {
            let base = crate::video::text_addr(false, r);
            self.mem.slow[base..base + 40].iter().map(|&b| {
                let c = b & 0x7F;
                (if c < 0x20 { c + 0x40 } else { c }) as char
            }).collect()
        }).collect()
    }

    fn sync_scc(&mut self) {
        let d = self.ticks - self.scc_ticks;
        self.scc.advance(d);
        self.scc_ticks = self.ticks;
    }

    fn vgc_pending(&self) -> bool {
        self.vgc_flags & (self.vgc_ie << 4) & 0x60 != 0
    }

    pub fn irq_line(&self) -> bool {
        self.intflags & self.inten & 0x18 != 0
            || self.vgc_pending()
            || self.adb.irq()
            || self.sound.irq()
            || self.scc.irq()
            || self.slots.iter().flatten().any(|c| c.irq())
    }

    /// Vertical / horizontal counters: v runs $FA-$1FF, line 0 = $100.
    fn counters(&self) -> (u16, u8) {
        let v = if self.line < 0x100 { 0x100 + self.line as u16 } else { 0xFA + (self.line - 0x100) as u16 };
        let c = ((self.ticks - self.line_start) / TICKS_SLOW).min(64) as u8;
        (v, if c == 0 { 0 } else { 0x3F + c })
    }

    fn flag(b: bool) -> u8 {
        if b { 0x80 } else { 0 }
    }

    fn switch(&mut self, a: u16) {
        let on = a & 1 == 1;
        match a {
            0xC050 | 0xC051 => self.video.text = on,
            0xC052 | 0xC053 => self.video.mixed = on,
            0xC054 | 0xC055 => { self.video.page2 = on; self.mem.map.page2 = on; }
            0xC056 | 0xC057 => { self.video.hires = on; self.mem.map.hires = on; }
            0xC05E | 0xC05F => self.video.dhires = !on,
            0xC030 => self.sound.toggle_speaker(),
            0xC070 => self.pdl_trigger = self.ticks,
            0xC080..=0xC08F => {}
            _ => {}
        }
    }

    pub fn io_read(&mut self, a: u16) -> u8 {
        if let Some(n) = self.devsel_slot(a) {
            let now = self.ticks;
            let v = self.slots[n].as_mut().map_or(0, |c| c.devsel((a & 0xF) as u8, None, now));
            return self.board.slot(v);
        }
        let kbd = self.adb.kbd & 0x7F;
        let m = &self.mem.map;
        let v = &self.video;
        match a {
            0xC000..=0xC00F => self.adb.kbd,
            0xC010 => self.adb.read_c010(),
            0xC011 => Self::flag(m.lc_bank2) | kbd,
            0xC012 => Self::flag(m.lc_read_ram) | kbd,
            0xC013 => Self::flag(m.ramrd) | kbd,
            0xC014 => Self::flag(m.ramwrt) | kbd,
            0xC015 => Self::flag(m.intcxrom) | kbd,
            0xC016 => Self::flag(m.altzp) | kbd,
            0xC017 => Self::flag(m.slotc3rom) | kbd,
            0xC018 => Self::flag(m.store80) | kbd,
            // NOT-FROM-SCHEMATIC: on the IIgs bit 7 is high *during* VBL.
            0xC019 => Self::flag(self.line >= VBL_LINE) | kbd,
            0xC01A => Self::flag(v.text) | kbd,
            0xC01B => Self::flag(v.mixed) | kbd,
            0xC01C => Self::flag(v.page2) | kbd,
            0xC01D => Self::flag(v.hires) | kbd,
            0xC01E => Self::flag(v.altchar) | kbd,
            0xC01F => Self::flag(v.col80) | kbd,
            0xC021 => Self::flag(v.mono),
            0xC022 => v.tbcolor,
            0xC023 => Self::flag(self.vgc_pending()) | (self.vgc_flags & 0x60) | (self.vgc_ie & 0x06),
            0xC024 => self.adb.read_mouse(),
            0xC025 => self.adb.modifiers,
            0xC026 => { self.adb.now = self.ticks; self.adb.read_data() }
            0xC027 => { self.adb.now = self.ticks; self.adb.status() }
            0xC029 => v.newvideo,
            0xC02D => self.mem.slotromsel,
            0xC02E => (self.counters().0 >> 1) as u8,
            0xC02F => { let (vc, h) = self.counters(); ((vc & 1) as u8) << 7 | h }
            0xC030 => { self.sound.toggle_speaker(); 0 }
            0xC031 => self.diskreg & 0xC0, // bits 0-5 unused, read 0 (HW Ref ch. 7)
            0xC033 => self.rtc.data,
            0xC034 => (self.rtc_ctl & 0x60) | v.border,
            0xC035 => m.shadow,
            0xC036 => self.cyareg,
            0xC037 => self.dma_bank,
            0xC038..=0xC03B => { self.sync_scc(); self.scc.read(a) }
            0xC03C => self.sound.ctl,
            0xC03D => self.sound.read_data(),
            0xC03E => self.sound.addr as u8,
            0xC03F => (self.sound.addr >> 8) as u8,
            0xC041 => self.inten,
            0xC046 => {
                // NOT-FROM-SCHEMATIC: bit 7 = ADB mouse button down.
                Self::flag(self.adb.mouse_button()) | (self.intflags & 0x18) | self.irq_line() as u8
            }
            0xC060 => Self::flag(self.buttons[3]),
            0xC061 => Self::flag(self.buttons[0] || self.adb.modifiers & 0x80 != 0),
            0xC062 => Self::flag(self.buttons[1] || self.adb.modifiers & 0x40 != 0),
            0xC063 => Self::flag(!self.buttons[2]),
            0xC064..=0xC067 => {
                // NE558 one-shot started by $C070: t = (pot + 100 ohm) * 0.022 uF.
                Self::flag(self.ticks - self.pdl_trigger < paddle_ticks(self.paddles[(a & 3) as usize]))
            }
            0xC068 => self.mem.state_reg(),
            // NOT-FROM-SCHEMATIC: $C071-$C07F read ROM: the interrupt entry
            // stubs that the bank $FF vectors point at.
            0xC071..=0xC07F => {
                let off = self.mem.rom.len() - 0x1_0000 + a as usize;
                self.mem.rom[off]
            }
            0xC080..=0xC08F => { self.mem.lc_access(a, false); 0 }
            0xC0E0..=0xC0EF => self.iwm.access(a, None, self.ticks),
            _ => { self.switch(a); 0 }
        }
    }

    pub fn io_write(&mut self, a: u16, val: u8) {
        if let Some(n) = self.devsel_slot(a) {
            let now = self.ticks;
            let val = self.board.slot(val);
            if let Some(c) = self.slots[n].as_mut() { c.devsel((a & 0xF) as u8, Some(val), now); }
            return;
        }
        let m = &mut self.mem.map;
        let on = a & 1 == 1;
        match a {
            0xC000 | 0xC001 => { m.store80 = on; self.video.store80 = on; }
            0xC002 | 0xC003 => m.ramrd = on,
            0xC004 | 0xC005 => m.ramwrt = on,
            0xC006 | 0xC007 => m.intcxrom = on,
            0xC008 | 0xC009 => m.altzp = on,
            0xC00A | 0xC00B => m.slotc3rom = on,
            0xC00C | 0xC00D => self.video.col80 = on,
            0xC00E | 0xC00F => self.video.altchar = on,
            0xC010 => self.adb.clear_strobe(),
            0xC021 => self.video.mono = val & 0x80 != 0,
            0xC022 => self.video.tbcolor = val,
            0xC023 => self.vgc_ie = val & 0x06,
            0xC026 => { self.adb.now = self.ticks; self.adb.write_data(val) }
            0xC027 => self.adb.write_status(val),
            0xC029 => self.video.newvideo = val,
            0xC02D => self.mem.slotromsel = val,
            0xC031 => {
                self.diskreg = val;
                self.iwm.set_diskreg(val);
            }
            0xC032 => {
                if val & 0x20 == 0 { self.vgc_flags &= !0x20; }
                if val & 0x40 == 0 { self.vgc_flags &= !0x40; }
            }
            0xC033 => self.rtc.data = val,
            0xC034 => {
                self.video.border = val & 0x0F;
                self.rtc_ctl = val & 0x60;
                self.rtc.control(val);
            }
            0xC035 => m.shadow = val,
            0xC036 => { self.cyareg = val; m.shadow_all = val & 0x10 != 0; }
            0xC037 => self.dma_bank = val,
            0xC038..=0xC03B => { self.sync_scc(); self.scc.write(a, val) }
            0xC03C => self.sound.ctl = val,
            0xC03D => self.sound.write_data(val),
            0xC03E => self.sound.addr = (self.sound.addr & 0xFF00) | val as u16,
            0xC03F => self.sound.addr = (self.sound.addr & 0x00FF) | (val as u16) << 8,
            0xC041 => self.inten = val & 0x1F,
            0xC047 => self.intflags &= !0x18,
            0xC068 => {
                self.mem.set_state_reg(val);
                self.video.page2 = val & 0x40 != 0;
            }
            0xC080..=0xC08F => self.mem.lc_access(a, true),
            0xC0E0..=0xC0EF => { self.iwm.access(a, Some(val), self.ticks); }
            _ => self.switch(a),
        }
    }
}

impl Bus for System {
    fn read(&mut self, addr: u32) -> u8 {
        let t = self.mem.decode(addr, false);
        self.mem.cx_touch(addr);
        if self.accel.is_some() {
            if let Some(v) = self.card_read(addr, t, Kind::Read) { return v; }
        }
        match t {
            Target::Slot(n, a) => { self.spend(Kind::Read, addr, t, true); self.slot_access(n, a, None) }
            Target::Fast(o) => {
                self.spend(Kind::Read, addr, t, false);
                if self.board.fast_faulty() { self.board.fast_read(&self.mem.fast, o) } else { self.mem.fast[self.board.fast_addr(o) as usize] }
            }
            Target::Slow(o) => { self.spend(Kind::Read, addr, t, true); self.board.slow_read(&self.mem.slow, o) }
            Target::Rom(o) => {
                self.spend(Kind::Read, addr, t, false);
                if self.board.rom_faulty() { self.board.rom_read(&self.mem.rom, o) } else { self.mem.rom[o as usize % self.mem.rom.len()] }
            }
            Target::Io(a) => {
                self.spend(Kind::Read, addr, t, true);
                let v = self.io_read(a);
                if let Some(l) = &mut self.io_log { l.push((a, None, v)); }
                v
            }
            Target::None => { self.spend(Kind::Read, addr, t, false); 0 }
        }
    }

    fn write(&mut self, addr: u32, val: u8) {
        let t = self.mem.decode(addr, true);
        self.mem.cx_touch(addr);
        if self.accel.is_some() && self.card_write(addr, t, val) { return; }
        match t {
            Target::Slot(n, a) => { self.spend(Kind::Write, addr, t, true); self.slot_access(n, a, Some(val)); }
            Target::Fast(o) => {
                if self.board.fast_faulty() { self.board.fast_write(&mut self.mem.fast, o, val); } else { self.mem.fast[self.board.fast_addr(o) as usize] = val; }
                match self.mem.shadow_target(o) {
                    Some(s) => { self.board.slow_write(&mut self.mem.slow, s, val); self.spend(Kind::Write, addr, t, true); }
                    None => self.spend(Kind::Write, addr, t, false),
                }
            }
            Target::Slow(o) => { self.board.slow_write(&mut self.mem.slow, o, val); self.spend(Kind::Write, addr, t, true); }
            Target::Io(a) => {
                self.spend(Kind::Write, addr, t, true);
                if let Some(l) = &mut self.io_log { l.push((a, Some(val), 0)); }
                self.io_write(a, val);
            }
            Target::Rom(_) | Target::None => self.spend(Kind::Write, addr, t, false),
        }
    }

    /// /VP goes to the FPI (sheet 1): vector pulls always come from the ROM,
    /// whatever the language card or I/O shadowing say about bank $00.
    fn read_vector(&mut self, addr: u32) -> u8 {
        let off = self.mem.rom.len() - 0x1_0000 + (addr & 0xFFFF) as usize;
        let t = Target::Rom(off as u32);
        if self.accel.is_some() {
            if let Some(v) = self.card_read(addr, t, Kind::Vector) { return v; }
        }
        self.spend(Kind::Vector, addr, t, false);
        if self.board.rom_faulty() { self.board.rom_read(&self.mem.rom, off as u32) } else { self.mem.rom[off] }
    }

    fn idle(&mut self, addr: u32) {
        self.spend(Kind::Idle, addr, Target::None, false);
    }

    fn boundary(&mut self) {
        self.service_dma();
    }

    fn irq(&self) -> bool {
        self.irq_line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys() -> System {
        let mut s = System::new(vec![0; 0x2_0000], 2);
        s.reset();
        s
    }

    #[test]
    fn shadowed_write_reaches_mega2_and_costs_a_slow_cycle() {
        let mut s = sys();
        let t = s.ticks;
        s.write(0x00_0400, 0xC1);
        assert_eq!(s.mem.slow[0x400], 0xC1);
        assert!(s.ticks - t >= TICKS_SLOW);
        let t = s.ticks;
        s.write(0x00_0300, 1);
        assert_eq!(s.ticks - t, TICKS_FAST);
    }

    #[test]
    fn slow_mode_makes_every_cycle_1mhz() {
        let mut s = sys();
        s.write(0x00_C036, 0x00);
        let t = s.ticks;
        s.read(0x00_0300);
        assert_eq!(s.ticks - t, TICKS_SLOW);
    }

    #[test]
    fn c031_reads_its_two_bits_and_reset_clears_them() {
        // Lead #19, from the Hardware Reference (ch. 7): $C031's bits 0-5
        // are unused and read 0; reset clears bits 6 and 7.
        let mut s = sys();
        s.write(0xC031, 0xFF);
        assert_eq!(s.read(0xC031), 0xC0);
        assert!(s.iwm.sel35 && s.iwm.head);
        s.reset();
        assert_eq!(s.read(0xC031), 0x00);
        assert!(!s.iwm.sel35 && !s.iwm.head);
    }

    #[test]
    fn video_switches_and_status_reads() {
        let mut s = sys();
        s.read(0x00_C050);
        s.read(0x00_C057);
        assert!(!s.video.text && s.video.hires);
        assert_eq!(s.read(0x00_C01A) & 0x80, 0);
        assert_eq!(s.read(0x00_C01D) & 0x80, 0x80);
        s.write(0x00_C00D, 0);
        assert_eq!(s.read(0xE0_C01F) & 0x80, 0x80);
        s.write(0x00_C029, 0xC1);
        assert_eq!(s.video.newvideo, 0xC1);
    }

    #[test]
    fn keyboard_through_c000_c010() {
        let mut s = sys();
        s.adb.key_down(b'Q');
        assert_eq!(s.read(0x00_C000), 0xD1);
        s.read(0x00_C010);
        assert_eq!(s.read(0x00_C000), 0x51);
    }

    #[test]
    fn vbl_interrupt_raises_irq_when_enabled_and_c047_clears() {
        let mut s = sys();
        s.write(0x00_C041, 0x08);
        while s.line != VBL_LINE { s.idle(0); }
        assert!(s.irq_line());
        assert_eq!(s.read(0x00_C046) & 0x08, 0x08);
        assert_eq!(s.read(0x00_C019) & 0x80, 0x80);
        s.write(0x00_C047, 0);
        assert!(!s.irq_line());
    }

    #[test]
    fn frame_is_262_lines_of_912_ticks() {
        let mut s = sys();
        while !s.frame_done { s.idle(0); }
        assert_eq!(s.line_start, 262 * 912);
    }

    #[test]
    fn scanline_interrupt_from_scb_bit6() {
        let mut s = sys();
        s.write(0xE1_9D00 + 10, 0x40);
        s.write(0x00_C029, 0xC1);
        s.write(0x00_C023, 0x02);
        while s.line != 10 { s.idle(0); }
        assert!(s.irq_line());
        assert_eq!(s.read(0x00_C023) & 0xA0, 0xA0);
        s.write(0x00_C032, 0x00);
        assert!(!s.irq_line());
    }

    #[test]
    fn language_card_switches_via_bus() {
        let mut s = sys();
        s.read(0x00_C083);
        s.read(0x00_C083);
        s.write(0x00_D000, 0x42);
        assert_eq!(s.read(0x00_D000), 0x42);
        assert_eq!(s.read(0x00_C011) & 0x80, 0x80);
        s.read(0x00_C082);
        assert_eq!(s.read(0x00_D000), 0);
    }

    #[test]
    fn c071_to_c07f_read_rom() {
        let mut rom = vec![0u8; 0x2_0000];
        rom[0x1_C074] = 0x5C;
        let mut s = System::new(rom, 2);
        assert_eq!(s.read(0x00_C074), 0x5C);
    }

    #[test]
    fn vector_pulls_bypass_language_card_ram() {
        let mut rom = vec![0u8; 0x2_0000];
        rom[0x1_FFEE] = 0x34;
        let mut s = System::new(rom, 2);
        s.reset();
        s.read(0x00_C08B);
        s.read(0x00_C08B);
        assert_eq!(s.read(0x00_FFEE), 0, "LC RAM visible to ordinary reads");
        assert_eq!(s.read_vector(0x00_FFEE), 0x34);
    }

    #[test]
    fn sound_glu_reaches_wave_ram() {
        let mut s = sys();
        s.write(0x00_C03C, 0x60);
        s.write(0x00_C03E, 0x00);
        s.write(0x00_C03F, 0x10);
        s.write(0x00_C03D, 0x5A);
        assert_eq!(s.sound.ram[0x1000], 0x5A);
    }

    #[test]
    fn the_modem_answers_through_the_modem_port() {
        let mut s = sys();
        s.modem = Some(crate::modem::Modem::new(Box::new(crate::modem::Loopback::default())));
        // A line of time at a time: the clock, then the line's work.
        let lines = |s: &mut System, n: usize| for _ in 0..n {
            s.ticks = s.line_start + TICKS_LINE;
            s.end_line();
        };
        // The guest writes "AT\r" to channel A's data port, a byte at a time.
        for &b in b"AT\r" {
            s.io_write(0xC03B, b);
            lines(&mut s, 20);
        }
        let mut got = Vec::new();
        for _ in 0..2000 {
            lines(&mut s, 1);
            s.io_write(0xC039, 0);
            if s.io_read(0xC039) & 1 != 0 { got.push(s.io_read(0xC03B)); }
        }
        assert_eq!(String::from_utf8_lossy(&got), "AT\r\r\nOK\r\n");
        assert!(s.scc.b.tx.is_empty(), "channel B, the console, untouched");
    }

    /// Mailbox #8 (modem-reviewer): a machine reset power-cycles the modem
    /// from the host: the call is closed (the far end sees FIN), carrier
    /// drops, the log says so, whatever the guest set &D to.
    #[test]
    fn a_reset_hangs_the_modem_up_whatever_and_d_says() {
        use crate::modem::{policy::Policy, tcp::Tcp, Modem};
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let fin = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let f2 = fin.clone();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0u8; 64];
            loop {
                match c.read(&mut b) {
                    Ok(0) | Err(_) => { f2.store(true, std::sync::atomic::Ordering::SeqCst); break; }
                    Ok(n) => { let _ = c.write_all(&b[..n]); }
                }
            }
        });
        let mut s = sys();
        let policy = Policy::default(); // (allow all: #L1/#L2)
        s.modem = Some(Modem::new(Box::new(Tcp::new(policy))));
        let lines = |s: &mut System, n: usize| for _ in 0..n {
            s.ticks = s.line_start + TICKS_LINE;
            s.end_line();
        };
        for &b in format!("AT&D0DT127.0.0.1:{port}\r").as_bytes() {
            s.io_write(0xC03B, b);
            lines(&mut s, 20);
        }
        let t0 = std::time::Instant::now();
        while !s.modem.as_ref().unwrap().connected() {
            assert!(t0.elapsed().as_secs() < 5, "no CONNECT");
            lines(&mut s, 100);
        }
        s.io_write(0xC039, 0x10);
        assert_ne!(s.io_read(0xC039) & 0x08, 0, "DCD up during the call");
        s.reset();
        lines(&mut s, 2);
        s.io_write(0xC039, 0x10);
        assert_eq!(s.io_read(0xC039) & 0x08, 0, "DCD down after the reset");
        let t0 = std::time::Instant::now();
        while !fin.load(std::sync::atomic::Ordering::SeqCst) {
            assert!(t0.elapsed().as_secs() < 5, "the far end never saw the hang-up");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let m = s.modem.as_ref().unwrap();
        assert_eq!(m.log()[0].ended.as_deref(), Some("reset"));
        assert!(!m.connected());
    }

    fn with_board(site: crate::board::Site) -> System {
        use crate::board::{Contact, Fault, Profile};
        let mut s = sys();
        s.set_board(&Profile { version: 1, seed: None, faults: vec![Fault { site, strength: 1.0, contact: Contact::Open }], ..Profile::default() });
        s
    }

    #[test]
    fn a_cracked_slow_ra_line_aliases_slow_ram_for_the_cpu() {
        let mut s = with_board(crate::board::Site::SlowRa { line: 4 });
        s.write(0xE0_3000, 0x11);
        s.write(0xE0_3010, 0x22);
        assert_eq!(s.read(0xE0_3000), s.read(0xE0_3010), "one cell answers both");
        assert_eq!(s.read(0xE0_3000), 0x22);
        // Shadowed writes reach slow RAM through the same lines.
        s.write(0x00_0400, 0xC1);
        assert_eq!(s.read(0xE0_0410), 0xC1);
    }

    #[test]
    fn a_cracked_fast_ra_line_aliases_fast_ram() {
        let mut s = with_board(crate::board::Site::FastRa { line: 2 });
        s.write(0x01_6000, 0x5A);
        assert_eq!(s.read(0x01_6004), 0x5A);
        let mut healthy = sys();
        healthy.write(0x01_6000, 0x5A);
        assert_eq!(healthy.read(0x01_6004), 0x00);
    }

    #[test]
    fn the_screen_shows_what_the_cracked_lines_make_of_slow_ram() {
        let cells = |s: &mut System| {
            s.mem.slow[0x400] = 0xC1; // 'A'
            s.mem.slow[0x401] = 0xA0; // ' '
            s.line = 0;
            s.end_line();
            let row = &s.fb[(crate::video::BORDER_Y) * FB_W..];
            let cell = |c: usize| row[crate::video::BORDER_X + 40 + c * 14..crate::video::BORDER_X + 40 + c * 14 + 14].to_vec();
            (cell(0), cell(1))
        };
        let (a, b) = cells(&mut sys());
        assert_ne!(a, b, "healthy: an A and a space");
        let (a, b) = cells(&mut with_board(crate::board::Site::SlowRa { line: 0 }));
        assert_eq!(a, b, "RA0 open: both cells read the same byte");
    }

    struct Ff;
    impl crate::slot::SlotCard for Ff {
        fn devsel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0xFF }
        fn iosel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0xFF }
        fn iostrobe(&mut self, _: u16, _: Option<u8>, _: u64) -> u8 { 0xFF }
    }

    #[test]
    fn a_cracked_slot_buffer_bit_garbles_card_traffic() {
        let mut s = with_board(crate::board::Site::SlotData { bit: 0 });
        s.insert_card(4, Box::new(Ff)).unwrap();
        s.write(0x00_C02D, 0x10); // slot 4: the card, not internal
        assert_eq!(s.read(0x00_C400), 0xFE, "bit 0 floats at the slot bus's last level");
        assert_eq!(s.read(0x00_C0C0), 0xFE);
    }

    #[test]
    fn a_broken_fast_data_pin_echoes_the_bus() {
        let mut s = with_board(crate::board::Site::FastData { bank: 0, bit: 0 });
        s.write(0x00_6000, 0xFF);
        s.write(0x00_6001, 0x00);
        s.read(0x00_6001);
        assert_eq!(s.read(0x00_6000) & 1, 0, "bit 0 floats at the last level");
    }

    #[test]
    fn a_broken_rom_data_pin_garbles_the_rom_and_the_vectors() {
        let mut s = with_board(crate::board::Site::RomData { bit: 7 });
        let healthy = sys();
        let (a, b) = (s.read(0xFF_FFFC), s.read(0xFF_FFFC));
        assert_eq!(a & 0x80, b & 0x80);
        let _ = healthy;
        // Reads that should differ in bit 7 all come back with the bus's level.
        s.mem.rom[0x1_0000] = 0x80;
        s.mem.rom[0x1_0001] = 0x00;
        s.read(0xFF_0001);
        assert_eq!(s.read(0xFF_0000), 0x00);
        s.mem.rom[0x1_FFFC] = 0x80;
        assert_eq!(s.read_vector(0x00_FFFC) & 0x80, 0x00, "vector pulls come off the same pins");
    }

    #[test]
    fn a_dead_vgc_bit_reaches_the_screen() {
        let mut s = with_board(crate::board::Site::VgcRgb { channel: crate::board::Channel::Blue, bit: 3 });
        s.frame_done = false;
        while !s.frame_done { s.end_line(); }
        assert!(s.fb.iter().all(|p| p & 0x80 == 0), "no blue at weight 8");
        let mut h = sys();
        h.frame_done = false;
        while !h.frame_done { h.end_line(); }
        assert!(h.fb.iter().any(|p| p & 0x80 != 0), "a healthy board shows it");
    }

    #[test]
    fn a_dead_battery_loses_the_clock_and_the_battery_ram() {
        let s = with_board(crate::board::Site::Battery);
        assert!(s.rtc.seconds() < 5, "{}", s.rtc.seconds());
        assert!(s.rtc.bram.iter().any(|&b| b != 0), "garbage, not zeros");
        assert!(sys().rtc.seconds() > 1_000_000, "a good battery keeps the time");
    }

    /// The seam (accelerators U1): a scripted card, so the tests read what
    /// `System` does with each `Spend`.
    #[derive(Default)]
    struct Script {
        seen: Vec<crate::accel::Access>,
        dma: Vec<(u32, Target, u8)>,
        writes_seen: Vec<(u32, u8)>,
    }
    type Shared = std::rc::Rc<std::cell::RefCell<Script>>;

    struct Scripted {
        spend: crate::accel::Spend,
        resync_by: u64,
        log: Shared,
    }

    impl crate::accel::Accelerator for Scripted {
        fn cycle(&mut self, a: crate::accel::Access, bus: &crate::accel::BusState) -> crate::accel::Spend {
            self.log.borrow_mut().seen.push(a);
            match self.spend {
                // Scripted `until` is relative: the card walks forward that many ticks.
                crate::accel::Spend::Card { until } => crate::accel::Spend::Card { until: bus.now + until },
                crate::accel::Spend::Posted { slow, until } => crate::accel::Spend::Posted { slow, until: bus.now + until },
                s => s,
            }
        }
        fn resync(&mut self, now: u64) -> u64 { now + self.resync_by }
        fn read(&mut self, addr: u32, t: &Target, kind: crate::accel::Kind, _: u64) -> Option<u8> {
            match (t, kind) {
                (Target::Io(0xC05B), _) => Some(0x42),
                (_, crate::accel::Kind::Vector) if addr == 0xFFFC => Some(0x99),
                _ if addr >> 16 == 0xBC => Some(0xBC),
                _ => None,
            }
        }
        fn write(&mut self, addr: u32, t: &Target, v: u8, _: u64) -> bool {
            self.log.borrow_mut().writes_seen.push((addr, v));
            matches!(t, Target::Io(0xC05A))
        }
        fn dma_write(&mut self, addr: u32, t: &Target, val: u8) { self.log.borrow_mut().dma.push((addr, *t, val)); }
        fn describe(&self) -> String { "scripted".into() }
        fn as_any(&mut self) -> &mut dyn std::any::Any { self }
    }

    fn with_card(spend: crate::accel::Spend, resync_by: u64) -> (System, Shared) {
        let mut s = sys();
        let log: Shared = Default::default();
        s.accel = Some(Box::new(Scripted { spend, resync_by, log: log.clone() }));
        (s, log)
    }

    #[test]
    fn accel_card_cycles_skip_refresh_and_leave_the_1mhz_phase() {
        use crate::accel::{Access, Kind, Spend};
        let (mut s, log) = with_card(Spend::Transparent, 0);
        s.read(0xE0_2000); // a stock slow cycle first: on the 1 MHz phase
        assert!(s.synced);
        let refresh = s.next_refresh;
        s.accel = Some(Box::new(Scripted { spend: Spend::Card { until: 3 }, resync_by: 0, log: log.clone() }));
        for i in 1..=10u32 {
            let t = s.ticks;
            s.read(0x00_0300 + i);
            assert_eq!(s.ticks, t + 3);
        }
        assert_eq!(s.next_refresh, refresh, "no FPI refresh on card cycles");
        let a = *log.borrow().seen.last().unwrap();
        assert_eq!(a, Access { kind: Kind::Read, addr: 0x00_030A, target: Target::Fast(0x030A), slow: false });
        // The CPU left the 1 MHz phase: the next Mega II cycle pays its
        // setup again, as from a fast cycle.
        let t = s.ticks;
        let want = s.next_boundary(s.next_boundary(t + SYNC_SETUP) + 1);
        s.accel = Some(Box::new(Scripted { spend: Spend::Motherboard { slow: true }, resync_by: 0, log: log.clone() }));
        s.read(0xE0_2000);
        assert_eq!(s.ticks, want);
    }

    #[test]
    fn accel_posted_writes_run_behind_the_cpu() {
        use crate::accel::Spend;
        let (mut s, log) = with_card(Spend::Transparent, 0);
        s.read(0xE0_2000); // on the 1 MHz phase
        let t = s.ticks;
        let slow_end = s.next_boundary(t + 1); // the posted slow write, back to back
        s.accel = Some(Box::new(Scripted { spend: Spend::Posted { slow: true, until: 2 }, resync_by: 0, log: log.clone() }));
        s.write(0x00_0400, 0xC1); // shadowed: a slow FPI cycle
        assert_eq!(s.mem.slow[0x400], 0xC1, "the write lands at once");
        assert_eq!(s.ticks, t + 2, "the CPU goes on");
        assert_eq!(s.bus_free_at, slow_end);
        // The next motherboard cycle waits for the bus, then runs back to
        // back with the posted one (no setup).
        s.accel = Some(Box::new(Scripted { spend: Spend::Motherboard { slow: true }, resync_by: 0, log: log.clone() }));
        s.read(0x00_C030);
        assert_eq!(s.ticks, s.next_boundary(slow_end + 1));
    }

    #[test]
    fn accel_refresh_falls_due_in_bus_idle_time_hidden() {
        use crate::accel::Spend;
        let (mut s, log) = with_card(Spend::Transparent, 0);
        s.read(0x00_0300);
        let refresh = s.next_refresh;
        s.accel = Some(Box::new(Scripted { spend: Spend::Card { until: 3 }, resync_by: 0, log: log.clone() }));
        while s.ticks < refresh + 2 * REFRESH_TICKS { s.read(0x00_0300); }
        s.accel = Some(Box::new(Scripted { spend: Spend::Motherboard { slow: false }, resync_by: 0, log: log.clone() }));
        let t = s.ticks;
        s.read(0x00_0300);
        assert_eq!(s.ticks, t + TICKS_FAST, "no refresh charged: it ran while the bus was idle");
        assert!(s.next_refresh > t);
    }

    #[test]
    fn accel_card_cycles_drive_the_line_clock() {
        use crate::accel::Spend;
        let (mut s, _) = with_card(Spend::Card { until: 3 }, 0);
        for _ in 0..(TICKS_LINE * LINES as u64 * 2 / 3 + 10) { s.read(0x00_0300); }
        assert_eq!(s.frame, 2, "two frames of card cycles end two frames");
    }

    #[test]
    fn accel_sees_each_kind_with_the_decoded_target() {
        use crate::accel::{Access, Kind, Spend};
        let (mut s, log) = with_card(Spend::Transparent, 0);
        s.read(0xE0_2000);
        s.write(0x00_0400, 1); // shadowed text page
        s.write(0x00_0300, 1);
        s.read(0x00_C030);
        s.idle(0x00_1234);
        s.read_vector(0x00_FFEE);
        let got = log.borrow().seen.clone();
        assert_eq!(got, vec![
            Access { kind: Kind::Read, addr: 0xE0_2000, target: Target::Slow(0x2000), slow: true },
            Access { kind: Kind::Write, addr: 0x00_0400, target: Target::Fast(0x0400), slow: true },
            Access { kind: Kind::Write, addr: 0x00_0300, target: Target::Fast(0x0300), slow: false },
            Access { kind: Kind::Read, addr: 0x00_C030, target: Target::Io(0xC030), slow: true },
            Access { kind: Kind::Idle, addr: 0x00_1234, target: Target::None, slow: false },
            Access { kind: Kind::Vector, addr: 0x00_FFEE, target: Target::Rom(0x1_FFEE), slow: false },
        ]);
    }

    #[test]
    fn accel_transparent_is_stock_charge_exactly() {
        use crate::accel::Spend;
        let mut stock = sys();
        let (mut card, _) = with_card(Spend::Transparent, 7);
        for s in [&mut stock, &mut card] {
            for i in 0..5000u32 {
                s.read(0x00_0300 + (i & 0xFF));
                if i % 7 == 0 { s.read(0xE0_2000); }
                if i % 11 == 0 { s.write(0x00_0400, 0); }
                if i == 2500 { s.write(0x00_C036, 0x00); }
            }
        }
        assert_eq!((card.ticks, card.next_refresh, card.synced), (stock.ticks, stock.next_refresh, stock.synced));
    }

    #[test]
    fn accel_motherboard_is_charge_then_resync() {
        use crate::accel::Spend;
        let mut stock = sys();
        let (mut card, _) = with_card(Spend::Motherboard { slow: true }, 2);
        stock.read(0xE0_2000);
        card.read(0xE0_2000);
        assert_eq!(card.ticks, stock.ticks + 2, "the FPI's slow cycle, then the card's edge");
        let (mut card, _) = with_card(Spend::Motherboard { slow: false }, 0);
        let mut stock = sys();
        stock.read(0x00_0300); // stock: a fast cycle (with the first refresh)
        card.read(0xE0_2000); // the card asked for a fast FPI cycle
        assert_eq!(card.ticks, stock.ticks);
    }

    #[test]
    fn accel_answers_reads_takes_writes_and_snoops_dma() {
        use crate::accel::Spend;
        let (mut s, log) = with_card(Spend::Transparent, 0);
        assert_eq!(s.read(0x00_C05B), 0x42, "the card answers $C05B");
        assert_eq!(s.read_vector(0x00_FFFC), 0x99, "and a vector pull");
        assert_eq!(s.read(0xBC_0000), 0xBC, "and its own bank");
        s.mem.fast[0x3000] = 0x77;
        assert_eq!(s.read(0x00_3000), 0x77, "and lets the rest through");
        assert_eq!(log.borrow().seen.len(), 4, "every one of them spent a cycle");
        s.write(0x00_C05A, 0); // taken by the card
        s.write(0x00_C05E, 0); // not taken: AN3 low, DHIRES on
        assert!(s.video.dhires);
        s.write(0x00_C05F, 0);
        assert!(!s.video.dhires);
        assert_eq!(log.borrow().writes_seen, vec![(0x00_C05A, 0), (0x00_C05E, 0), (0x00_C05F, 0)]);
        let cycles = log.borrow().seen.len();
        s.dma_write(0x00_2000, 0x5A);
        assert_eq!(log.borrow().dma, vec![(0x00_2000, Target::Fast(0x2000), 0x5A)], "keyed as the CPU's cycles are");
        assert_eq!(s.mem.fast[0x2000], 0x5A);
        assert_eq!(log.borrow().seen.len(), cycles, "a DMA cycle is the FPI's, not the CPU's");
    }
}

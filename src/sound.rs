//! Sound GLU + Ensoniq ES5503 DOC (sheet 8). The DOC owns 64 KB of wave
//! DRAM; the GLU lets the CPU reach either the DOC registers or that RAM.
//! The DOC is clocked at 7.159 MHz (half of 14M): one oscillator slot per
//! 8 clocks, plus two refresh slots per scan.
//!
//! From the ES5503 datasheet: register map, accumulator/wavetable addressing,
//! oscillator modes, interrupt register. NOT-FROM-SCHEMATIC: the GLU
//! registers $C03C-$C03F.

/// [SCH] The DOC is clocked by 7M through the Sound GLU (sheet 8);
/// [DS] ES5503: each oscillator slot takes 8 clocks.
const TICKS_PER_SLOT: u64 = 8 * crate::timing::TICKS_PER_7M;
pub const OUT_RATE: u32 = 44_100;

/// [SCH] Sheet 8 summing node ahead of the volume stage (UM12): the Mega II
/// SPKR line through SR1 = 470K, the filtered DOC through SR53 = 10K, SR45 =
/// 10K to ground. A source's weight at the node is proportional to 1/R, so
/// the 5 V TTL click lands at (10K/470K) * 5 V / (DOC voice swing) of a
/// full-volume DOC voice. NOT-FROM-SCHEMATIC: DOC voice swing taken as 5 Vpp.
pub const SPEAKER_WEIGHT: f32 = (10.0 / 470.0) * (5.0 / 5.0);
/// [SCH] SC2 = 22 uF couples the node into UM12; with ~10K behind it the DC
/// decays with tau = 0.22 s (a 0.7 Hz high-pass).
const COUPLING_TAU_S: f32 = 10_000.0 * 22e-6;
pub const TICKS_PER_OUT: f64 = crate::timing::TICKS_PER_SECOND as f64 / OUT_RATE as f64;

#[derive(Clone, Copy, Default)]
pub struct Osc {
    pub freq: u16,
    pub vol: u8,
    pub data: u8,
    pub ptr: u8,
    pub ctrl: u8,
    pub size: u8,
    pub acc: u32,
    irq_pending: bool,
}

pub struct Sound {
    pub ram: Vec<u8>,
    pub osc: [Osc; 32],
    pub enabled: u8,
    // GLU
    pub ctl: u8,
    pub addr: u16,
    latch: u8,
    // timing / output
    slot_ticks: u64,
    out_ticks: f64,
    level: f32,
    /// The DOC's level integrated over the current host sample (level x ticks).
    area: f64,
    /// The level as of the last scan-line boundary (the `alias` fault's hold).
    held: f32,
    speaker: f32,
    hp_in: f32,
    hp_out: f32,
    pub samples: Vec<f32>,
    /// The analog stage's wear (none by default).
    pub aging: crate::amp::Amp,
    /// The screen's mean brightness, 0..1: the load on the shared supply.
    pub beam_load: f32,
    /// When Some, DOC register traffic is logged: (sample clock, event).
    pub log: Option<Vec<(u64, String)>>,
    clock: u64,
}

impl Default for Sound {
    fn default() -> Self {
        Sound {
            ram: vec![0; 0x1_0000],
            osc: [Osc { ctrl: 1, ..Default::default() }; 32],
            enabled: 1,
            ctl: 0,
            addr: 0,
            latch: 0,
            slot_ticks: 0,
            out_ticks: 0.0,
            level: 0.0,
            area: 0.0,
            held: 0.0,
            speaker: 0.0,
            hp_in: 0.0,
            hp_out: 0.0,
            samples: Vec::new(),
            aging: Default::default(),
            beam_load: 0.0,
            log: None,
            clock: 0,
        }
    }
}

impl Sound {
    fn active(&self) -> usize {
        (self.enabled as usize / 2 + 1).min(32)
    }

    pub fn irq(&self) -> bool {
        self.osc.iter().any(|o| o.irq_pending)
    }

    pub fn read_reg(&mut self, r: u8) -> u8 {
        let n = (r & 0x1F) as usize;
        let o = &self.osc[n];
        match r {
            0x00..=0x1F => o.freq as u8,
            0x20..=0x3F => (o.freq >> 8) as u8,
            0x40..=0x5F => o.vol,
            0x60..=0x7F => o.data,
            0x80..=0x9F => o.ptr,
            0xA0..=0xBF => o.ctrl,
            0xC0..=0xDF => o.size,
            0xE0 => {
                // bit 7 low while an interrupt is pending; bits 5-1 = oscillator.
                let v = match self.osc.iter().position(|o| o.irq_pending) {
                    Some(i) => {
                        self.osc[i].irq_pending = false;
                        0x41 | (i as u8) << 1
                    }
                    None => 0xC1,
                };
                if let Some(l) = self.log.as_mut() { l.push((self.clock, format!("R E0={v:02X}"))); }
                v
            }
            0xE1 => self.enabled,
            _ => 0x80,
        }
    }

    pub fn write_reg(&mut self, r: u8, v: u8) {
        if let Some(l) = self.log.as_mut() { l.push((self.clock, format!("W {r:02X}={v:02X}"))); }
        let n = (r & 0x1F) as usize;
        let o = &mut self.osc[n];
        match r {
            0x00..=0x1F => o.freq = (o.freq & 0xFF00) | v as u16,
            0x20..=0x3F => o.freq = (o.freq & 0x00FF) | (v as u16) << 8,
            0x40..=0x5F => o.vol = v,
            0x60..=0x7F => {}
            0x80..=0x9F => o.ptr = v,
            0xA0..=0xBF => {
                if o.ctrl & 1 == 1 && v & 1 == 0 { o.acc = 0; }
                o.ctrl = v;
            }
            0xC0..=0xDF => o.size = v,
            0xE1 => self.enabled = v & 0x3E,
            _ => {}
        }
    }

    // ---- GLU ($C03C-$C03F) ----

    pub fn read_data(&mut self) -> u8 {
        let out = self.latch;
        self.latch = if self.ctl & 0x40 != 0 { self.ram[self.addr as usize] } else { self.read_reg(self.addr as u8) };
        if self.ctl & 0x20 != 0 { self.addr = self.addr.wrapping_add(1); }
        out
    }

    pub fn write_data(&mut self, v: u8) {
        if self.ctl & 0x40 != 0 { self.ram[self.addr as usize] = v; } else { self.write_reg(self.addr as u8, v); }
        if self.ctl & 0x20 != 0 { self.addr = self.addr.wrapping_add(1); }
    }

    pub fn toggle_speaker(&mut self) {
        self.speaker = if self.speaker > 0.0 { -0.25 } else { 0.25 };
    }

    /// One oscillator slot on oscillator `n`.
    fn clock_osc(&mut self, n: usize) {
        let o = self.osc[n];
        if o.ctrl & 1 != 0 { return; }
        let size = (o.size >> 3) & 7;
        let res = o.size & 7;
        let table = 256u32 << size;
        let shift = (9 + res as i32 - size as i32).max(0) as u32;
        // [DS] 24-bit accumulator. Don't mask before testing for the wrap:
        // at high resolutions the table address is the accumulator's top
        // bits, and the wrap *is* the 24-bit overflow.
        let acc = o.acc + o.freq as u32;
        let index = acc >> shift;
        let wrapped = index >= table;
        let base = ((o.ptr as u32) << 8) & !(table - 1) & 0xFFFF;
        let sample = self.ram[((base | (index & (table - 1))) & 0xFFFF) as usize];
        let o = &mut self.osc[n];
        o.acc = if wrapped { acc & ((table << shift) - 1) } else { acc };
        o.data = sample;
        if sample == 0 {
            if let Some(l) = self.log.as_mut() { l.push((self.clock, format!("ZERO-HALT osc {n}"))); }
            let o = &mut self.osc[n];
            o.ctrl |= 1;
            if o.ctrl & 0x08 != 0 { o.irq_pending = true; }
            return;
        }
        if wrapped {
            let mode = (o.ctrl >> 1) & 3;
            if o.ctrl & 0x08 != 0 { o.irq_pending = true; }
            match mode {
                1 => o.ctrl |= 1,
                3 => {
                    o.ctrl |= 1;
                    let p = &mut self.osc[n ^ 1];
                    p.ctrl &= !1;
                    p.acc = 0;
                }
                _ => {}
            }
        }
    }

    fn mix(&self) -> f32 {
        let s: i32 = self.osc[..self.active()]
            .iter()
            .filter(|o| o.ctrl & 1 == 0)
            .map(|o| (o.data as i32 - 128) * o.vol as i32)
            .sum();
        s as f32 / (128.0 * 255.0 * 4.0)
    }

    /// The machine tick of the last sample appended (the one before it is
    /// TICKS_PER_OUT earlier, and so on).
    pub fn last_sample_tick(&self) -> f64 {
        self.clock as f64 - self.out_ticks
    }

    /// Run the DOC for `ticks` 14M ticks, appending host-rate samples.
    ///
    /// The DOC's scans and the host's samples are interleaved in machine
    /// time. Each host sample is the DOC's level averaged over its own
    /// period (a box filter), so a tone keeps its pitch up to the host's
    /// Nyquist frequency. With the `alias` fault the level is instead held
    /// a scan line at a time, as Honeycrisp did before.
    pub fn advance(&mut self, ticks: u64) {
        let line = crate::timing::TICKS_LINE;
        let hold = self.aging.alias();
        let mut left = ticks;
        while left > 0 {
            let scan = (self.active() as u64 + 2) * TICKS_PER_SLOT;
            let to_scan = scan.saturating_sub(self.slot_ticks).max(1);
            let to_line = line - self.clock % line;
            let to_out = ((TICKS_PER_OUT - self.out_ticks).ceil() as u64).max(1);
            let step = to_scan.min(to_line).min(to_out).min(left);
            self.area += self.level as f64 * step as f64;
            self.out_ticks += step as f64;
            self.slot_ticks += step;
            self.clock += step;
            left -= step;
            if self.slot_ticks >= scan {
                self.slot_ticks -= scan;
                for n in 0..self.active() {
                    self.clock_osc(n);
                }
                self.level = self.mix();
            }
            if self.clock % line == 0 {
                self.held = self.level;
            }
            if self.out_ticks >= TICKS_PER_OUT {
                // The part of this step past the sample's end belongs to
                // the next sample; the level was constant across the step.
                let over = self.out_ticks - TICKS_PER_OUT;
                let mean = ((self.area - self.level as f64 * over) / TICKS_PER_OUT) as f32;
                self.out_ticks = over;
                self.area = self.level as f64 * over;
                self.emit(mean + hold * (self.held - mean));
            }
        }
    }

    /// One host sample from the DOC's `doc` level.
    fn emit(&mut self, doc: f32) {
        // Summing node -> SC2 coupling cap -> UM12 volume (the GLU's
        // VC0-3 ladder), which scales clicks and DOC alike.
        let node = doc + self.speaker * SPEAKER_WEIGHT;
        let tau = self.aging.coupling(COUPLING_TAU_S);
        let a = tau / (tau + 1.0 / OUT_RATE as f32);
        self.hp_out = a * (self.hp_out + node - self.hp_in);
        self.hp_in = node;
        let master = (self.ctl & 0x0F) as f32 / 15.0;
        if self.samples.len() < OUT_RATE as usize {
            let tick = self.clock - self.out_ticks as u64;
            let out = self.aging.output(self.hp_out * master, tick, self.beam_load);
            self.samples.push(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glu_ram_access_with_autoincrement_and_pipelined_read() {
        let mut s = Sound::default();
        s.ctl = 0x60;
        s.addr = 0x1234;
        s.write_data(0xAA);
        s.write_data(0xBB);
        s.addr = 0x1234;
        s.read_data(); // primes the latch
        assert_eq!(s.read_data(), 0xAA);
        assert_eq!(s.read_data(), 0xBB);
    }

    #[test]
    fn glu_reaches_doc_registers() {
        let mut s = Sound::default();
        s.ctl = 0x00;
        s.addr = 0xE1;
        s.write_data(0x3E);
        assert_eq!(s.enabled, 0x3E);
        assert_eq!(s.active(), 32);
    }

    #[test]
    fn free_running_oscillator_walks_its_table_and_interrupts_on_wrap() {
        let mut s = Sound::default();
        for i in 0..256 { s.ram[0x100 + i] = 0x80 + (i as u8 & 0x3F) + 1; }
        s.write_reg(0x80, 0x01); // table at $0100
        s.write_reg(0xC0, 0x00); // 256 bytes, res 0
        s.write_reg(0x00, 0x00);
        s.write_reg(0x20, 0x02); // freq $0200 -> one byte per slot
        s.write_reg(0x40, 0xFF);
        s.write_reg(0xA0, 0x08); // run, free, IE
        for _ in 0..255 { s.clock_osc(0); }
        assert!(!s.irq());
        assert_eq!(s.osc[0].data, s.ram[0x1FF]);
        s.clock_osc(0);
        assert!(s.irq(), "wrap interrupts");
        assert_eq!(s.osc[0].ctrl & 1, 0, "free run keeps going");
        assert_eq!(s.read_reg(0xE0), 0x41);
        assert!(!s.irq());
    }

    #[test]
    fn high_resolution_timer_oscillator_wraps_and_interrupts() {
        // Marble Madness's music timer: osc 30, freq $9600, 256-byte table,
        // resolution 7, free-running with IE. The address is the top 8 bits
        // of the 24-bit accumulator, so it wraps when the accumulator
        // overflows: every 2^24 / $9600 = 437 clocks.
        let mut s = Sound::default();
        for i in 0..256 { s.ram[i] = 0x80; }
        s.write_reg(0x1E, 0x00);
        s.write_reg(0x3E, 0x96);
        s.write_reg(0x9E, 0x00);
        s.write_reg(0xDE, 0x07);
        s.write_reg(0xBE, 0x08);
        for _ in 0..436 { s.clock_osc(30); }
        assert!(!s.irq());
        s.clock_osc(30);
        s.clock_osc(30);
        assert!(s.irq(), "timer wrap must interrupt");
        assert_eq!(s.read_reg(0xE0), 0x41 | 30 << 1);
        assert_eq!(s.osc[30].ctrl & 1, 0, "still running");
    }

    #[test]
    fn zero_sample_halts_and_one_shot_stops_at_end() {
        let mut s = Sound::default();
        s.ram[0x0001] = 0x00;
        s.ram[0x0000] = 0x90;
        s.write_reg(0x20, 0x02);
        s.write_reg(0xA0, 0x00);
        s.clock_osc(0);
        s.clock_osc(0);
        assert_eq!(s.osc[0].ctrl & 1, 1, "zero byte halts");
        for i in 0..256 { s.ram[0x200 + i] = 0x80; }
        s.write_reg(0x81, 0x02);
        s.write_reg(0x21, 0x02);
        s.write_reg(0xA1, 0x02); // one-shot
        for _ in 0..256 { s.clock_osc(1); }
        assert_eq!(s.osc[1].ctrl & 1, 1);
    }

    #[test]
    fn speaker_click_sits_under_the_doc_by_the_resistor_ratio() {
        let mut s = Sound::default();
        s.ctl = 0x0F;
        s.advance(14_318_180 / 10);
        s.samples.clear();
        s.toggle_speaker();
        s.advance(1000);
        let click = s.samples.iter().fold(0f32, |m, x| m.max(x.abs()));
        // A full-volume DOC voice swings 0.25; the click lands 10/470 of
        // that per unit of its own swing (0.25 -> 0.5 step).
        assert!(click > 0.004 && click < 0.012, "{click}");
    }

    #[test]
    fn coupling_cap_removes_the_speaker_dc() {
        let mut s = Sound::default();
        s.ctl = 0x0F;
        s.toggle_speaker();
        s.advance(14_318_180); // one second, speaker held high
        let tail = *s.samples.last().unwrap();
        assert!(tail.abs() < 0.0005, "DC should have decayed: {tail}");
    }

    #[test]
    fn advance_produces_host_rate_samples() {
        let mut s = Sound::default();
        s.advance(14_318_180 / 10);
        let n = s.samples.len() as i64;
        assert!((n - 4410).abs() <= 1, "{n}");
    }

    /// One DOC oscillator playing a 256-byte sine at `hz`, advanced a scan
    /// line at a time as the machine does; the output's frequency, from its
    /// zero crossings over the last half second.
    fn doc_sine_out(hz: f64, aging: crate::amp::Amp) -> f64 {
        let mut s = Sound { aging, ..Sound::default() };
        s.ctl = 0x0F;
        for i in 0..256 {
            let v = 128.0 + 120.0 * (std::f64::consts::TAU * i as f64 / 256.0).sin();
            s.ram[0x100 + i] = v.round() as u8;
        }
        // One oscillator enabled: a scan is 3 slots.
        let scan_hz = crate::timing::TICKS_PER_SECOND as f64 / (3 * TICKS_PER_SLOT) as f64;
        let f = (hz * 131072.0 / scan_hz).round() as u16;
        s.write_reg(0x80, 0x01);
        s.write_reg(0xC0, 0x00);
        s.write_reg(0x00, f as u8);
        s.write_reg(0x20, (f >> 8) as u8);
        s.write_reg(0x40, 0xFF);
        s.write_reg(0xA0, 0x00);
        let line = crate::timing::TICKS_LINE;
        for _ in 0..(crate::timing::TICKS_PER_SECOND / line) { s.advance(line); }
        let x = &s.samples[s.samples.len() / 2..];
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        let z = x.windows(2).filter(|w| (w[0] - mean < 0.0) != (w[1] - mean < 0.0)).count();
        z as f64 / 2.0 / (x.len() as f64 / OUT_RATE as f64)
    }

    #[test]
    fn a_doc_tone_above_the_line_rate_keeps_its_pitch() {
        // The DOC runs at its own scan rate, far above audio; the host
        // samples must follow it, not the scan line (15.7 kHz), or a 9 kHz
        // tone folds to 15.7 - 9 = 6.7 kHz.
        for hz in [3_000.0, 9_000.0, 12_000.0] {
            let got = doc_sine_out(hz, Default::default());
            assert!((got - hz).abs() < hz * 0.02, "{hz} Hz came out at {got:.0}");
        }
    }

    #[test]
    fn the_alias_fault_brings_back_the_line_rate_hold() {
        let held = crate::amp::Amp::new(&[(crate::amp::AudioFault::Alias, 1.0)]);
        let got = doc_sine_out(9_000.0, held);
        let line_hz = crate::timing::TICKS_PER_SECOND as f64 / crate::timing::TICKS_LINE as f64;
        let folded = line_hz - 9_000.0;
        assert!((got - folded).abs() < folded * 0.03, "expected the fold near {folded:.0}, got {got:.0}");
    }

    #[test]
    fn a_dried_coupling_cap_thins_the_speaker() {
        // The speaker toggled as a square wave at 50 Hz and 2 kHz, through a
        // healthy SC2 and a dried one.
        let fundamental = |hz: f32, aging: crate::amp::Amp| {
            let mut s = Sound { aging, ..Sound::default() };
            s.ctl = 0x0F;
            let half = (14_318_180.0 / hz / 2.0) as u64;
            for _ in 0..(hz as usize) { s.toggle_speaker(); s.advance(half); s.toggle_speaker(); s.advance(half); }
            let x = &s.samples[s.samples.len() / 2..];
            let k = std::f32::consts::TAU * hz / OUT_RATE as f32;
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for &v in x { let s0 = v + 2.0 * k.cos() * s1 - s2; s2 = s1; s1 = s0; }
            (s1 * s1 + s2 * s2 - 2.0 * k.cos() * s1 * s2).sqrt()
        };
        let dried = || crate::amp::Amp::new(&[(crate::amp::AudioFault::Bass, 1.0)]);
        let low = fundamental(50.0, dried()) / fundamental(50.0, Default::default());
        let high = fundamental(2000.0, dried()) / fundamental(2000.0, Default::default());
        assert!(low < 0.3 && high > 0.8, "50 Hz kept {low:.2}, 2 kHz kept {high:.2}");
    }
}

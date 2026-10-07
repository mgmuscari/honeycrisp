//! Board faults: cracked solder joints and dying parts on the schematic's own
//! nets. A `Profile` names them (a versioned JSON file, so a real machine's
//! faults can be written down and shared as a digital twin) or rolls them at
//! random from a seed; a `Board` applies them on the bus as the machine runs.
//!
//! A cracked joint is intermittent: it opens as the board warms up (thermal),
//! in random bursts (flex), or stays open. An open line floats, and a floating
//! line keeps whatever the bus last drove onto it (its capacitance holds the
//! charge), so a broken data pin echoes the previous access.
//!
//! NOT-FROM-SCHEMATIC: the nets are the schematic's; how they fail is an
//! impression. Which slow DRAM address bits are row and which column is
//! inside the Mega II; taken here as A0-A7 row, A8-A15 column.

use serde::{Deserialize, Serialize};

use crate::noise::{drift, hash};

pub const PROFILE_VERSION: u32 = 1;

/// A machine's faults: written by hand (a digital twin) or rolled from a seed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Profile {
    pub version: u32,
    /// The seed a random board was rolled from, kept for the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub faults: Vec<Fault>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    #[serde(flatten)]
    pub site: Site,
    /// 0 = off, 1 = typical, 2 = twice as bad: how readily the joint opens.
    pub strength: f32,
    #[serde(default)]
    pub contact: Contact,
}

/// Where on the board: a net from the schematic.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum Site {
    /// Mega II RA0-RA7 to the four slow DRAMs: row bit `line` and column bit
    /// `line` together, in both banks.
    SlowRa { line: u8 },
    /// One data pin of a slow DRAM: bank 0 = $E0, 1 = $E1; `bit` 0-7.
    SlowData { bank: u8, bit: u8 },
    /// RAS/CAS to one slow DRAM: it stops answering and stops refreshing.
    /// `nibble` 0 = D0-D3, 1 = D4-D7.
    SlowChip { bank: u8, nibble: u8 },
    /// FPI RA0-RA7 to fast RAM, every fast bank.
    FastRa { line: u8 },
    /// One bit of the 74HCT245 between the Mega II data bus and the slots.
    SlotData { bit: u8 },
    /// One bit of the Mega II's slow-RAM data path: AD0-AD7 (pins 22-29) on
    /// the DRAM side, MD0-MD7 (pins 9-2) on the CPU side. The Mega II is the
    /// slow side's multiplexer; the VGC reads the DRAMs directly, so video
    /// doesn't pass through it.
    Mega2Data { bit: u8 },
}

const PARTS: [&str; 6] = ["slow_ra", "slow_data", "slow_chip", "fast_ra", "slot_data", "mega2_data"];

/// How a cracked joint lets go.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Contact {
    /// Holds cold, opens as the board warms over a few minutes.
    #[default]
    Thermal,
    /// Opens in random bursts, warm or cold.
    Flex,
    /// Open all the time.
    Open,
    /// Cracked but still touching: a high resistance that slows the edges.
    /// Writes and the video read have time to settle; a CPU read that
    /// changes the bit sometimes latches the old level. (Address sites treat
    /// it as open.)
    Resistive,
}

impl Site {
    pub fn describe(&self) -> String {
        let bank = |b: u8| if b == 0 { "$E0" } else { "$E1" };
        match *self {
            Site::SlowRa { line } => format!("RA{line}, Mega II to slow RAM (sheet 2)"),
            Site::SlowData { bank: b, bit } => format!("D{bit} of the {} slow DRAMs (sheet 2)", bank(b)),
            Site::SlowChip { bank: b, nibble } => format!("RAS/CAS of the {} {} slow DRAM (sheet 2)", bank(b), if nibble == 0 { "D0-D3" } else { "D4-D7" }),
            Site::FastRa { line } => format!("RA{line}, FPI to fast RAM (sheet 1)"),
            Site::SlotData { bit } => format!("D{bit} of the slot bus buffer, 74HCT245 (sheet 2)"),
            Site::Mega2Data { bit } => format!("D{bit} through the Mega II, UJ2 pin {} (AD{bit}) / pin {} (MD{bit}) (sheet 2)", 22 + bit, 9 - bit),
        }
    }

    fn validate(&self) -> Result<(), String> {
        let bank = |b: u8| if b > 1 { Err(format!("bank {b}: slow RAM is banks 0 ($E0) and 1 ($E1)")) } else { Ok(()) };
        let bit = |b: u8| if b > 7 { Err(format!("bit {b}: the data bus is D0-D7")) } else { Ok(()) };
        match *self {
            Site::SlowRa { line } | Site::FastRa { line } if line > 7 => Err(format!("RA{line}: the 64K DRAMs use RA0-RA7")),
            Site::SlowData { bank: b, bit: d } => { bank(b)?; bit(d) }
            Site::SlowChip { bank: b, nibble } => { bank(b)?; if nibble > 1 { Err(format!("nibble {nibble}: 0 = D0-D3, 1 = D4-D7")) } else { Ok(()) } }
            Site::SlotData { bit: d } | Site::Mega2Data { bit: d } => bit(d),
            _ => Ok(()),
        }
    }

    /// A number distinct per site, to keep faults' noise apart.
    fn code(&self) -> u32 {
        match *self {
            Site::SlowRa { line } => line as u32,
            Site::SlowData { bank, bit } => 0x100 | (bank as u32) << 3 | bit as u32,
            Site::SlowChip { bank, nibble } => 0x200 | (bank as u32) << 1 | nibble as u32,
            Site::FastRa { line } => 0x300 | line as u32,
            Site::SlotData { bit } => 0x400 | bit as u32,
            Site::Mega2Data { bit } => 0x500 | bit as u32,
        }
    }
}

impl Profile {
    pub fn from_json(s: &str) -> Result<Profile, String> {
        // Name an unknown part plainly before serde's flattened-enum error can.
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
        for f in v.get("faults").and_then(|f| f.as_array()).into_iter().flatten() {
            if let Some(part) = f.get("part").and_then(|p| p.as_str()) {
                if !PARTS.contains(&part) { return Err(format!("unknown part {part}: one of {}", PARTS.join(", "))); }
            }
        }
        let p: Profile = serde_json::from_value(v).map_err(|e| e.to_string())?;
        p.validate()?;
        Ok(p)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a profile serializes")
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != PROFILE_VERSION {
            return Err(format!("profile version {}: this emulator reads version {PROFILE_VERSION}", self.version));
        }
        for f in &self.faults {
            f.site.validate()?;
            if !(0.0..=2.0).contains(&f.strength) { return Err(format!("{}: strength {} is outside 0-2", f.site.describe(), f.strength)); }
        }
        Ok(())
    }

    /// A broken board rolled from `seed`: one to three faults.
    pub fn random(seed: u64) -> Profile {
        let mut k = 0i64;
        let mut roll = |n: u32| {
            k += 1;
            let u = (hash(seed as i64 * 64 + k, 71) + 1.0) / 2.0;
            ((u * n as f32) as u32).min(n - 1)
        };
        let count = 1 + roll(3);
        let faults = (0..count).map(|_| {
            let site = match roll(6) {
                0 => Site::SlowRa { line: roll(8) as u8 },
                1 => Site::SlowData { bank: roll(2) as u8, bit: roll(8) as u8 },
                2 => Site::SlowChip { bank: roll(2) as u8, nibble: roll(2) as u8 },
                3 => Site::FastRa { line: roll(8) as u8 },
                4 => Site::SlotData { bit: roll(8) as u8 },
                _ => Site::Mega2Data { bit: roll(8) as u8 },
            };
            let strength = 0.6 + roll(101) as f32 / 100.0;
            let contact = match roll(10) { 0..=4 => Contact::Thermal, 5..=7 => Contact::Flex, 8 => Contact::Resistive, _ => Contact::Open };
            Fault { site, strength, contact }
        }).collect();
        Profile { version: PROFILE_VERSION, seed: Some(seed), faults }
    }
}

/// Is this joint open at `t` seconds after power-on?
fn is_open(f: &Fault, salt: u32, t: f32) -> bool {
    if f.strength <= 0.0 { return false; }
    let level = match f.contact {
        Contact::Open | Contact::Resistive => return true,
        Contact::Thermal => {
            let warmth = 1.0 - (-t / 180.0).exp();
            f.strength * 0.3 * warmth + 0.25 * drift(t * 0.3, salt) + 0.1 * drift(t * 7.0, salt + 1)
        }
        Contact::Flex => f.strength * 0.15 + 0.6 * drift(t * 0.8, salt) + 0.25 * drift(t * 12.0, salt + 1),
    };
    level > 0.35
}

/// The faults at work on the running machine. `Board::default()` is healthy.
#[derive(Default, Clone)]
pub struct Board {
    faults: Vec<Fault>,
    salts: Vec<u32>,
    /// Which joints are open right now (updated each scanline).
    open: Vec<bool>,
    /// Slow RAM address bits forced by open RA lines: (mask, level).
    slow_ra: (u32, u32),
    fast_ra: (u32, u32),
    /// Per slow bank: data bits whose pin is open (they float).
    slow_float: [u8; 2],
    /// Per slow bank: data bits of a chip without RAS/CAS.
    slow_dead: [u8; 2],
    /// Per slow bank: chance per frame that an unrefreshed bit leaks away.
    slow_leak: [f32; 2],
    slot_float: u8,
    /// Mega II data bits: open (CPU reads and writes float), and resistive
    /// (CPU reads that change the bit may latch the old level, with `mega2_lag`).
    mega2_float: u8,
    mega2_slow: u8,
    mega2_lag: f32,
    /// CPU reads of slow RAM so far: the clock for a resistive joint's luck.
    reads: u64,
    /// What the slow data bus and the slot bus last carried.
    last_slow: u8,
    last_slot: u8,
}

impl Board {
    pub fn new(p: &Profile) -> Board {
        let faults = p.faults.clone();
        let salts = faults.iter().enumerate().map(|(i, f)| 0x5EED + (i as u32 + 1) * 7919 + f.site.code() * 31).collect();
        let open = vec![false; faults.len()];
        Board { faults, salts, open, ..Board::default() }
    }

    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    pub fn healthy(&self) -> bool {
        self.faults.is_empty()
    }

    /// Whether any fault sits on the slow RAM (video must read through it).
    pub fn slow_faulty(&self) -> bool {
        self.faults.iter().any(|f| matches!(f.site, Site::SlowRa { .. } | Site::SlowData { .. } | Site::SlowChip { .. }))
    }

    /// Bring the joints to `t` seconds after power-on.
    pub fn update(&mut self, t: f32) {
        if self.healthy() { return; }
        self.slow_ra = (0, 0);
        self.fast_ra = (0, 0);
        self.slow_float = [0; 2];
        self.slow_dead = [0; 2];
        self.slow_leak = [0.0; 2];
        self.slot_float = 0;
        self.mega2_float = 0;
        self.mega2_slow = 0;
        self.mega2_lag = 0.0;
        for (i, f) in self.faults.iter().enumerate() {
            let open = is_open(f, self.salts[i], t);
            self.open[i] = open;
            if !open { continue; }
            // A floating address input wanders between levels.
            let high = drift(t * 0.5, self.salts[i] + 2) > 0.0;
            match f.site {
                Site::SlowRa { line } | Site::FastRa { line } => {
                    let m = 1u32 << line | 1u32 << (line + 8);
                    let ra = if matches!(f.site, Site::SlowRa { .. }) { &mut self.slow_ra } else { &mut self.fast_ra };
                    ra.0 |= m;
                    if high { ra.1 |= m; }
                }
                Site::SlowData { bank, bit } => self.slow_float[bank as usize] |= 1 << bit,
                Site::SlowChip { bank, nibble } => {
                    self.slow_dead[bank as usize] |= 0x0F << (4 * nibble);
                    self.slow_leak[bank as usize] += 0.005 * f.strength;
                }
                Site::SlotData { bit } => self.slot_float |= 1 << bit,
                Site::Mega2Data { bit } if f.contact == Contact::Resistive => {
                    self.mega2_slow |= 1 << bit;
                    self.mega2_lag = (self.mega2_lag + 0.5 * f.strength).min(1.0);
                }
                Site::Mega2Data { bit } => self.mega2_float |= 1 << bit,
            }
        }
    }

    /// Where a slow RAM offset (bank bit 16 + 16-bit address) really lands.
    pub fn slow_addr(&self, o: u32) -> u32 {
        let (m, v) = self.slow_ra;
        o & !m | v & m
    }

    /// Where a fast RAM offset really lands (within its 64K bank).
    pub fn fast_addr(&self, o: u32) -> u32 {
        let (m, v) = self.fast_ra;
        o & !m | v & m
    }

    fn slow_floating(&self, p: u32) -> u8 {
        let b = (p >> 16 & 1) as usize;
        self.slow_float[b] | self.slow_dead[b]
    }

    pub fn slow_read(&mut self, slow: &[u8], o: u32) -> u8 {
        let p = self.slow_addr(o);
        let m = self.slow_floating(p) | self.mega2_float;
        let mut v = slow[p as usize] & !m | self.last_slow & m;
        let changed = (v ^ self.last_slow) & self.mega2_slow;
        if changed != 0 {
            self.reads += 1;
            if (hash(self.reads as i64, 79) + 1.0) / 2.0 < self.mega2_lag {
                v = v & !changed | self.last_slow & changed;
            }
        }
        self.last_slow = v;
        v
    }

    pub fn slow_write(&mut self, slow: &mut [u8], o: u32, v: u8) {
        let p = self.slow_addr(o);
        let b = (p >> 16 & 1) as usize;
        let (float, dead) = (self.slow_float[b] | self.mega2_float, self.slow_dead[b]);
        let old = slow[p as usize];
        // A dead chip keeps what it had; an open pin stores whatever charge
        // its floating input still holds from the last cycle.
        slow[p as usize] = v & !(float | dead) | old & dead | self.last_slow & float & !dead;
        self.last_slow = v;
    }

    /// A byte crossing the slot bus buffer, either way.
    pub fn slot(&mut self, v: u8) -> u8 {
        let m = self.slot_float;
        let v = v & !m | self.last_slot & m;
        self.last_slot = v;
        v
    }

    /// Once a frame: unrefreshed cells leak toward 0.
    pub fn decay(&mut self, slow: &mut [u8], frame: u64) {
        for b in 0..2 {
            let (dead, p) = (self.slow_dead[b], self.slow_leak[b]);
            if dead == 0 { continue; }
            let bank = &mut slow[b << 16..(b + 1) << 16];
            for (i, v) in bank.iter_mut().enumerate() {
                for bit in 0..8 {
                    if dead >> bit & 1 == 0 || *v >> bit & 1 == 0 { continue; }
                    let u = (hash((frame as i64) << 20 | (i as i64) << 3 | bit, 73 + b as u32) + 1.0) / 2.0;
                    if u < p { *v &= !(1 << bit); }
                }
            }
        }
    }
}

/// Slow RAM as the video circuitry reads it.
pub trait SlowRam {
    fn at(&self, i: usize) -> u8;
}

impl SlowRam for [u8] {
    #[inline]
    fn at(&self, i: usize) -> u8 {
        self[i]
    }
}

impl SlowRam for Vec<u8> {
    #[inline]
    fn at(&self, i: usize) -> u8 {
        self[i]
    }
}

/// Slow RAM read through a faulty board, without disturbing the bus state.
pub struct Faulted<'a> {
    pub slow: &'a [u8],
    pub board: &'a Board,
}

impl SlowRam for Faulted<'_> {
    fn at(&self, i: usize) -> u8 {
        let p = self.board.slow_addr(i as u32);
        let m = self.board.slow_floating(p);
        self.slow[p as usize] & !m | self.board.last_slow & m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWIN: &str = r#"{
        "version": 1,
        "faults": [
            { "part": "slow_ra", "line": 3, "strength": 1.0, "contact": "thermal" },
            { "part": "slow_data", "bank": 1, "bit": 6, "strength": 0.5, "contact": "flex" },
            { "part": "slow_chip", "bank": 0, "nibble": 1, "strength": 1.0, "contact": "open" },
            { "part": "fast_ra", "line": 7, "strength": 2.0 },
            { "part": "slot_data", "bit": 0, "strength": 1.0 }
        ]
    }"#;

    #[test]
    fn a_digital_twin_is_a_small_json_file() {
        let p = Profile::from_json(TWIN).unwrap();
        assert_eq!(p.faults.len(), 5);
        assert_eq!(p.faults[0], Fault { site: Site::SlowRa { line: 3 }, strength: 1.0, contact: Contact::Thermal });
        assert_eq!(p.faults[3].contact, Contact::Thermal, "thermal is the default");
        assert_eq!(Profile::from_json(&p.to_json()).unwrap(), p);
    }

    #[test]
    fn a_profile_must_name_real_parts() {
        let bad = |json: &str| Profile::from_json(json).unwrap_err();
        assert!(bad(r#"{"version":2,"faults":[]}"#).contains("version"));
        assert!(bad(r#"{"version":1,"faults":[{"part":"slow_ra","line":8,"strength":1}]}"#).contains("RA8"));
        assert!(bad(r#"{"version":1,"faults":[{"part":"slow_data","bank":2,"bit":0,"strength":1}]}"#).contains("bank"));
        assert!(bad(r#"{"version":1,"faults":[{"part":"slot_data","bit":8,"strength":1}]}"#).contains("bit"));
        assert!(bad(r#"{"version":1,"faults":[{"part":"flux_capacitor","strength":1}]}"#).contains("flux_capacitor"));
    }

    #[test]
    fn faults_say_where_they_are() {
        assert_eq!(Site::SlowRa { line: 3 }.describe(), "RA3, Mega II to slow RAM (sheet 2)");
        assert_eq!(Site::SlowChip { bank: 1, nibble: 0 }.describe(), "RAS/CAS of the $E1 D0-D3 slow DRAM (sheet 2)");
    }

    #[test]
    fn a_random_board_is_repeatable_from_its_seed() {
        let a = Profile::random(42);
        assert_eq!(a, Profile::random(42));
        assert_eq!(a.seed, Some(42));
        assert!((1..=3).contains(&a.faults.len()));
        assert!((0..50).map(Profile::random).any(|p| p != a), "seeds differ");
        for s in 0..200 {
            let p = Profile::random(s);
            assert!(p.validate().is_ok(), "seed {s}: {:?}", p.validate());
        }
        let kinds: std::collections::BTreeSet<_> = (0..200).flat_map(|s| Profile::random(s).faults).map(|f| f.site.code() >> 8).collect();
        assert_eq!(kinds.len(), 6, "every part can come up");
    }

    /// Fraction of the time a fault is open between `from` and `to` seconds.
    fn open_fraction(f: Fault, from: f32, to: f32) -> f32 {
        let mut b = Board::new(&Profile { version: 1, seed: None, faults: vec![f] });
        let steps = 2000;
        (0..steps).filter(|i| { b.update(from + (to - from) * *i as f32 / steps as f32); b.open[0] }).count() as f32 / steps as f32
    }

    #[test]
    fn a_thermal_crack_holds_cold_and_opens_warm() {
        let f = Fault { site: Site::SlowRa { line: 0 }, strength: 1.0, contact: Contact::Thermal };
        let (cold, warm) = (open_fraction(f, 0.0, 20.0), open_fraction(f, 600.0, 1200.0));
        assert!(cold < 0.05 && warm > 0.15 && warm < 0.9, "cold {cold:.2}, warm {warm:.2}");
        let worse = open_fraction(Fault { strength: 2.0, ..f }, 600.0, 1200.0);
        assert!(worse > warm, "stronger opens more: {worse:.2}");
        assert_eq!(open_fraction(Fault { strength: 0.0, ..f }, 600.0, 1200.0), 0.0);
    }

    #[test]
    fn a_flexing_joint_comes_and_goes_cold_or_warm_and_an_open_one_stays_open() {
        let f = Fault { site: Site::SlotData { bit: 0 }, strength: 1.0, contact: Contact::Flex };
        let cold = open_fraction(f, 0.0, 120.0);
        assert!(cold > 0.05 && cold < 0.8, "{cold:.2}");
        assert_eq!(open_fraction(Fault { contact: Contact::Open, ..f }, 0.0, 10.0), 1.0);
    }

    fn open_board(site: Site) -> Board {
        let mut b = Board::new(&Profile { version: 1, seed: None, faults: vec![Fault { site, strength: 1.0, contact: Contact::Open }] });
        b.update(0.0);
        b
    }

    #[test]
    fn an_open_slow_ra_line_aliases_its_row_and_column_bit() {
        let b = open_board(Site::SlowRa { line: 3 });
        // Bits 3 and 11 of the address are forced to the floating level, in both banks.
        let alias = |o: u32| b.slow_addr(o);
        assert_eq!(alias(0x0000), alias(0x0008));
        assert_eq!(alias(0x0000), alias(0x0800));
        assert_eq!(alias(0x1_0000) >> 16, 1, "the bank stays put");
        assert_eq!(alias(0x1_0000), alias(0x1_0808));
        assert_ne!(alias(0x0000), alias(0x0001), "other lines are fine");
        assert!(Board::default().slow_addr(0x0008) == 0x0008);
    }

    #[test]
    fn a_broken_data_pin_echoes_the_bus() {
        let mut b = open_board(Site::SlowData { bank: 0, bit: 7 });
        let mut slow = vec![0u8; 0x2_0000];
        slow[0x1_0000] = 0x80; // $E1: healthy
        slow[0x1_0001] = 0x00;
        b.slow_write(&mut slow, 0x0100, 0x7F);
        assert_eq!(b.slow_read(&slow, 0x1_0000), 0x80);
        assert_eq!(b.slow_read(&slow, 0x0100), 0xFF, "bit 7 is whatever the bus last carried");
        assert_eq!(b.slow_read(&slow, 0x1_0001), 0x00);
        assert_eq!(b.slow_read(&slow, 0x0100), 0x7F);
        assert_eq!(b.slow_read(&slow, 0x1_0000) , 0x80, "the other bank is untouched");
    }

    #[test]
    fn a_chip_without_ras_ignores_writes_answers_with_the_bus_and_forgets() {
        let mut b = open_board(Site::SlowChip { bank: 1, nibble: 0 });
        let mut slow = vec![0xFFu8; 0x2_0000];
        b.slow_write(&mut slow, 0x1_0200, 0x00);
        assert_eq!(slow[0x1_0200], 0x0F, "the high nibble took the write, the dead chip didn't");
        // Unrefreshed, its cells leak away while the joint is open.
        for frame in 0..120 { b.decay(&mut slow, frame); }
        let low_lost = slow[0x1_0000..0x2_0000].iter().filter(|&&v| v & 0x0F != 0x0F).count();
        let high_lost = slow[0x1_0000..0x2_0000].iter().filter(|&&v| v & 0xF0 != 0xF0).count();
        assert!(low_lost > 1000 && high_lost <= 1, "low {low_lost} high {high_lost}");
        assert!(slow[..0x1_0000].iter().all(|&v| v == 0xFF), "$E0 is fine");
    }

    #[test]
    fn an_open_fast_ra_line_aliases_every_fast_bank() {
        let b = open_board(Site::FastRa { line: 2 });
        assert_eq!(b.fast_addr(0x0000), b.fast_addr(0x0004));
        assert_eq!(b.fast_addr(0x3_1000), b.fast_addr(0x3_1404));
        assert_eq!(b.fast_addr(0x3_1000) >> 16, 3);
    }

    #[test]
    fn a_broken_slot_buffer_bit_echoes_the_slot_bus() {
        let mut b = open_board(Site::SlotData { bit: 0 });
        assert_eq!(b.slot(0x01), 0x00, "bit 0 floats at the bus's last level");
        assert_eq!(b.slot(0x00), 0x00);
        let mut healthy = Board::default();
        assert_eq!(healthy.slot(0x01), 0x01);
    }

    #[test]
    fn video_reads_through_the_same_faults_as_the_cpu() {
        let mut b = open_board(Site::SlowRa { line: 0 });
        let mut slow = vec![0u8; 0x2_0000];
        b.slow_write(&mut slow, 0x0400, 0xC1);
        let view = Faulted { slow: &slow, board: &b };
        assert_eq!(view.at(0x0400), 0xC1);
        assert_eq!(view.at(0x0401), 0xC1, "the aliased neighbour shows the same byte");
        assert_eq!((&slow[..]).at(0x0402), 0x00);
    }

    #[test]
    fn the_mega2_is_the_slow_side_multiplexer() {
        let p = Profile::from_json(r#"{"version":1,"faults":[{"part":"mega2_data","bit":4,"strength":1,"contact":"resistive"}]}"#).unwrap();
        assert_eq!(p.faults[0].site, Site::Mega2Data { bit: 4 });
        assert_eq!(p.faults[0].contact, Contact::Resistive);
        assert_eq!(Site::Mega2Data { bit: 4 }.describe(), "D4 through the Mega II, UJ2 pin 26 (AD4) / pin 5 (MD4) (sheet 2)");
        assert!(Profile::from_json(r#"{"version":1,"faults":[{"part":"mega2_data","bit":8,"strength":1}]}"#).is_err());
    }

    #[test]
    fn an_open_mega2_data_pin_breaks_both_banks_for_the_cpu_but_not_the_video_path() {
        let mut b = open_board(Site::Mega2Data { bit: 4 });
        let mut slow = vec![0u8; 0x2_0000];
        slow[0x0100] = 0xFF;
        slow[0x1_0100] = 0xFF;
        b.slow_write(&mut slow, 0x0200, 0x00); // the bus last carried 0x00
        assert_eq!(b.slow_read(&slow, 0x0100), 0xEF, "$E0: bit 4 floats low");
        b.slow_write(&mut slow, 0x0200, 0x00);
        assert_eq!(b.slow_read(&slow, 0x1_0100), 0xEF, "$E1 too: the path is shared");
        // The VGC reads the DRAMs directly.
        assert_eq!(Faulted { slow: &slow, board: &b }.at(0x0100), 0xFF);
    }

    #[test]
    fn a_resistive_joint_fails_cpu_reads_that_change_the_bit_and_nothing_else() {
        let mut b = Board::new(&Profile { version: 1, seed: None, faults: vec![Fault { site: Site::Mega2Data { bit: 4 }, strength: 1.0, contact: Contact::Resistive }] });
        b.update(0.0);
        let mut slow = vec![0u8; 0x2_0000];
        b.slow_write(&mut slow, 0x0100, 0xFF);
        assert_eq!(slow[0x0100], 0xFF, "writes have time to settle");
        let mut stale = 0;
        for _ in 0..100 {
            b.slow_read(&slow, 0x0200); // 0x00 on the bus
            if b.slow_read(&slow, 0x0100) == 0xEF { stale += 1; }
        }
        assert!(stale > 10 && stale < 100, "sometimes too slow: {stale}");
        // A read that doesn't change the bit is always right.
        for _ in 0..100 {
            b.slow_read(&slow, 0x0100);
            assert_eq!(b.slow_read(&slow, 0x0100) & 0x10, 0x10);
        }
        assert_eq!(Faulted { slow: &slow, board: &b }.at(0x0100), 0xFF, "video is fine");
    }
}

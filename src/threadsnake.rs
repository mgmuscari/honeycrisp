//! Host-side driver for Threadsnake, the Python-flavoured language in
//! Palimpsest's bank $FE (`rom/threadsnake/*.s`, docs/design/palimpsest-python.md).
//!
//! It drives the emulated machine the way a person (or the Pythia agent)
//! would: lines go in through the type-ahead queue that KEYIN drains, and
//! output comes back from SCC channel B, where the language copies every
//! character it prints while the serial flag is set.

use crate::cpu::Bus;
use crate::machine::Machine;
use crate::rom::{KEYQ_BUF, KEYQ_HEAD, KEYQ_LEN, KEYQ_TAIL, TS_FLAGS, TS_PROGRAM, TS_PROGRAM_LEN, TS_SERIAL, TS_TORTURE};

/// `Repl::exec_hook`'s `bp` for a hook run before every instruction.
pub const EVERY: u32 = u32::MAX - 1;

/// What the REPL prints when it is ready for the next line.
pub const PROMPT: &[u8] = b">>> ";

/// Frames allowed for booting to the `>>>` prompt.
const BOOT_FRAMES: u64 = 600;
/// Where the harness's clock starts, seconds since 1970 (2026-01-01): a
/// test's machine is the same at any time of day. The boot banner prints the
/// clock, in a number of cycles that depends on its digits, so the host's
/// time would move every timing after it.
pub const BOOT_UNIX_TIME: i64 = 1_767_225_600;

/// A booted machine sitting at Threadsnake's `>>>` prompt, serial copy on.
pub struct Repl {
    pub m: Machine,
    /// Serial bytes already returned to the caller.
    seen: usize,
    /// Every image `insert_disk` put in, and its drive, for
    /// `disks_unchanged`.
    inserted: Vec<(usize, Vec<u8>)>,
}

/// The output of one line typed at the REPL.
#[derive(Debug)]
pub struct Output {
    /// Everything printed to the serial port, without the final prompt.
    pub text: String,
    /// Video frames from queueing the line until the prompt came back.
    pub frames: u64,
}

/// The 40-column text screen as 24 lines of ASCII.
pub fn screen(m: &Machine) -> Vec<String> {
    (0..24)
        .map(|r| {
            let base = crate::video::text_addr(false, r);
            m.sys.mem.slow[base..base + 40]
                .iter()
                .map(|&b| {
                    let c = b & 0x7F;
                    (if c < 0x20 { c + 0x40 } else { c }) as char
                })
                .collect()
        })
        .collect()
}

impl Repl {
    /// Boot Palimpsest with 1152 KB of RAM and wait for `>>>`.
    pub fn boot() -> Result<Repl, String> {
        Repl::boot_rom(crate::rom::image()?)
    }

    /// The same, from a ROM image of the caller's (a test's mutated source).
    pub fn boot_rom(rom: Vec<u8>) -> Result<Repl, String> {
        let mut m = Machine::new(rom, 18);
        m.sys.rtc.set_unix_time(BOOT_UNIX_TIME);
        for _ in 0..BOOT_FRAMES {
            m.run_frame();
            if screen(&m).iter().any(|l| l.starts_with(">>>")) {
                // ">>>" can show a frame before the prompt's last space is
                // printed; the serial copy starts once the prompt is whole
                // (else that space would open the first line's output).
                for _ in 0..2 {
                    m.run_frame();
                }
                m.sys.write(TS_FLAGS as u32, TS_SERIAL);
                return Ok(Repl { m, seen: 0, inserted: Vec::new() });
            }
        }
        Err(format!("no >>> prompt after {BOOT_FRAMES} frames:\n{}", screen(&m).join("\n")))
    }

    /// From now on, collect garbage at every allocation and poison freed
    /// memory: slow, but an object the collector cannot see goes wrong at
    /// once instead of one day.
    pub fn torture(&mut self) {
        self.m.sys.write(TS_FLAGS as u32, TS_SERIAL | TS_TORTURE);
    }

    /// T7b U10a: every compile from here on goes through the ROM's
    /// verifier (verify.s, TSF_VERIFY); a reject is SystemError: bad
    /// bytecode. A test's switch: nothing in the ROM sets it.
    /// T7b U10b: every compile from here on is saved as a cache image and
    /// loaded back, and the program runs what was loaded (cache.s,
    /// TSF_ROUNDTRIP). A test's switch.
    pub fn roundtrip_compiles(&mut self) {
        let f = self.m.sys.read(TS_FLAGS as u32 + 1);
        self.m.sys.write(TS_FLAGS as u32 + 1, f | 2);
    }

    pub fn verify_compiles(&mut self) {
        let f = self.m.sys.read(TS_FLAGS as u32 + 1);
        self.m.sys.write(TS_FLAGS as u32 + 1, f | 1);
    }

    /// Put a ProDOS image (.po, 140K) in slot 6 drive 1, where `import`
    /// and `open()` read (T6a).
    pub fn insert_disk(&mut self, image: &[u8]) -> Result<(), String> {
        self.insert_disk_at(0, image)
    }

    /// The same in `drive` (0, 1): an 800K image goes in that 3.5"
    /// drive (slot 5), anything else in that Disk II (slot 6).
    pub fn insert_disk_at(&mut self, drive: usize, image: &[u8]) -> Result<(), String> {
        self.m.insert_disk(drive, image, "disk.po")?;
        self.inserted.push((drive, image.to_vec()));
        Ok(())
    }

    /// Call the ROM's long entry `addr` from a stub at `$00:0370` (`jsl`,
    /// then a branch to itself), in native mode, A16 I16, interrupts
    /// masked, D = Threadsnake's direct page, A = `a`; run until it
    /// returns, `max` instructions at most. The CPU is put back as it was
    /// (memory and I/O keep what the routine did); the CPU at the return
    /// comes back (A, P's carry). For pins on ROM routines Python doesn't
    /// reach (T7a U1). Page 3's low half is Palimpsest's boot sector
    /// buffer only, unused once Threadsnake runs.
    pub fn call(&mut self, addr: u32, a: u16, max: u64) -> Result<crate::cpu::Cpu, String> {
        self.call_hook(addr, a, max, u32::MAX, |_| {})
    }

    /// `call`, with `at` run each time the CPU is about to execute the
    /// instruction at long address `bp` (T7b U7b: a power cut before each
    /// block write is the image as it stands there).
    pub fn call_hook(&mut self, addr: u32, a: u16, max: u64, bp: u32, mut at: impl FnMut(&mut Machine)) -> Result<crate::cpu::Cpu, String> {
        const STUB: u16 = 0x0370;
        let saved = self.m.cpu.clone();
        let code = [0x22, addr as u8, (addr >> 8) as u8, (addr >> 16) as u8, 0x80, 0xFE];
        for (i, &b) in code.iter().enumerate() {
            self.m.sys.write(STUB as u32 + i as u32, b);
        }
        // The stack: Threadsnake's native one, below the REPL's frames
        // (the bridge saved its S in br_s, $08F8, on the way into GETLN).
        // Not page 1: a routine reaching the bridge (rdblk) runs
        // Palimpsest there from $01FF. br_s is put back after, for the
        // REPL's way out of GETLN.
        const BR_S: u32 = 0x00_08F8;
        let br_s = [self.m.sys.read(BR_S), self.m.sys.read(BR_S + 1)];
        let c = &mut self.m.cpu;
        (c.e, c.p, c.a, c.d, c.pbr, c.dbr, c.pc) = (false, 0x04, a, crate::rom::TS_DP, 0, 0, STUB);
        c.s = u16::from_le_bytes(br_s);
        let mut out = Err(format!("${addr:06X} didn't return within {max} instructions"));
        for _ in 0..max {
            if self.m.cpu.pbr == 0 && self.m.cpu.pc == STUB + 4 {
                out = Ok(self.m.cpu.clone());
                break;
            }
            if (self.m.cpu.pbr as u32) << 16 | self.m.cpu.pc as u32 == bp {
                at(&mut self.m);
            }
            self.m.cpu.step(&mut self.m.sys);
        }
        self.m.sys.write(BR_S, br_s[0]);
        self.m.sys.write(BR_S + 1, br_s[1]);
        self.m.cpu = saved;
        out
    }

    /// The never-write check on every disk inserted (`Iwm::unchanged`:
    /// no nibble written, each still in, its tracks and image as built).
    pub fn disks_unchanged(&mut self) -> Result<(), String> {
        let disks: Vec<(usize, &[u8])> = self.inserted.iter().map(|(d, i)| (*d, &i[..])).collect();
        self.m.sys.iwm.unchanged(&disks)
    }

    /// Put `src` in the program buffer, where `run()` finds it.
    pub fn load_program(&mut self, src: &str) -> Result<(), String> {
        let b = src.as_bytes();
        if b.len() >= TS_PROGRAM_LEN {
            return Err(format!("program is {} bytes; the buffer holds {}", b.len(), TS_PROGRAM_LEN - 1));
        }
        for (i, &c) in b.iter().chain(&[0]).enumerate() {
            self.m.sys.write(TS_PROGRAM + i as u32, c);
        }
        Ok(())
    }

    /// Forget the serial output so far: the next `exec` returns only what
    /// comes after this (keys typed with `press` leave theirs behind).
    pub fn sync(&mut self) {
        self.seen = self.m.sys.scc.b.tx.len();
    }

    /// Type `line` and a Return, as fast as the type-ahead queue takes
    /// them, without waiting for a prompt (a line that keeps running).
    pub fn type_line(&mut self, line: &str) {
        let mut pending: Vec<u8> = line.bytes().chain([b'\r']).collect();
        pending.reverse();
        while !pending.is_empty() {
            while !pending.is_empty() && queue_room(&mut self.m) > 0 {
                let c = pending.pop().unwrap();
                queue_keys(&mut self.m, &[c]);
            }
            self.m.run_frame();
        }
    }

    /// Put one key in the type-ahead queue (as the Pythia agent does).
    pub fn press(&mut self, key: u8) {
        queue_keys(&mut self.m, &[key]);
    }

    /// Run `n` video frames.
    pub fn frames(&mut self, n: u64) {
        for _ in 0..n {
            self.m.run_frame();
        }
    }

    /// Type `line` (a Return is added) and run until the prompt comes back.
    /// The prompt must be one printed after the line was typed: one already
    /// waiting in the output (keys pressed before, a KeyboardInterrupt's)
    /// isn't the line's (T6a U2: such a line no longer always finishes in
    /// the frame it was typed in).
    /// Err carries what was printed when `budget` frames ran out.
    pub fn exec(&mut self, line: &str, budget: u64) -> Result<Output, String> {
        self.exec_hook(line, budget, u32::MAX, &mut |_| {})
    }

    /// `exec`, with `at` run each time the CPU is about to execute the
    /// instruction at long address `bp`, or (`bp` = EVERY) before every
    /// instruction (T7b U10a: the live compare).
    pub fn exec_hook(&mut self, line: &str, budget: u64, bp: u32, at: &mut dyn FnMut(&mut Machine)) -> Result<Output, String> {
        let mut pending: Vec<u8> = line.bytes().chain([b'\r']).collect();
        pending.reverse();
        let typed_at = self.m.sys.scc.b.tx.len();
        for frames in 1..=budget {
            while !pending.is_empty() && queue_room(&mut self.m) > 0 {
                let c = pending.pop().unwrap();
                queue_keys(&mut self.m, &[c]);
            }
            match bp {
                u32::MAX => self.m.run_frame(),
                EVERY => self.m.run_frame_each(at),
                _ => self.m.run_frame_hook(bp, at),
            }
            let tx = &self.m.sys.scc.b.tx;
            if pending.is_empty() && tx.len() > typed_at && tx.len() >= self.seen + PROMPT.len() && tx.ends_with(PROMPT) {
                let text = String::from_utf8_lossy(&tx[self.seen..tx.len() - PROMPT.len()]).into_owned();
                self.seen = tx.len();
                return Ok(Output { text, frames });
            }
        }
        let tx = &self.m.sys.scc.b.tx;
        Err(format!(
            "no prompt after {budget} frames; serial so far:\n{}\nscreen:\n{}",
            String::from_utf8_lossy(&tx[self.seen..]),
            screen(&self.m).join("\n")
        ))
    }
}

// The queue is bank 0's main RAM, written there directly as the Pythia
// host does (pythia_host.rs enqueue_key), not through the CPU's bus: a
// bus write follows RAMWRT, which a program may have on (show3200's
// pushes, graphics U9), and would land in bank $01.
fn queue_room(m: &mut Machine) -> u16 {
    let head = m.sys.mem.fast[KEYQ_HEAD as usize] as u16;
    let tail = m.sys.mem.fast[KEYQ_TAIL as usize] as u16;
    KEYQ_LEN - 1 - (tail.wrapping_sub(head) & (KEYQ_LEN - 1))
}

/// Append keys to the type-ahead queue (the caller checks the room).
fn queue_keys(m: &mut Machine, keys: &[u8]) {
    for &k in keys {
        let tail = m.sys.mem.fast[KEYQ_TAIL as usize] as u16;
        m.sys.mem.fast[(KEYQ_BUF + tail) as usize] = k;
        m.sys.mem.fast[KEYQ_TAIL as usize] = ((tail + 1) & (KEYQ_LEN - 1)) as u8;
    }
}

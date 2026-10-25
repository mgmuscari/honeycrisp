//! SCSI: the bus, the NCR 5380 that drives it, and the targets on it.
//!
//! Tags: [DS] the NCR 5380/53C80 SCSI Interface Chip Design Manual
//! (SP-1051, Mar 86; page numbers are the manual's own), [SCSI] the SCSI-1
//! standard (ANSI X3.131-1986) and its Common Command Set, [INF] inferred.
//!
//! The model works in signals, as the 5380 does [DS p8]: every device
//! drives its own `Lines`, and the bus is their wired-OR (all SCSI signals
//! are open-collector; `true` means asserted, as the manual's registers
//! show them [DS p10]). A target reacts to what the others drive, one
//! REQ/ACK edge at a time, so the host's own PIO and pseudo-DMA loops pace
//! every byte.

pub mod acoustic;
pub mod apm;
pub mod disk;
pub mod mech;
pub mod ncr5380;
pub mod room;

/// What one device drives onto the bus (or, resolved, what the bus carries).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub bsy: bool,
    pub sel: bool,
    pub atn: bool,
    pub ack: bool,
    pub rst: bool,
    pub req: bool,
    pub msg: bool,
    pub cd: bool,
    pub io: bool,
    pub data: u8,
    pub dbp: bool,
}

impl Lines {
    /// Wired-OR of two devices' drives.
    pub fn or(self, o: Lines) -> Lines {
        Lines {
            bsy: self.bsy | o.bsy, sel: self.sel | o.sel, atn: self.atn | o.atn,
            ack: self.ack | o.ack, rst: self.rst | o.rst, req: self.req | o.req,
            msg: self.msg | o.msg, cd: self.cd | o.cd, io: self.io | o.io,
            data: self.data | o.data, dbp: self.dbp | o.dbp,
        }
    }

    /// Drive `v` onto DB0-7 with its parity bit. [DS p8] "Data parity is
    /// odd": DBP is asserted when DB0-7 hold an even number of ones.
    pub fn drive_data(&mut self, v: u8) {
        self.data |= v;
        self.dbp |= v.count_ones() % 2 == 0;
    }

    /// The information-transfer phase on MSG, C/D, I/O.
    pub fn phase(&self) -> Phase {
        Phase::from_bits((self.msg as u8) << 2 | (self.cd as u8) << 1 | self.io as u8)
    }

    fn set_phase(&mut self, p: Phase) {
        let b = p as u8;
        self.msg = b & 4 != 0;
        self.cd = b & 2 != 0;
        self.io = b & 1 != 0;
    }
}

/// [DS p14] "SCSI Information Transfer Phases": the value is MSG<<2 |
/// C/D<<1 | I/O, the same order as the Target Command Register's low bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    DataOut = 0,
    DataIn = 1,
    Command = 2,
    Status = 3,
    /// MSG without C/D: "Unspecified" in the table.
    Unspecified0 = 4,
    Unspecified1 = 5,
    MsgOut = 6,
    MsgIn = 7,
}

impl Phase {
    pub fn from_bits(b: u8) -> Phase {
        match b & 7 {
            0 => Phase::DataOut, 1 => Phase::DataIn, 2 => Phase::Command, 3 => Phase::Status,
            4 => Phase::Unspecified0, 5 => Phase::Unspecified1, 6 => Phase::MsgOut, _ => Phase::MsgIn,
        }
    }
}

/// A device on the bus. `react` sees everything the *other* devices drive
/// and returns what this one drives now. It is called until the bus
/// settles, so it must be idempotent for an unchanged input: state moves
/// only on an edge the target remembers seeing.
pub trait ScsiTarget {
    /// Its SCSI ID (0-7): the data bit it answers selection on.
    fn id(&self) -> u8;
    /// `now` is the time in 14M ticks: a timed target holds REQ back until
    /// its mechanism has the data (scsi::mech).
    fn react(&mut self, bus: &Lines, now: u64) -> Lines;
    /// The target itself, for host code that knows its type (save, dirty).
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
    /// Its activity light lit at any time since the last call (none by
    /// default).
    fn take_led(&mut self) -> bool {
        false
    }
}

/// [SCSI] status byte GOOD.
pub const GOOD: u8 = 0x00;
/// [SCSI] status byte CHECK CONDITION.
pub const CHECK_CONDITION: u8 = 0x02;
/// [SCSI] message COMMAND COMPLETE.
pub const COMMAND_COMPLETE: u8 = 0x00;

/// What a device does with a command descriptor block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// No data phase: straight to STATUS.
    Status(u8),
    /// DATA IN these bytes, then STATUS.
    DataIn(Vec<u8>, u8),
    /// DATA OUT this many bytes, handed to `Device::data_out`.
    DataOut(usize),
}

/// The command layer of a target: what the bytes mean. `Target` does the
/// bus side (selection, phases, REQ/ACK) for any `Device`.
pub trait Device {
    fn command(&mut self, cdb: &[u8], now: u64) -> Reply;
    /// The DATA OUT bytes a `Reply::DataOut` asked for; returns the status.
    fn data_out(&mut self, cdb: &[u8], data: &[u8], now: u64) -> u8;
    /// The earliest tick byte `off` of the current DATA IN may go out.
    fn data_ready(&self, _off: usize) -> u64 {
        0
    }
    /// The earliest tick the current command's STATUS may go out.
    fn status_ready(&self) -> u64 {
        0
    }
    /// A MESSAGE OUT byte (IDENTIFY and the like).
    fn message(&mut self, _m: u8) {}
    /// RST on the bus.
    fn reset(&mut self) {}
}

/// [SCSI] §7.1.1: the CDB length from the group code (opcode bits 7-5):
/// group 0 is 6 bytes, groups 1 and 2 are 10, group 5 is 12. [INF] the
/// reserved and vendor groups (3, 4, 6, 7) are taken as 6 bytes; the
/// device answers them ILLEGAL REQUEST.
pub fn cdb_len(op: u8) -> usize {
    match op >> 5 {
        1 | 2 => 10,
        5 => 12,
        _ => 6,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum St {
    Free,
    /// Selected: BSY driven, waiting for the initiator to drop SEL.
    Selected,
    /// An information phase. `buf` holds the bytes to send (in phases) or
    /// those received so far (out phases); `want` is the out-phase count.
    Xfer { phase: Phase, buf: Vec<u8>, pos: usize, want: usize, acked: bool },
}

/// The bus side of a SCSI-1 target: answers selection at `id`, takes an
/// optional MESSAGE OUT (selection with ATN), then COMMAND, an optional
/// DATA IN/OUT, STATUS, MESSAGE IN (COMMAND COMPLETE) and bus free.
/// [SCSI] §5 (bus phases) and §6.1 (the REQ/ACK handshake): the target
/// asserts REQ; on ACK it takes (out) or has delivered (in) the byte and
/// drops REQ; once ACK drops it moves on.
pub struct Target<D: Device> {
    pub id: u8,
    pub dev: D,
    st: St,
    cdb: Vec<u8>,
    /// The status a DATA IN reply ends with.
    after_data: u8,
    /// [QPM] §2.4.6 p.2-8: the faceplate LED "lights at the beginning of
    /// a command and does not go off until the command is completed or
    /// aborted": on from the whole CDB to bus free (or RST). `lit`: on at
    /// any time since the last `take_led`.
    led: bool,
    lit: bool,
}

impl<D: Device> Target<D> {
    pub fn new(id: u8, dev: D) -> Self {
        Target { id, dev, st: St::Free, cdb: Vec::new(), after_data: GOOD, led: false, lit: false }
    }

    fn enter(&mut self, phase: Phase, buf: Vec<u8>, want: usize) {
        self.st = St::Xfer { phase, buf, pos: 0, want, acked: false };
    }

    fn status(&mut self, s: u8) {
        self.enter(Phase::Status, vec![s], 1);
    }

    /// A phase's last byte has been handshaken: what comes next.
    fn finish(&mut self, phase: Phase, buf: Vec<u8>, atn: bool, now: u64) {
        match phase {
            Phase::MsgOut => {
                for &m in &buf { self.dev.message(m); }
                // [SCSI] the initiator keeps ATN asserted while it has more
                // message bytes.
                if atn { self.enter(Phase::MsgOut, Vec::new(), 1) } else { self.enter(Phase::Command, Vec::new(), 1) }
            }
            Phase::Command => {
                if buf.len() == 1 && cdb_len(buf[0]) > 1 {
                    let want = cdb_len(buf[0]);
                    self.st = St::Xfer { phase: Phase::Command, buf, pos: 1, want, acked: false };
                    return;
                }
                self.cdb = buf;
                self.led = true;
                self.lit = true;
                match self.dev.command(&self.cdb.clone(), now) {
                    Reply::Status(s) => self.status(s),
                    Reply::DataIn(v, s) if v.is_empty() => self.status(s),
                    Reply::DataIn(v, s) => {
                        self.after_data = s;
                        let n = v.len();
                        self.enter(Phase::DataIn, v, n);
                    }
                    Reply::DataOut(0) => {
                        let s = self.dev.data_out(&self.cdb.clone(), &[], now);
                        self.status(s);
                    }
                    Reply::DataOut(n) => self.enter(Phase::DataOut, Vec::with_capacity(n), n),
                }
            }
            Phase::DataIn => {
                let s = self.after_data;
                self.status(s);
            }
            Phase::DataOut => {
                let s = self.dev.data_out(&self.cdb.clone(), &buf, now);
                self.status(s);
            }
            Phase::Status => self.enter(Phase::MsgIn, vec![COMMAND_COMPLETE], 1),
            // MESSAGE IN done: release BSY, bus free.
            _ => {
                self.st = St::Free;
                self.led = false;
            }
        }
    }
}

impl<D: Device + 'static> ScsiTarget for Target<D> {
    fn id(&self) -> u8 {
        self.id
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn take_led(&mut self) -> bool {
        let r = self.lit || self.led;
        self.lit = self.led;
        r
    }

    fn react(&mut self, bus: &Lines, now: u64) -> Lines {
        if bus.rst {
            // [SCSI] §5.2.2 hard reset: every device releases the bus.
            if self.st != St::Free { self.st = St::Free; }
            self.led = false;
            self.dev.reset();
            return Lines::default();
        }
        // At most one edge per call; the caller loops until nothing moves.
        match &mut self.st {
            St::Free => {
                // [SCSI] §5.1.3 selection: SEL true, BSY false, our ID bit on
                // the data bus, I/O false (true would be reselection).
                if bus.sel && !bus.bsy && !bus.io && bus.data & (1 << self.id) != 0 {
                    self.st = St::Selected;
                }
            }
            St::Selected => {
                if !bus.sel {
                    if bus.atn { self.enter(Phase::MsgOut, Vec::new(), 1) } else { self.enter(Phase::Command, Vec::new(), 1) }
                }
            }
            St::Xfer { phase, buf, pos, want, acked } => {
                let out = (*phase as u8) & 1 == 0;
                // Only an ACK answering a REQ we raised counts.
                let ready = match phase {
                    Phase::DataIn => self.dev.data_ready(*pos),
                    Phase::Status => self.dev.status_ready(),
                    _ => 0,
                };
                if !*acked && bus.ack && now >= ready {
                    if out { buf.push(bus.data); }
                    *pos += 1;
                    *acked = true;
                } else if *acked && !bus.ack {
                    *acked = false;
                    let len = if out { *want } else { buf.len() };
                    if *pos >= len {
                        let (p, b) = (*phase, std::mem::take(buf));
                        self.finish(p, b, bus.atn, now);
                    }
                }
            }
        }
        self.drive(now)
    }
}

impl<D: Device> Target<D> {
    fn drive(&self, now: u64) -> Lines {
        let mut l = Lines::default();
        match &self.st {
            St::Free => {}
            St::Selected => l.bsy = true,
            St::Xfer { phase, buf, pos, acked, .. } => {
                l.bsy = true;
                l.set_phase(*phase);
                // A timed device holds REQ until its data (or status) is ready.
                let ready = match phase {
                    Phase::DataIn => self.dev.data_ready(*pos),
                    Phase::Status => self.dev.status_ready(),
                    _ => 0,
                };
                l.req = !*acked && now >= ready;
                // In phases: the byte stays on the bus until ACK drops.
                let i = if *acked { pos.wrapping_sub(1) } else { *pos };
                if l.io && i < buf.len() { l.drive_data(buf[i]); }
            }
        }
        l
    }
}

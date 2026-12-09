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
//! | 7 CHALLENGE | per-boot nonce for the CAPS grant | — |
//! | 8 CAPS    | granted capabilities (b0 DMA) | grant: CHALLENGE^$FF, then the bits; any other first byte (e.g. 0) revokes all |
//! | 9 KILL    | — | $A5: drop everything, release /IRQ, refuse all work until /RST |
//! | A ATTACH  | b0: the host asks the IIgs's driver to start (Palimpsest's prompt reads it) | any value: taken |
//! | E VERSION | version | — |
//! | F ID      | 'P' | — |
//!
//! Reserved: registers 5, B-D and CONTROL b1-b5 read 0 and ignore writes;
//! drivers write 0 to them, so a later version can assign them.
//!
//! /IRQ = CONTROL.b7 and any CAUSE bit. STATUS.b7 shows a pending event
//! whether or not IRQs are enabled, so a polled driver works too.
//!
//! Mailbox: 16K, eight 2K pages. One frame format both ways, at offset 0 of
//! its page: `{seq u16, op u8, flags u8, len u16, crc16}` (little-endian)
//! then `len` payload bytes; crc is CRC-16/CCITT (poly $1021, init $FFFF)
//! over the payload. Requests go in page 0, announced by writing their op
//! to DOORBELL. Card frames appear in page 1, one at a time: the next is
//! posted only once the driver has cleared the CAUSE bit of the last.

use std::collections::VecDeque;

use crate::slot::SlotCard;

pub mod applesoft;
pub mod backend;
pub mod history;
/// The context size, and each part of the prompt's share of it.
pub mod budget;
/// TcpStream + rustls on a worker thread: not in the browser.
#[cfg(not(target_arch = "wasm32"))]
pub mod http;
/// The agent loop as a state machine, and its keyboard targets.
pub mod machine;
pub mod trajectory;
pub mod profile;
pub mod context;
/// The Palimpsest target: Threadsnake through EXEC, EVAL and STATE (P4).
pub mod palimpsest;
/// The agent's file tools: read, write and edit through the guest's own I/O.
pub mod files;
/// A text picture of the super hi-res screen, for the agent.
pub mod picture;
/// Prompts, schemas, the request body and reply parsing: no transport.
pub mod wire;
/// The browser's backend: the agent polled per frame, the model called by the page.
pub mod link;
use backend::{Backend, Echo, Event, Request};

pub const VERSION: u8 = 1;
/// CAPS bits. Each is off until the IIgs grants it.
pub const CAP_DMA: u8 = 0x01;
/// KEY_INJECT and MOUSE_TO.
pub const CAP_INPUT: u8 = 0x02;
pub const CAP_TOOLBOX: u8 = 0x04;
/// WRITE_MEM outside display memory. Code-equivalent: any RAM can hold a
/// 65816 routine, so this is as total as CAP_INPUT/CAP_TOOLBOX.
pub const CAP_MEMORY: u8 = 0x08;
const CAP_ALL: u8 = CAP_DMA | CAP_INPUT | CAP_TOOLBOX | CAP_MEMORY;

/// Display memory a WRITE_MEM may reach with no capability: text/lores
/// ($0400-$0BFF) and hires/SHR ($2000-$9FFF) in the Mega II banks $E0/$E1.
/// These are physical addresses the soft switches can't alias, and nothing
/// executes from them.
fn is_display_mem(addr: u32, len: usize) -> bool {
    let bank = addr >> 16;
    if bank != 0xE0 && bank != 0xE1 || len == 0 { return false; }
    let (a, end) = ((addr & 0xFFFF) as usize, (addr & 0xFFFF) as usize + len);
    end <= 0x1_0000 && ((a >= 0x0400 && end <= 0x0C00) || (a >= 0x2000 && end <= 0xA000))
}

/// SOFT_SWITCH is an enumerated allowlist of display switches, not a range:
/// video modes, 80-column/altchar, and the text colour. Never ADB, disk,
/// RTC, interrupt-enable or memory-map registers (those change state the
/// agent must not touch and can't be undone by a display check).
fn is_display_switch(addr: u16) -> bool {
    matches!(addr,
        0xC050..=0xC057   // text/graphics, mix, page2, hires toggles
        | 0xC05E | 0xC05F // AN3 (double hi-res)
        | 0xC00C..=0xC00F // 80VID, ALTCHAR
        | 0xC021          // monochrome
        | 0xC022)         // text/background colour
}

/// Does `[addr, addr+len)` (16-bit, any bank) touch $C000-$CFFF, or wrap?
fn hits_c_space(addr: u16, len: usize) -> bool {
    let end = addr as usize + len;
    len == 0 || end > 0x1_0000 || (addr as usize) < 0xD000 && end > 0xC000
}

/// The mandatory deny set, enforced by the card's own firmware on every
/// proposal before the driver sees it; no allowlist can loosen it.
/// The card can't see the IIgs memory map, so it is conservative: in the
/// I/O banks ($00/$01/$E0/$E1) all of $C000-$CFFF is out (the card's own
/// registers, $Cn00 and $C800 space, every soft switch outside SOFT_SWITCH,
/// and I/O reads, which have side effects), as is any range that crosses a
/// bank. SOFT_SWITCH may name only $C011-$C07F outside the memory-map,
/// slot-select, DMA-bank and keyboard switches, and never $C080-$C0FF
/// (language card and every slot's /DEVSEL, the card's own included).
/// Also the ROM's RAM shadows of $C02D ($E1:0138/0139, $E1:02E0-02E7,
/// $E1:0318: the ROM reloads $C02D from them).
fn mandatory_denied(a: &Action) -> bool {
    let io_bank = |b: u32| matches!(b, 0x00 | 0x01 | 0xE0 | 0xE1);
    let mem = |addr: u32, len: usize| {
        let bank = addr >> 16;
        let a16 = addr as u16;
        let shadows = bank == 0xE1 && [(0x0138, 0x0139), (0x02E0, 0x02E7), (0x0318, 0x0318)]
            .iter().any(|&(lo, hi)| (a16 as usize) <= hi && a16 as usize + len > lo);
        let wraps = len == 0 || a16 as usize + len > 0x1_0000;
        let rom = bank >= 0xFC; // ROM banks: never writable
        wraps || rom || shadows || io_bank(bank) && hits_c_space(a16, len)
    };
    match a {
        Action::ReadMem { addr, len } => mem(*addr, *len as usize),
        Action::WriteMem { addr, data } => mem(*addr, data.len()),
        Action::SoftSwitch { addr, .. } => !is_display_switch(*addr),
        Action::KeyInject(_) | Action::MouseTo { .. } | Action::ToolboxCall { .. } => false,
        // Full control (docs/design/pythia-palimpsest.md): the code runs in
        // the driver's language, which has no deny set of its own.
        Action::Exec { .. } | Action::Eval { .. } | Action::Drive { .. } | Action::State
        | Action::Frames | Action::Steer { .. } | Action::Catch { .. } => false,
    }
}
/// Why the card refused a proposal: the `value` of the denied verdict it
/// sends the backend.
pub mod refusal {
    pub const NO_CAPABILITY: u8 = 1;
    pub const DENY_SET: u8 = 2;
    pub const PROTECTED: u8 = 3;
}

/// The only value KILL acts on, so a stray write can't fire it.
pub const KILL_KEY: u8 = 0xA5;
/// How long after a KILL in a full-control session (the card has posted
/// code: `code_posted`) the card asserts /RES: a grace for the driver's
/// cooperative stop to print KeyboardInterrupt (mailbox #39).
pub const KILL_RESET_TICKS: u64 = crate::timing::TICKS_PER_SECOND / 4;
pub const MAILBOX: usize = 16 * 1024;
pub const PAGE: usize = 0x800;

pub mod reg {
    pub const STATUS: u8 = 0;
    pub const CONTROL: u8 = 1;
    pub const DOORBELL: u8 = 2;
    pub const PAGE: u8 = 3;
    pub const CAUSE: u8 = 4;
    pub const SEQ: u8 = 6;
    pub const CHALLENGE: u8 = 7;
    pub const CAPS: u8 = 8;
    pub const KILL: u8 = 9;
    pub const ATTACH: u8 = 0xA;
    /// b0 = 1: the host turned the debugger on (`--agent-debug`), so an
    /// uncaught error at `>>>` pauses (P6, trigger (b)). Bus writes are
    /// ignored; KILLED reads 0.
    pub const DEBUG: u8 = 0xB;
    pub const VERSION: u8 = 0xE;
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

/// Mailbox ops. IIgs -> card below $80, card -> IIgs from $80.
pub mod op {
    pub const PROMPT: u8 = 0x01;
    pub const GENERATE: u8 = 0x02;
    pub const CANCEL: u8 = 0x03;
    pub const RESULT: u8 = 0x04;
    pub const AUDIT_READ: u8 = 0x05;
    /// Start an agent loop; the goal is the pending PROMPT text.
    pub const AGENT: u8 = 0x06;
    /// Copy the reasoning history into a response frame.
    pub const HISTORY_READ: u8 = 0x07;
    /// Empty the reasoning history (clears a KILL quarantine too).
    pub const CLEAR: u8 = 0x08;
    /// Release a KILL quarantine: the history may feed prompts again. The
    /// driver rings this only after a hardware-$C000 confirm.
    pub const KEEP: u8 = 0x09;
    /// Driver declares its protected regions and writable data buffers.
    /// Accepted only before the grant latch closes.
    pub const DECLARE: u8 = 0x0A;
    /// The guest opened a pause (a `Pause` note) or, empty, closed it (P6).
    /// Kept for the host; never reaches the backend, so no model call.
    pub const PAUSED: u8 = 0x0B;
    pub const TOKENS: u8 = 0x81;
    pub const PROPOSE: u8 = 0x82;
    pub const ERROR: u8 = 0x83;
    pub const AUDIT: u8 = 0x84;
    pub const HISTORY: u8 = 0x85;
}

/// Mailbox frame header: flags byte is `version << 4 | flags`. A later
/// version can change the layout; the card rejects any other version.
pub const HEADER_VERSION: u8 = 1;
/// Frame flags (low nibble of the flags byte). b0 = last chunk of a response.
pub const LAST: u8 = 0x01;
pub const HEADER: usize = 8;
/// Largest payload in one 2K page.
pub const MAX_PAYLOAD: usize = PAGE - 1 - HEADER;

/// ERROR frame payload codes.
pub mod error {
    pub const CRC: u8 = 1;
    pub const OP_MISMATCH: u8 = 2;
    pub const UNKNOWN_OP: u8 = 3;
    pub const TOO_LONG: u8 = 4;
    pub const BACKEND: u8 = 5;
    /// RESULT for a seq that isn't an outstanding proposal.
    pub const NO_SUCH_PROPOSAL: u8 = 6;
    /// Refused while a proposal is outstanding.
    pub const AGENT_BUSY: u8 = 7;
    /// Request header carried an unsupported header version.
    pub const BAD_VERSION: u8 = 8;
    /// DECLARE arrived after the grant latch closed.
    pub const LATCHED: u8 = 9;
    /// The session ended because it was cancelled (CANCEL, or the host):
    /// the backend's `CANCELLED` end, as its own code (mailbox #35).
    pub const CANCELLED: u8 = 10;
    /// A request whose payload doesn't parse (a PAUSED note).
    pub const MALFORMED: u8 = 11;

    /// What a code means, for a person (the panel; the guest's driver
    /// has the same words).
    pub fn describe(code: u8) -> &'static str {
        match code {
            CRC => "bad CRC",
            OP_MISMATCH => "op mismatch",
            UNKNOWN_OP => "unknown op",
            TOO_LONG => "request too long",
            BACKEND => "backend failed",
            NO_SUCH_PROPOSAL => "no such proposal",
            AGENT_BUSY => "agent busy",
            BAD_VERSION => "bad header version",
            LATCHED => "latched",
            CANCELLED => "cancelled",
            MALFORMED => "malformed request",
            _ => "unknown error",
        }
    }
}

/// The action vocabulary of agent mode. Closed for the mediated targets
/// (Applesoft, the keyboard): there, nothing runs code. Palimpsest's
/// driver (docs/design/pythia-palimpsest.md, P2) adds full control: EXEC,
/// EVAL and STATE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    ReadMem { addr: u32, len: u16 },
    WriteMem { addr: u32, data: Vec<u8> },
    /// Touch a soft switch: read it (`None`) or write `Some(value)`.
    SoftSwitch { addr: u16, write: Option<u8> },
    KeyInject(u8),
    /// `call` is the toolbox call number (function << 8 | tool set).
    ToolboxCall { call: u16, params: Vec<u8> },
    /// Move the pointer to (x, y) in display pixels, button state.
    MouseTo { x: u16, y: u16, button: bool },
    /// Run Threadsnake statements in the session's globals (`frame` =
    /// `GLOBALS`) or in an open pause's frame (P6); the verdict's data is
    /// an `ExecResult`.
    Exec { frame: u16, source: Vec<u8> },
    /// Run a program the agent will drive across its turns, in the session's
    /// globals (docs/design/agent-live-keys.md): as EXEC, but input() reads a
    /// line, and the verdict is owed until it ends. Same fields as EXEC, its
    /// frame always `GLOBALS`.
    Drive { source: Vec<u8> },
    /// Evaluate a Threadsnake expression, as EXEC; `ExecResult::repr` has
    /// its repr.
    Eval { frame: u16, source: Vec<u8> },
    /// The session's state: its globals with their types and reprs, the
    /// last output, the display mode, the text page; the verdict's data is
    /// a `StateResult`.
    State,
    /// The open pause's frame chain (P6); the verdict's data is a
    /// `FramesResult`.
    Frames,
    /// How a paused raise goes on, at `frame` (0 innermost; u16, as every
    /// frame index: a stack can be 900 deep, mailbox #7), with the
    /// expression `source` where the action takes one (P6). The verdict's
    /// data is the resumed code's `ExecResult`.
    Steer { act: SteerAct, frame: u16, source: Vec<u8> },
    /// Pause at a raise of these classes (space-separated; empty clears),
    /// even one a handler would catch (P6, trigger (c)).
    Catch { names: Vec<u8> },
}

/// A STEER's action byte (design P6; return, raise and retry are P6c's,
/// signed off as a one-way door: Definitions 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteerAct {
    /// The raise continues exactly as if there had been no pause.
    Unwind = 0,
    /// At a `breakpoint()` only: it returns None.
    Continue = 1,
    /// Frames 0 to N-1 are discarded (their finallys run); frame N
    /// returns the value of `source`, evaluated in N first.
    Return = 2,
    /// Frames 0 to N-1 are discarded; frame N raises `source`'s exception.
    Raise = 3,
    /// Frames 0 to N-1 are discarded; frame N starts again at its entry,
    /// its locals as they are now. Not for a generator or the base frame.
    Retry = 4,
}

/// What opened a pause (FRAMES's and PAUSED's trigger byte).
pub mod trigger {
    /// An uncaught error in the agent's own EXEC or EVAL: (a).
    pub const AGENT: u8 = 0;
    /// An uncaught error at `>>>`, with the debugger on: (b).
    pub const UNCAUGHT: u8 = 1;
    /// `breakpoint()`: (c).
    pub const BREAKPOINT: u8 = 2;
    /// A raise matching the CATCH filter: (c).
    pub const CATCH: u8 = 3;
}

/// A paused frame's flags.
pub mod frame_flag {
    pub const GENERATOR: u8 = 0x01;
    /// The chain's base frame (the EXEC's code, or the program's).
    pub const BASE: u8 = 0x02;
}

/// EXEC's and EVAL's frame index for the session's globals (P6: frame
/// indexes are u16, mailbox #7).
pub const GLOBALS: u16 = 0xFFFF;

/// A RESULT's value is a bitset, for EXEC, EVAL and STEER (mailbox #62).
/// b0: a pause is open after this (the code raised and is parked; its
/// `ExecResult` holds the error line and the output so far).
pub const PAUSED: u8 = 1;

/// b1: a `finally` in a frame the steer discarded returned or broke out,
/// swallowing it; the code went on from there (P6c).
pub const STEER_CANCELLED: u8 = 2;

/// b2: the steer's expression raised: nothing was discarded, no `finally`
/// ran, and the pause stays open (b0 is set too); the data is the
/// expression's error (P6c, #62).
pub const NOT_APPLIED: u8 = 4;

/// Driver refusals of P6's kinds (a denied verdict's value).
pub mod pause_refusal {
    pub const NO_PAUSE: u8 = 4;
    pub const NO_SUCH_FRAME: u8 = 5;
    pub const NOT_OFFERED: u8 = 6;
    /// A CATCH named something that isn't an exception class (P6b-2).
    pub const NO_SUCH_CLASS: u8 = 7;
}

/// Reads u8s, u16s (little-endian) and u16-length fields off a payload.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }

    fn word(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn field(&mut self) -> Option<Vec<u8>> {
        let n = self.word()? as usize;
        let f = self.0.get(..n)?.to_vec();
        self.0 = &self.0[n..];
        Some(f)
    }
}

fn put_field(v: &mut Vec<u8>, f: &[u8]) {
    v.extend((f.len() as u16).to_le_bytes());
    v.extend(f);
}

impl Action {
    /// PROPOSE payload: kind byte, then the fields little-endian.
    /// 1 READ_MEM addr24 len16 · 2 WRITE_MEM addr24 len16 data ·
    /// 3 SOFT_SWITCH addr16 rw(0 read, 1 write) value · 4 KEY_INJECT key ·
    /// 5 TOOLBOX_CALL call16 params · 6 MOUSE_TO x16 y16 button ·
    /// 7 EXEC frame16 len16 source · 8 EVAL frame16 len16 source · 9 STATE ·
    /// 10 FRAMES · 11 STEER act frame16 len16 source · 12 CATCH len16 names ·
    /// 13 DRIVE frame16 len16 source
    pub fn encode(&self) -> Vec<u8> {
        let a24 = |a: u32| [a as u8, (a >> 8) as u8, (a >> 16) as u8];
        match self {
            Action::ReadMem { addr, len } => [&[1][..], &a24(*addr), &len.to_le_bytes()].concat(),
            Action::WriteMem { addr, data } => {
                [&[2][..], &a24(*addr), &(data.len() as u16).to_le_bytes(), data].concat()
            }
            Action::SoftSwitch { addr, write } => {
                let [lo, hi] = addr.to_le_bytes();
                vec![3, lo, hi, write.is_some() as u8, write.unwrap_or(0)]
            }
            Action::KeyInject(k) => vec![4, *k],
            Action::ToolboxCall { call, params } => [&[5][..], &call.to_le_bytes(), params].concat(),
            Action::MouseTo { x, y, button } => {
                [&[6][..], &x.to_le_bytes(), &y.to_le_bytes(), &[*button as u8]].concat()
            }
            Action::Exec { frame, source } => {
                [&[7][..], &frame.to_le_bytes(), &(source.len() as u16).to_le_bytes(), source].concat()
            }
            Action::Eval { frame, source } => {
                [&[8][..], &frame.to_le_bytes(), &(source.len() as u16).to_le_bytes(), source].concat()
            }
            Action::Drive { source } => {
                [&[13][..], &GLOBALS.to_le_bytes(), &(source.len() as u16).to_le_bytes(), source].concat()
            }
            Action::State => vec![9],
            Action::Frames => vec![10],
            Action::Steer { act, frame, source } => {
                [&[11, *act as u8][..], &frame.to_le_bytes(), &(source.len() as u16).to_le_bytes(), source].concat()
            }
            Action::Catch { names } => [&[12][..], &(names.len() as u16).to_le_bytes(), names].concat(),
        }
    }

    /// The action in a few words, as the agent's HISTORY says it
    /// (`exec "print(x)" (+3 lines)`): the guest's bytes through
    /// `guest_text`.
    pub fn summary(&self) -> String {
        let at = |frame: u16| if frame == GLOBALS { String::new() } else { format!(" in frame {frame}") };
        let one_line = |b: &[u8]| guest_text(b);
        match self {
            Action::ReadMem { addr, len } => format!("read ${addr:06X} ({len} bytes)"),
            Action::WriteMem { addr, data } => format!("write ${addr:06X} ({} bytes)", data.len()),
            Action::SoftSwitch { addr, write: None } => format!("read switch ${addr:04X}"),
            Action::SoftSwitch { addr, write: Some(v) } => format!("write ${v:02X} to switch ${addr:04X}"),
            Action::KeyInject(k) => format!("key {:?}", guest_text(&[k & 0x7F])),
            Action::ToolboxCall { call, .. } => format!("toolbox call ${call:04X}"),
            Action::MouseTo { x, y, button } => format!("mouse to ({x}, {y}){}", if *button { ", button down" } else { "" }),
            Action::Exec { frame, source } => format!("exec{} {}", at(*frame), first_line(source)),
            Action::Eval { frame, source } => format!("eval{} {}", at(*frame), one_line(source)),
            Action::Drive { source } => format!("run {}", first_line(source)),
            Action::State => "state".into(),
            Action::Frames => "frames".into(),
            Action::Steer { act, frame, source } => match act {
                SteerAct::Unwind => "unwind".into(),
                SteerAct::Continue => "continue".into(),
                SteerAct::Return => format!("return {frame} {}", one_line(source)),
                SteerAct::Raise => format!("raise {frame} {}", one_line(source)),
                SteerAct::Retry => format!("retry {frame}"),
            },
            Action::Catch { names } if names.is_empty() => "catch: clear".into(),
            Action::Catch { names } => format!("catch {}", one_line(names)),
        }
    }

    /// What came of it, from its RESULT, as the agent's HISTORY says it:
    /// an EXEC's or EVAL's (or a steer's) ExecResult as one line.
    fn outcome(&self, verdict: u8, value: u8, data: &[u8]) -> String {
        match (Verdict::from(verdict), self) {
            (Verdict::Executed, Action::Exec { .. } | Action::Drive { .. }) => palimpsest::resumed(value, data, false),
            (Verdict::Executed, Action::Eval { .. }) => palimpsest::resumed(value, data, true),
            (Verdict::Executed, Action::Steer { .. }) if data.is_empty() => "the program went on".into(),
            (Verdict::Executed, Action::Steer { .. }) => palimpsest::resumed(value, data, palimpsest::has_repr(data)),
            (Verdict::Executed, _) => "done".into(),
            (Verdict::Denied, _) => format!("denied (reason {value})"),
            (Verdict::Declined, _) => "declined".into(),
            (Verdict::Other(v), _) => format!("failed (verdict {v})"),
        }
    }

    /// The source an EXEC or EVAL runs.
    pub fn source(&self) -> Option<&[u8]> {
        match self {
            Action::Exec { source, .. } | Action::Eval { source, .. } | Action::Drive { source } => Some(source),
            _ => None,
        }
    }

    /// What the audit log digests before the driver can act on it: the
    /// source of an EXEC or EVAL, the whole of a STEER or CATCH after its
    /// kind (mailbox #12).
    fn audited(&self) -> Option<Vec<u8>> {
        match self {
            Action::Steer { .. } | Action::Catch { .. } => Some(self.encode()[1..].to_vec()),
            _ => self.source().map(<[u8]>::to_vec),
        }
    }

    /// Only Palimpsest's driver answers these: a session that posts one is
    /// full control.
    fn is_code(&self) -> bool {
        matches!(self, Action::Exec { .. } | Action::Eval { .. } | Action::Drive { .. } | Action::State
            | Action::Frames | Action::Steer { .. } | Action::Catch { .. })
    }
}

/// A paused frame, as FRAMES gives it: the function, its line, its flags
/// (`frame_flag`), the count of its locals and those given, each given
/// one's name, type and bounded repr.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PauseFrame {
    pub function: Vec<u8>,
    pub line: u16,
    pub flags: u8,
    pub total: u16,
    pub locals: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>,
}

/// What a FRAMES left, in its verdict's data (P6), fields as STATE's
/// (mailbox #63): the exception's class and message, the trigger, the
/// count of frames and of those given, then each given frame, innermost
/// first: function, line u16, flags u8, locals total u16 and given u16,
/// and each given local's name, type and repr. A driver short of room
/// gives fewer frames or locals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramesResult {
    pub class: Vec<u8>,
    pub message: Vec<u8>,
    pub trigger: u8,
    pub total: u16,
    pub frames: Vec<PauseFrame>,
}

impl FramesResult {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::new();
        put_field(&mut v, &self.class);
        put_field(&mut v, &self.message);
        v.push(self.trigger);
        v.extend(self.total.to_le_bytes());
        v.extend((self.frames.len() as u16).to_le_bytes());
        for f in &self.frames {
            put_field(&mut v, &f.function);
            v.extend(f.line.to_le_bytes());
            v.push(f.flags);
            v.extend(f.total.to_le_bytes());
            v.extend((f.locals.len() as u16).to_le_bytes());
            for (n, t, r) in &f.locals {
                for x in [n, t, r] { put_field(&mut v, x); }
            }
        }
        v
    }

    /// None unless `d` is exactly one FramesResult.
    pub fn decode(d: &[u8]) -> Option<FramesResult> {
        let mut d = Fields(d);
        let (class, message, trigger, total) = (d.field()?, d.field()?, d.byte()?, d.word()?);
        let mut frames = vec![];
        for _ in 0..d.word()? {
            let (function, line, flags, total) = (d.field()?, d.word()?, d.byte()?, d.word()?);
            let mut locals = vec![];
            for _ in 0..d.word()? {
                locals.push((d.field()?, d.field()?, d.field()?));
            }
            frames.push(PauseFrame { function, line, flags, total, locals });
        }
        d.0.is_empty().then_some(FramesResult { class, message, trigger, total, frames })
    }
}

impl FramesResult {
    /// Where it stopped, as the guest's PAUSED note says it.
    pub fn pause(&self) -> Pause {
        let (function, line) = self.frames.first().map_or((b"?".to_vec(), 0), |f| (f.function.clone(), f.line));
        Pause { trigger: self.trigger, frames: self.total, line, class: self.class.clone(), message: self.message.clone(), function }
    }
}

/// The one way bytes from the card or guest memory become text (mailbox
/// #32): printable ASCII as it is, every other byte as \xNN. The IIgs's
/// text is 7-bit, so nothing real is lost; and with no UTF-8 decode, no
/// newline, U+2028 or ESC from the guest reaches a prompt, the panel or
/// the terminal.
pub fn guest_text(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len());
    for &c in b {
        if (0x20..=0x7E).contains(&c) { s.push(c as char) } else { s.push_str(&format!("\\x{c:02X}")) }
    }
    s
}

/// Source's first line, quoted, and how many more there are:
/// `"import iigs" (+3 lines)`, as palimpsest.rs heads an exec.
fn first_line(source: &[u8]) -> String {
    let mut l = source.strip_suffix(b"\n").unwrap_or(source).split(|&c| c == b'\n');
    let first = guest_text(l.next().unwrap_or(&[]));
    let more = l.count();
    if more > 0 { format!("{first:?} (+{more} lines)") } else { format!("{first:?}") }
}

/// `guest_text` line by line, for text that keeps its lines (a goal sent
/// with PROMPT): each line is escaped, and the lines stay lines.
pub fn guest_lines(b: &[u8]) -> String {
    b.split(|&c| c == b'\n').map(guest_text).collect::<Vec<_>>().join("\n")
}

/// The guest's PAUSED note (P6): where a pause stopped, for the host's
/// panel. Trigger u8, frames u16, line u16, then class, message and
/// function as u16-length fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pause {
    pub trigger: u8,
    pub frames: u16,
    pub line: u16,
    pub class: Vec<u8>,
    pub message: Vec<u8>,
    pub function: Vec<u8>,
}

impl Pause {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.trigger];
        v.extend(self.frames.to_le_bytes());
        v.extend(self.line.to_le_bytes());
        for f in [&self.class, &self.message, &self.function] { put_field(&mut v, f); }
        v
    }

    /// None unless `d` is exactly one note.
    pub fn decode(d: &[u8]) -> Option<Pause> {
        let mut d = Fields(d);
        let p = Pause { trigger: d.byte()?, frames: d.word()?, line: d.word()?,
            class: d.field()?, message: d.field()?, function: d.field()? };
        d.0.is_empty().then_some(p)
    }

    /// "ZeroDivisionError in f, line 3" ("breakpoint() in f, line 3").
    pub fn at(&self) -> String {
        let what = if self.trigger == trigger::BREAKPOINT { "breakpoint()".into() } else { guest_text(&self.class) };
        format!("{what} in {}, line {}", guest_text(&self.function), self.line)
    }

    /// "ZeroDivisionError: division by zero in f, line 3 (2 frames)".
    pub fn summary(&self) -> String {
        let what = match (self.trigger, self.message.is_empty()) {
            (trigger::BREAKPOINT, _) => "breakpoint()".into(),
            (_, true) => guest_text(&self.class),
            (_, false) => format!("{}: {}", guest_text(&self.class), guest_text(&self.message)),
        };
        let k = if self.frames == 1 { "frame" } else { "frames" };
        format!("{what} in {}, line {} ({} {k})", guest_text(&self.function), self.line, self.frames)
    }
}

/// What an EXEC or EVAL left, in its verdict's data: three fields, each a
/// u16 length (little-endian) and its bytes: what it printed, the
/// expression's repr (EVAL), and the error's line if one was raised
/// (CPython's last line, `NameError: name 'y' is not defined`). A driver
/// short of room cuts the output first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecResult {
    pub output: Vec<u8>,
    pub repr: Vec<u8>,
    pub error: Vec<u8>,
}

impl ExecResult {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::new();
        for f in [&self.output, &self.repr, &self.error] {
            v.extend((f.len() as u16).to_le_bytes());
            v.extend(f.iter());
        }
        v
    }

    pub fn decode(mut d: &[u8]) -> Option<ExecResult> {
        let mut field = || {
            let n = u16::from_le_bytes([*d.first()?, *d.get(1)?]) as usize;
            let f = d.get(2..2 + n)?.to_vec();
            d = &d[2 + n..];
            Some(f)
        };
        Some(ExecResult { output: field()?, repr: field()?, error: field()? })
    }
}

/// What a STATE left, in its verdict's data (mailbox #63): u16 counts of
/// the globals and of those given, then for each given one its name, type
/// and repr (cut to 60 characters, ending `...`), then the last output, the
/// display mode and the text page's 24 rows, each a u16 length
/// (little-endian) and its bytes. Fields, not text, so nothing a program
/// prints can pass for another section. A driver short of room gives
/// fewer globals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateResult {
    pub total: u16,
    pub globals: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    pub output: Vec<u8>,
    pub mode: Vec<u8>,
    pub rows: Vec<Vec<u8>>,
}

/// Empty, with the text page's 24 (empty) rows, as every STATE has, so it
/// round-trips through encode and decode.
impl Default for StateResult {
    fn default() -> Self {
        StateResult { total: 0, globals: vec![], output: vec![], mode: vec![], rows: vec![vec![]; Self::ROWS] }
    }
}

impl StateResult {
    pub const ROWS: usize = 24;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(self.total.to_le_bytes());
        v.extend((self.globals.len() as u16).to_le_bytes());
        let fields = self.globals.iter().flat_map(|(n, t, r)| [n, t, r])
            .chain([&self.output, &self.mode]).chain(&self.rows);
        for f in fields {
            v.extend((f.len() as u16).to_le_bytes());
            v.extend(f.iter());
        }
        v
    }

    /// None unless `d` is exactly one StateResult.
    pub fn decode(mut d: &[u8]) -> Option<StateResult> {
        let mut word = || {
            let n = u16::from_le_bytes([*d.first()?, *d.get(1)?]);
            d = &d[2..];
            Some(n)
        };
        let total = word()?;
        let given = word()?;
        let mut field = || {
            let n = u16::from_le_bytes([*d.first()?, *d.get(1)?]) as usize;
            let f = d.get(2..2 + n)?.to_vec();
            d = &d[2 + n..];
            Some(f)
        };
        let mut s = StateResult { total, ..StateResult::default() };
        for _ in 0..given {
            s.globals.push((field()?, field()?, field()?));
        }
        s.output = field()?;
        s.mode = field()?;
        for row in s.rows.iter_mut() {
            *row = field()?;
        }
        d.is_empty().then_some(s)
    }
}

/// FNV-1a, 32 bits: the audit log's digest of the code an EXEC or EVAL ran.
pub fn fnv1a(b: &[u8]) -> u32 {
    b.iter().fold(0x811C_9DC5u32, |h, &c| (h ^ c as u32).wrapping_mul(0x0100_0193))
}

/// The driver's answer to a proposal (RESULT payload byte 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Executed,
    Denied,
    /// "Ask me" and the user said no.
    Declined,
    Other(u8),
}

impl From<u8> for Verdict {
    fn from(v: u8) -> Self {
        match v { 0 => Verdict::Executed, 1 => Verdict::Denied, 2 => Verdict::Declined, x => Verdict::Other(x) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditEntry {
    Proposed { seq: u16, action: Action },
    Verdict { seq: u16, verdict: Verdict, value: u8 },
    Killed,
    /// The card itself refused to post a proposal (mandatory deny set or a
    /// capability not granted); the driver never saw it.
    Refused { action: Action },
    /// A capability grant was attempted after the window latched shut (at
    /// the first proposal since /RST): only planted code tries this.
    GrantRefused,
    /// A DECLARE arrived after the latch closed.
    DeclareRefused,
    /// A KEEP (un-quarantine) arrived after the latch closed.
    KeepRefused,
    /// DMA performed (16-bit address: the card can't see the bank).
    Dma { addr: u16, len: u16 },
    DmaRefused { addr: u16, len: u16, why: DmaRefusal },
    /// Code posted to the driver (EXEC 7, EVAL 8): its length and FNV-1a
    /// digest, logged before the driver can run it.
    Code { seq: u16, kind: u8, len: u16, hash: u32 },
    /// The card pulled /RES: a KILL in a full-control session.
    KillReset,
    /// An agent's key, put in the type-ahead queue for a driven program.
    Key { key: u8 },
    /// A PROMPT, GENERATE or AGENT arrived while a session ran: refused
    /// with no frame and nothing submitted (mailbox #46 (a)); only code
    /// poking the card does this.
    BusyRefused { op: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmaRefusal {
    /// The physical switch is off.
    Switch,
    /// No session grant in CAPS.
    Grant,
    /// Target outside what DMA may ever touch ($C000-$CFFF, bank wrap).
    Policy,
}

/// The card's audit ring as the host sees it. The card appends; holders of
/// this handle (the host bridge, tests) can only read. Nothing the backend
/// sends can reach it except through the card's own bookkeeping.
#[derive(Clone, Default)]
pub struct AuditLog(std::sync::Arc<std::sync::Mutex<Vec<AuditEntry>>>);

impl AuditLog {
    pub fn entries(&self) -> Vec<AuditEntry> {
        self.0.lock().unwrap().clone()
    }

    fn push(&self, e: AuditEntry) {
        self.0.lock().unwrap().push(e);
    }
}

/// A seed from OS randomness (std's per-instance randomized hasher keys).
fn os_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() as u32 | 1
}

/// The agent's reasoning scratch space: one record per step, model-written
/// and therefore untrusted. It may seed the next prompt but never touches
/// capabilities, policy or DMA. Card-owned: no bus cycle writes it; the bus
/// can only copy it out (HISTORY_READ). Survives KILL and /RST; KILL
/// quarantines it (kept for forensics, excluded from prompts until KEEP or
/// CLEAR); emptied by CLEAR.
struct Step {
    goal: Vec<u8>,
    reasoning: Vec<u8>,
    action: Action,
    verdict: u8,
    value: u8,
    /// What came of it, as text (`Action::outcome`), once its RESULT is in.
    outcome: String,
    frame_hash: u32,
}

impl Step {
    /// One line for the prompt, as the agent's HISTORY has it:
    /// "<reasoning> -> <action>: <outcome>".
    fn render(&self) -> Vec<u8> {
        let mut v = b"- ".to_vec();
        if !self.reasoning.is_empty() {
            v.extend(&self.reasoning);
            v.extend(b" -> ");
        }
        v.extend(format!("{}: {}", self.action.summary(), self.outcome).into_bytes());
        v
    }

    /// Fixed-size audit-style record for HISTORY_READ:
    /// [action kind, verdict, value, frame_hash u32 LE, reasoning_len u16 LE, reasoning...].
    fn encode(&self) -> Vec<u8> {
        let kind = self.action.encode()[0];
        let rlen = self.reasoning.len().min(64);
        let mut v = vec![kind, self.verdict, self.value];
        v.extend(self.frame_hash.to_le_bytes());
        v.extend((rlen as u16).to_le_bytes());
        v.extend(&self.reasoning[..rlen]);
        v
    }

    fn bytes(&self) -> usize {
        self.goal.len() + self.reasoning.len() + self.action.summary().len() + self.outcome.len() + 16
    }
}

struct History {
    budget: usize,
    digest: Vec<u8>,
    steps: VecDeque<Step>,
    quarantined: bool,
}

impl History {
    fn new(budget: usize) -> Self {
        History { budget, digest: Vec::new(), steps: VecDeque::new(), quarantined: false }
    }

    fn used(&self) -> usize {
        self.digest.len() + self.steps.iter().map(Step::bytes).sum::<usize>()
    }

    /// Append a step; fold the oldest into the running digest while over budget.
    fn append(&mut self, step: Step) {
        self.steps.push_back(step);
        while self.used() > self.budget && !self.steps.is_empty() {
            let old = self.steps.pop_front().unwrap();
            self.digest.extend(old.render());
            self.digest.push(b'\n');
            // Keep the digest itself bounded, by whole lines: a cut line
            // reads as nonsense at the top of EARLIER SESSIONS.
            if self.digest.len() > self.budget / 2 {
                let cut = self.digest.len() - self.budget / 2;
                let cut = self.digest[cut..].iter().position(|&c| c == b'\n').map_or(self.digest.len(), |i| cut + i + 1);
                self.digest.drain(..cut);
            }
        }
    }

    /// Prompt context: digest + the last `n` steps. Empty while quarantined.
    fn prompt_context(&self, n: usize) -> Vec<u8> {
        if self.quarantined { return Vec::new(); }
        let mut v = self.digest.clone();
        for step in self.steps.iter().skip(self.steps.len().saturating_sub(n)) {
            v.extend(step.render());
            v.push(b'\n');
        }
        v
    }

    /// Newest-first fixed records for HISTORY_READ, as many as fit.
    fn records(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for step in self.steps.iter().rev() {
            let r = step.encode();
            if out.len() + r.len() > MAX_PAYLOAD { break; }
            out.extend(r);
        }
        out
    }

    fn clear(&mut self) {
        self.digest.clear();
        self.steps.clear();
        self.quarantined = false;
    }
}

/// CRC-16/CCITT-FALSE.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// A frame waiting to go into page 1.
struct Frame {
    op: u8,
    flags: u8,
    payload: Vec<u8>,
    /// For PROPOSE: the action, audited when the frame gets its seq.
    action: Option<Action>,
}

pub struct Pythia {
    rom: Vec<u8>,
    backend: Box<dyn Backend>,
    outbox: VecDeque<Frame>,
    busy: bool,
    audit: AuditLog,
    /// Seqs of proposals posted and not yet answered.
    outstanding: Vec<u16>,
    /// Proposals a soft reset dropped mid-session: their late RESULTs are
    /// swallowed, not answered with an ERROR the next session would read
    /// as its end (mailbox #52).
    orphaned: Vec<u16>,
    /// KILL latched: only /RST clears it.
    killed: bool,
    /// The physical switch in series with the /DMA and RDY drivers.
    dma_switch: bool,
    /// An off->on edge happened since /RST, before the first proposal: the
    /// one key IIgs code can't forge (it can't flip a switch).
    dma_armed: bool,
    /// Capability grants are still accepted (closed at the first proposal
    /// since /RST; only /RST reopens, not a soft reset).
    grants_open: bool,
    /// The agent's reasoning history (survives KILL and /RST).
    history: History,
    /// Steps awaiting their RESULT, keyed by proposal seq.
    pending: Vec<(u16, Step)>,
    /// Reasoning the backend sent for the next proposal.
    pending_reasoning: Vec<u8>,
    /// The current goal: the PROMPT text since the last AGENT or GENERATE
    /// (a goal past MAX_PAYLOAD comes in several PROMPTs, joined).
    goal: Vec<u8>,
    /// AGENT or GENERATE has taken `goal`: the next PROMPT starts another.
    goal_taken: bool,
    /// Requests refused (an ERROR frame of the card's own), and the last
    /// one's code, for the host (`refusals`).
    refusals: (u32, u8),
    /// Hash of the most recently delivered display frame.
    last_frame_hash: u32,
    /// Recent steps carried verbatim in a prompt (older ones fold to digest).
    history_n: usize,
    /// Driver memory: see `with_protected`.
    protected: Vec<(u16, u16)>,
    /// Driver-declared data buffers the agent may write without CAP_MEMORY.
    writable: Vec<(u16, u16)>,
    caps: u8,
    caps_armed: bool,
    challenge: u8,
    rng: u32,
    dma_queue: VecDeque<crate::slot::DmaRequest>,
    mailbox: Vec<u8>,
    control: u8,
    cause: u8,
    page: u8,
    doorbell: u8,
    seq: u16,
    link: bool,
    /// When (tick time) a KILL in a full-control session becomes /RES.
    reset_at: Option<u64>,
    /// The card has posted a full-control kind (EXEC, EVAL, STATE, FRAMES,
    /// STEER, CATCH) or heard a pause open since the last external /RST:
    /// a full-control session, where any code may run, so a KILL
    /// always resets (no software ack could be trusted: the code can
    /// write anything the driver can). Mediated profiles never set it.
    code_posted: bool,
    /// The card is pulling /RES (released by the reset it causes, which
    /// leaves KILLED latched).
    reset_req: bool,
    /// The latest tick time seen.
    now: u64,
    /// The host asks the IIgs to start its driver (ATTACH b0), until the
    /// IIgs takes it (mailbox #54).
    attach_req: bool,
    /// The host turned the debugger on (DEBUG b0, P6).
    debugger: bool,
    /// The pause the guest last said it opened (op::PAUSED), until it says
    /// it closed, or a reset or KILL ends it.
    pause: Option<Pause>,
}

/// Slot ROM. Every byte the ROMs and GS/OS read at startup is chosen
/// (Ground: $Cn00/01/05/FB on both ROMs, $Cn0B/0C on ROM 01):
/// $Cn01 = $60, never the $20 of a ProDOS block device; $Cn05 = $00, not
/// $03 or $38 (Pascal 1.1); $Cn07 = $00; $Cn0B/$Cn0C = $00, so ROM 01 never
/// takes it for Pascal generic firmware; $CnFB = $00 (not the mouse's $D6).
/// The boot scan skips the card. An entry table at $Cn10 gives page offsets
/// of identify, init (IRQs off, soft reset) and poll (A = STATUS), each
/// returning carry clear; "PYTHIA" and the version sit at $Cn20.
fn slot_rom(slot: u8) -> Vec<u8> {
    let src = format!(r#"
        .org ${base:04X}
        sec             ; $Cn00: PR#n / IN#n land here and go straight back
        rts             ; $Cn01 = $60
        .byte 0, 0, 0   ; $Cn02-$Cn04
        .byte 0         ; $Cn05
        .byte 0, 0      ; $Cn06-$Cn07
        .res 4, 0       ; $Cn08-$Cn0B
        .byte 0         ; $Cn0C
        .org ${base:04X}+$10
        .byte <identify, <init, <poll
        .org ${base:04X}+$20
        .byte "PYTHIA", 0, {ver}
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
        .org ${base:04X}+$FB
        .byte 0         ; $CnFB
    "#, base = 0xC000 + 0x100 * slot as u32, dev = 0xC080 + 16 * slot as u32, ver = VERSION);
    crate::asm::assemble(&src, 0xC000 + 0x100 * slot as u32, 0x100, 0)
        .unwrap_or_else(|e| panic!("Pythia slot ROM: {e:?}"))
        .bytes
}

impl Pythia {
    /// A card in `slot` with the deterministic Echo backend.
    pub fn new(slot: u8) -> Self {
        Self::with_backend(slot, Box::new(Echo::new()))
    }

    pub fn with_backend(slot: u8, backend: Box<dyn Backend>) -> Self {
        assert!((1..=7).contains(&slot), "slot 1-7");
        Pythia {
            rom: slot_rom(slot),
            backend,
            outbox: VecDeque::new(),
            busy: false,
            audit: AuditLog::default(),
            outstanding: Vec::new(),
            orphaned: Vec::new(),
            killed: false,
            dma_switch: false,
            dma_armed: false,
            grants_open: true,
            history: History::new(8 * 1024),
            pending: Vec::new(),
            pending_reasoning: Vec::new(),
            goal: Vec::new(),
            goal_taken: false,
            refusals: (0, 0),
            last_frame_hash: 0,
            history_n: 4,
            protected: Vec::new(),
            writable: Vec::new(),
            caps: 0,
            caps_armed: false,
            challenge: 0,
            rng: os_seed(),
            dma_queue: VecDeque::new(),
            mailbox: vec![0; MAILBOX],
            control: 0,
            cause: 0,
            page: 0,
            doorbell: 0,
            seq: 0,
            link: true,
            reset_at: None,
            code_posted: false,
            reset_req: false,
            now: 0,
            attach_req: false,
            debugger: false,
            pause: None,
        }
    }

    /// Driver memory the agent may never read or write (its allowlist, its
    /// type-ahead queue): inclusive bank-0 offset ranges, denied at the same
    /// offset in banks $00/$01/$E0/$E1, since ALTZP/RAMWRT/RAMRD move bank-0
    /// accesses to $01 and $E0/$E1 shadow them. Joins the mandatory deny set.
    /// (Emulator: given at construction. Hardware: the driver would hand
    /// these over at init, with the agent paused; not specified yet.)
    pub fn with_protected(mut self, ranges: &[(u16, u16)]) -> Self {
        for &(lo, hi) in ranges { self.declare_region(true, lo, hi); }
        self
    }

    /// Byte budget for the reasoning history ring before older steps fold
    /// into a digest.
    pub fn with_history_budget(mut self, bytes: usize) -> Self {
        self.history = History::new(bytes);
        self
    }

    /// Data buffers (inclusive bank-0 offset ranges) the driver vouches for:
    /// the agent may WRITE_MEM there without CAP_MEMORY. Nothing executes
    /// from them, by the driver's promise.
    pub fn with_writable(mut self, ranges: &[(u16, u16)]) -> Self {
        for &(lo, hi) in ranges { self.declare_region(false, lo, hi); }
        self
    }

    /// Add one driver-declared region (bank-0 offsets, enforced at every
    /// alias). `protect` regions are read/write-denied; the rest are
    /// writable data buffers. Declarations only add. The DECLARE doorbell
    /// and the constructors share this; the latch gate lives on the op.
    fn declare_region(&mut self, protect: bool, lo: u16, hi: u16) {
        if protect { self.protected.push((lo, hi)); } else { self.writable.push((lo, hi)); }
    }

    /// Fix the per-boot CAPS challenge sequence (tests, reproducible runs).
    /// The default is OS randomness, unpredictable to the backend.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.rng = seed | 1;
        self.new_challenge();
        self
    }

    /// Initial position of the physical DMA switch. Being on is not enough
    /// to DMA: an off->on edge must follow the latest /RST (set_dma_switch).
    pub fn with_dma_switch(mut self, on: bool) -> Self {
        self.dma_switch = on;
        self
    }

    /// The debugger toggle (`--agent-debug`, the launcher's): DEBUG b0
    /// tells Palimpsest to pause at an uncaught error at `>>>` (P6 (b)).
    /// The host's setting: no bus write or reset changes it.
    pub fn with_debugger(mut self, on: bool) -> Self {
        self.debugger = on;
        self
    }

    /// The pause the guest has open, by its last PAUSED note. For the host
    /// only, as `code_posted`.
    pub fn pause(&self) -> Option<&Pause> {
        self.pause.as_ref()
    }

    /// Throw the physical switch (host/UI only). An off->on edge after /RST
    /// and before the first proposal arms DMA; off disarms at once.
    fn set_switch(&mut self, on: bool) {
        if on && !self.dma_switch && self.trust_window_open() {
            self.dma_armed = true;
        }
        if !on {
            self.dma_armed = false;
        }
        self.dma_switch = on;
    }

    fn dma_live(&self) -> bool {
        self.dma_switch && self.dma_armed && self.caps & CAP_DMA != 0 && !self.killed
    }

    fn new_challenge(&mut self) {
        // xorshift32: unpredictable enough that a constant written by stray
        // software doesn't grant; secrecy isn't the point (the IIgs reads it).
        // Never $FF: its arm value would be $00, and $00 always revokes
        // (mailbox #55).
        loop {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            if self.rng as u8 != 0xFF { break; }
        }
        self.challenge = self.rng as u8;
    }

    /// The trust window: open from /RST until the first posted proposal,
    /// then closed until the next /RST. Every op that *widens* trust — CAPS
    /// arm/grant, the DMA physical arm edge, DECLARE, KEEP — goes through
    /// this one predicate, so "what can widen trust, and when" is a single
    /// rule. Ops that narrow trust (revoke, CLEAR, KILL) are not gated.
    /// Whether the card has posted EXEC, EVAL or STATE since the last
    /// external /RST: the machine may carry code a full-control session
    /// planted (mailbox #59). For the host only, as `trust_window_open`.
    pub fn code_posted(&self) -> bool {
        self.code_posted
    }

    /// Public for the host only (reached through `SlotCard::as_any`), so a
    /// grant never writes into a closed window; no register shows it.
    pub fn trust_window_open(&self) -> bool {
        self.grants_open && self.outstanding.is_empty() && !self.killed
    }

    /// Card-side gate on a proposal: why the card refuses it, if it does —
    /// the mandatory deny set, then the capability its kind needs.
    fn refusal(&self, a: &Action) -> Option<u8> {
        if mandatory_denied(a) { return Some(refusal::DENY_SET); }
        if self.hits_protected(a) { return Some(refusal::PROTECTED); }
        let cap = match a {
            Action::KeyInject(_) | Action::MouseTo { .. } => CAP_INPUT,
            Action::ToolboxCall { .. } => CAP_TOOLBOX,
            Action::WriteMem { addr, data } => {
                if is_display_mem(*addr, data.len()) || self.is_declared(*addr, data.len()) { 0 } else { CAP_MEMORY }
            }
            _ => 0,
        };
        (self.caps & cap != cap).then_some(refusal::NO_CAPABILITY)
    }

    /// A driver-declared data buffer (handed over at grant time) the agent
    /// may write without CAP_MEMORY. Bank-0 offsets, same bank aliasing as
    /// `protected`.
    fn is_declared(&self, addr: u32, len: usize) -> bool {
        if !matches!(addr >> 16, 0x00 | 0x01 | 0xE0 | 0xE1) { return false; }
        let (lo, end) = ((addr & 0xFFFF) as usize, (addr & 0xFFFF) as usize + len);
        self.writable.iter().any(|&(p, q)| lo >= p as usize && end <= q as usize + 1)
    }

    fn hits_protected(&self, a: &Action) -> bool {
        let (addr, len) = match a {
            Action::ReadMem { addr, len } => (*addr, *len as usize),
            Action::WriteMem { addr, data } => (*addr, data.len()),
            _ => return false,
        };
        if !matches!(addr >> 16, 0x00 | 0x01 | 0xE0 | 0xE1) { return false; }
        let (lo, end) = ((addr & 0xFFFF) as usize, (addr & 0xFFFF) as usize + len);
        self.protected.iter().any(|&(p, q)| lo <= q as usize && end > p as usize)
    }

    /// Grants only happen with the agent paused: while any proposal is
    /// outstanding, CAPS writes can revoke but never arm or grant.
    fn write_caps(&mut self, v: u8) {
        // $00 always revokes, armed or not, window open or closed.
        if v == 0 {
            (self.caps, self.caps_armed) = (0, false);
            self.dma_queue.clear();
            return;
        }
        // A closed trust window still allows revoke (any non-arm value).
        if !self.trust_window_open() {
            if v == self.challenge ^ 0xFF {
                self.audit.push(AuditEntry::GrantRefused);
            } else {
                self.caps = 0;
                self.dma_queue.clear();
            }
            self.caps_armed = false;
            return;
        }
        if self.caps_armed {
            self.caps_armed = false;
            self.caps = v & CAP_ALL;
        } else if v == self.challenge ^ 0xFF {
            self.caps_armed = true;
        } else {
            self.caps = 0;
            self.dma_queue.clear();
        }
    }

    /// Firmware side of a DMA request: refuse and audit unless both keys
    /// are present. (The switch is sensed here and, independently, gates
    /// the bus drivers in `dma()`.)
    fn request_dma(&mut self, addr: u16, data: Vec<u8>) {
        let len = data.len() as u16;
        let why = if !self.dma_switch || !self.dma_armed {
            Some(DmaRefusal::Switch)
        } else if self.caps & CAP_DMA == 0 {
            Some(DmaRefusal::Grant)
        } else {
            None
        };
        let why = if hits_c_space(addr, data.len()) { Some(DmaRefusal::Policy) } else { why };
        if let Some(why) = why {
            return self.audit.push(AuditEntry::DmaRefused { addr, len, why });
        }
        self.audit.push(AuditEntry::Dma { addr, len });
        for (i, d) in data.into_iter().enumerate() {
            self.dma_queue.push_back(crate::slot::DmaRequest { addr: addr.wrapping_add(i as u16), data: d });
        }
    }

    /// How many requests the card has refused (ERROR frames of its own,
    /// not the backend's), and the last one's code. For the host only:
    /// in a Palimpsest session the guest's driver reads the ERROR, so the
    /// host's panel hears of it here (`error::describe`).
    pub fn refusals(&self) -> (u32, u8) {
        self.refusals
    }

    /// A read-only handle on the audit log.
    pub fn audit(&self) -> AuditLog {
        self.audit.clone()
    }

    fn status(&self) -> u8 {
        let mut s = 0;
        if self.cause != 0 { s |= status::PENDING; }
        if self.cause & cause::RESPONSE != 0 { s |= status::RESPONSE; }
        if self.cause & cause::PROPOSAL != 0 { s |= status::PROPOSAL; }
        if self.cause & cause::ERROR != 0 { s |= status::ERROR; }
        if self.link { s |= status::LINK; }
        if self.busy { s |= status::BUSY; }
        if self.dma_live() { s |= status::DMA_LIVE; }
        if self.killed { s |= status::KILLED; }
        s
    }

    fn error(&mut self, code: u8) {
        self.refusals = (self.refusals.0.wrapping_add(1), code);
        self.outbox.push_back(Frame { op: op::ERROR, flags: 0, payload: vec![code], action: None });
    }

    fn kill(&mut self) {
        if self.killed { return; }
        // A full-control session: the driver stops the code the way Ctrl-C
        // does, then, KILL_RESET_TICKS later, the card resets the machine
        // whatever the code did (it may mask the keyboard, forge frames or
        // hang the machine: mailbox #5 R1, #39).
        if self.code_posted { self.reset_at = Some(self.now + KILL_RESET_TICKS); }
        self.killed = true;
        self.cause = 0;
        self.busy = false;
        self.outbox.clear();
        self.outstanding.clear();
        self.pending.clear();
        self.caps = 0;
        self.dma_queue.clear();
        self.history.quarantined = true; // kept for forensics, out of prompts
        self.set_pause(None); // nothing resumes a chain after KILL
        self.backend.submit(Request::Cancel);
        self.audit.push(AuditEntry::Killed);
    }

    /// The card's pause, told to the backend as it changes.
    fn set_pause(&mut self, p: Option<Pause>) {
        if p == self.pause { return; }
        self.backend.pause(p.as_ref());
        self.pause = p;
    }

    /// DOORBELL: decode the request frame in page 0 and act on it.
    fn doorbell(&mut self, rang: u8) {
        if self.killed { return; }
        let h = &self.mailbox[..HEADER];
        let (frame_op, flags, len) = (h[2], h[3], u16::from_le_bytes([h[4], h[5]]) as usize);
        let crc = u16::from_le_bytes([h[6], h[7]]);
        if flags >> 4 != HEADER_VERSION { return self.error(error::BAD_VERSION); }
        if frame_op != rang { return self.error(error::OP_MISMATCH); }
        if len > MAX_PAYLOAD { return self.error(error::TOO_LONG); }
        let payload = self.mailbox[HEADER..HEADER + len].to_vec();
        if crc16(&payload) != crc { return self.error(error::CRC); }
        match rang {
            // While a session runs, these would cancel it or start an
            // unasked model call: refused silently, as an ERROR frame would
            // end the guest's serve() (mailbox #46 (a)).
            op::PROMPT | op::GENERATE | op::AGENT if self.busy => self.audit.push(AuditEntry::BusyRefused { op: rang }),
            op::PROMPT => {
                // The backends join PROMPTs up to the job's start; so does the card.
                if std::mem::take(&mut self.goal_taken) { self.goal.clear(); }
                self.goal.extend(&payload);
                self.backend.submit(Request::Prompt(payload))
            }
            op::GENERATE => {
                self.busy = true;
                self.goal_taken = true;
                let ctx = self.history.prompt_context(self.history_n);
                self.backend.submit(Request::History(ctx));
                self.backend.submit(Request::Generate);
            }
            op::AGENT => {
                self.busy = true;
                self.goal_taken = true;
                let ctx = self.history.prompt_context(self.history_n);
                self.backend.submit(Request::History(ctx));
                self.backend.submit(Request::Agent);
            }
            op::CANCEL => { self.busy = false; self.backend.submit(Request::Cancel) }
            op::RESULT if payload.len() >= 4 && self.orphaned.contains(&u16::from_le_bytes([payload[0], payload[1]])) => {
                let seq = u16::from_le_bytes([payload[0], payload[1]]);
                self.orphaned.retain(|&s| s != seq);
            }
            op::RESULT if payload.len() >= 4 => {
                let seq = u16::from_le_bytes([payload[0], payload[1]]);
                let Some(i) = self.outstanding.iter().position(|&s| s == seq) else {
                    return self.error(error::NO_SUCH_PROPOSAL);
                };
                self.outstanding.remove(i);
                let (verdict, value) = (payload[2], payload[3]);
                if let Some(j) = self.pending.iter().position(|(s, _)| *s == seq) {
                    let (_, mut step) = self.pending.remove(j);
                    step.verdict = verdict;
                    step.value = value;
                    step.outcome = step.action.outcome(verdict, value, &payload[4..]);
                    self.history.append(step);
                }
                self.audit.push(AuditEntry::Verdict { seq, verdict: verdict.into(), value });
                self.backend.submit(Request::Result { seq, verdict, value, data: payload[4..].to_vec() });
            }
            op::AUDIT_READ if !self.outstanding.is_empty() => self.error(error::AGENT_BUSY),
            op::AUDIT_READ => {
                let payload = self.audit_records();
                self.outbox.push_back(Frame { op: op::AUDIT, flags: LAST, payload, action: None });
            }
            op::HISTORY_READ if !self.outstanding.is_empty() => self.error(error::AGENT_BUSY),
            op::HISTORY_READ => {
                // Copy the store into a frame; it is never mapped into $C800,
                // so a later bus write to the page can't reach it.
                let payload = self.history.records();
                self.outbox.push_back(Frame { op: op::HISTORY, flags: LAST, payload, action: None });
            }
            op::CLEAR if !self.outstanding.is_empty() => self.error(error::AGENT_BUSY),
            op::CLEAR => self.history.clear(),
            op::KEEP if !self.trust_window_open() => {
                self.audit.push(AuditEntry::KeepRefused);
                self.error(error::LATCHED);
            }
            op::KEEP => self.history.quarantined = false,
            op::DECLARE if !self.trust_window_open() => {
                self.audit.push(AuditEntry::DeclareRefused);
                self.error(error::LATCHED);
            }
            op::PAUSED if payload.is_empty() => self.set_pause(None),
            op::PAUSED => match Pause::decode(&payload) {
                // A parked chain is code the card can't trust to stop: a
                // KILL now resets, session or not (mailbox #12).
                Some(p) => { self.set_pause(Some(p)); self.code_posted = true; }
                None => self.error(error::MALFORMED),
            },
            op::DECLARE => {
                // Records: [kind(0=protect,1=writable), lo u16 LE, hi u16 LE].
                for r in payload.chunks(5).filter(|r| r.len() == 5) {
                    let (lo, hi) = (u16::from_le_bytes([r[1], r[2]]), u16::from_le_bytes([r[3], r[4]]));
                    self.declare_region(r[0] == 0, lo, hi);
                }
            }
            _ => self.error(error::UNKNOWN_OP),
        }
    }

    /// AUDIT payload: the newest entries that fit, oldest first, 4 bytes
    /// each: [kind, seq lo, seq hi, detail]. Kind 1 proposed (detail =
    /// action kind), 2 verdict (detail = verdict byte).
    fn audit_records(&self) -> Vec<u8> {
        let entries = self.audit.entries();
        let keep = entries.len().min(MAX_PAYLOAD / 4);
        entries[entries.len() - keep..].iter().flat_map(|e| {
            let (kind, seq, detail) = match e {
                AuditEntry::Proposed { seq, action } => (1, *seq, action.encode()[0]),
                AuditEntry::Verdict { seq, verdict, .. } => (2, *seq, match verdict {
                    Verdict::Executed => 0, Verdict::Denied => 1, Verdict::Declined => 2, Verdict::Other(x) => *x,
                }),
                AuditEntry::Killed => (3, 0, 0),
                AuditEntry::Refused { action } => (6, 0, action.encode()[0]),
                AuditEntry::GrantRefused => (7, 0, 0),
                AuditEntry::DeclareRefused => (8, 0, 0),
                AuditEntry::KeepRefused => (9, 0, 0),
                AuditEntry::Dma { addr, .. } => (4, *addr, 0),
                AuditEntry::DmaRefused { addr, why, .. } => (5, *addr, *why as u8),
                AuditEntry::Code { seq, hash, .. } => (10, *seq, *hash as u8),
                AuditEntry::KillReset => (11, 0, 0),
                AuditEntry::BusyRefused { op } => (12, 0, *op),
                AuditEntry::Key { key } => (13, 0, *key),
            };
            [kind, seq as u8, (seq >> 8) as u8, detail]
        }).collect()
    }

    /// Move backend events into the outbox, and the next frame into page 1
    /// once the driver has taken the last one.
    fn pump(&mut self) {
        if self.killed {
            while self.backend.poll().is_some() {} // refused, not queued
            return;
        }
        while let Some(ev) = self.backend.poll() {
            let f = match ev {
                Event::Tokens { text, last } => {
                    if last { self.busy = false; }
                    Frame { op: op::TOKENS, flags: if last { LAST } else { 0 }, payload: text, action: None }
                }
                Event::Reasoning(r) => { self.pending_reasoning = r; continue }
                Event::Propose(a) => {
                    if let Some(why) = self.refusal(&a) {
                        self.audit.push(AuditEntry::Refused { action: a });
                        // Tell the backend, so it learns of the refusal instead
                        // of waiting out its timeout. Verdict 1 = denied.
                        self.backend.submit(Request::Result { seq: 0, verdict: 1, value: why, data: vec![] });
                        continue;
                    }
                    Frame { op: op::PROPOSE, flags: 0, payload: a.encode(), action: Some(a) }
                }
                Event::Error(msg) => {
                    // A session's end, as a last TOKENS is (mailbox #46).
                    self.busy = false;
                    let payload = if msg == backend::CANCELLED {
                        vec![error::CANCELLED]
                    } else {
                        [&[error::BACKEND][..], &msg].concat()
                    };
                    Frame { op: op::ERROR, flags: 0, payload, action: None }
                }
                Event::Dma { addr, data } => { self.request_dma(addr, data); continue }
            };
            self.outbox.push_back(f);
        }
        let page1_busy = self.cause & (cause::RESPONSE | cause::PROPOSAL | cause::ERROR) != 0;
        if page1_busy { return; }
        let Some(mut f) = self.outbox.pop_front() else { return };
        f.payload.truncate(MAX_PAYLOAD);
        self.seq = self.seq.wrapping_add(1);
        let p = &mut self.mailbox[PAGE..2 * PAGE];
        p[0..2].copy_from_slice(&self.seq.to_le_bytes());
        p[2] = f.op;
        p[3] = HEADER_VERSION << 4 | f.flags & 0x0F;
        p[4..6].copy_from_slice(&(f.payload.len() as u16).to_le_bytes());
        p[6..8].copy_from_slice(&crc16(&f.payload).to_le_bytes());
        p[HEADER..HEADER + f.payload.len()].copy_from_slice(&f.payload);
        if let Some(action) = f.action {
            self.grants_open = false;
            self.outstanding.push(self.seq);
            self.pending.push((self.seq, Step {
                goal: self.goal.clone(),
                reasoning: std::mem::take(&mut self.pending_reasoning),
                action: action.clone(),
                verdict: 0,
                value: 0,
                outcome: String::new(),
                frame_hash: self.last_frame_hash,
            }));
            if action.is_code() {
                self.code_posted = true;
            }
            if let Some(src) = action.audited() {
                let (kind, len, hash) = (action.encode()[0], src.len() as u16, fnv1a(&src));
                self.audit.push(AuditEntry::Proposed { seq: self.seq, action });
                self.audit.push(AuditEntry::Code { seq: self.seq, kind, len, hash });
            } else {
                self.audit.push(AuditEntry::Proposed { seq: self.seq, action });
            }
        }
        self.cause |= match f.op {
            op::PROPOSE => cause::PROPOSAL,
            op::ERROR => cause::ERROR,
            _ => cause::RESPONSE,
        };
    }

    fn soft_reset(&mut self) {
        self.caps = 0;
        self.caps_armed = false;
        self.dma_queue.clear();
        self.outbox.clear();
        self.outstanding.clear();
        self.busy = false;
        self.control = 0;
        self.page = 0;
        self.doorbell = 0;
        // The host link comes up with the card: that's an event a driver
        // will want to hear about, so it is pending from the start.
        self.cause = if self.link && !self.killed { cause::LINK } else { 0 };
    }
}

impl SlotCard for Pythia {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn devsel(&mut self, r: u8, write: Option<u8>, _now: u64) -> u8 {
        match (r, write) {
            (reg::STATUS, None) => self.status(),
            (reg::CONTROL, None) => self.control,
            (reg::CONTROL, Some(v)) => {
                if v & control::SOFT_RESET != 0 {
                    // It ends the session as a reset does: nothing the old
                    // one produces reaches the next (mailbox #46, #51).
                    let was_busy = self.busy;
                    if was_busy { self.backend.submit(Request::Cancel); }
                    self.backend.reset();
                    let dropped = std::mem::take(&mut self.outstanding);
                    // IRQ stays disabled: enable it with a separate write.
                    self.soft_reset();
                    if was_busy {
                        // The backend's own CANCELLED went with its reset:
                        // the card tells the guest's serve() itself (#52).
                        self.orphaned = dropped;
                        self.outbox.push_back(Frame { op: op::ERROR, flags: 0, payload: vec![error::CANCELLED], action: None });
                    }
                    return 0;
                }
                if v & control::ACK != 0 { self.cause = 0; }
                self.control = v & control::IRQ_ENABLE;
                0
            }
            (reg::DOORBELL, None) => self.doorbell,
            (reg::DOORBELL, Some(v)) => { self.doorbell = v; self.doorbell(v); 0 }
            (reg::PAGE, None) => self.page,
            (reg::PAGE, Some(v)) => { self.page = v & 7; 0 }
            (reg::CAUSE, None) => self.cause,
            (reg::CAUSE, Some(v)) => { self.cause &= !v; 0 }
            (reg::SEQ, None) => self.seq as u8,
            (reg::KILL, Some(KILL_KEY)) => { self.kill(); 0 }
            (reg::CHALLENGE, None) => self.challenge,
            (reg::CAPS, None) => self.caps,
            (reg::CAPS, Some(v)) => { if !self.killed { self.write_caps(v) } 0 }
            (reg::ATTACH, None) => (self.attach_req && !self.killed) as u8,
            (reg::ATTACH, Some(_)) => { self.attach_req = false; 0 }
            (reg::DEBUG, None) => (self.debugger && !self.killed) as u8,
            (reg::ID, None) => b'P',
            (reg::VERSION, None) => VERSION,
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

    fn tick(&mut self, now: u64) {
        self.now = now;
        if self.reset_at.is_some_and(|t| now >= t) {
            self.reset_at = None;
            self.reset_req = true;
            self.audit.push(AuditEntry::KillReset);
        }
        self.pump();
    }

    fn reset_line(&self) -> bool {
        self.reset_req
    }

    fn request_attach(&mut self) {
        self.attach_req = true;
    }

    fn resume_turn(&mut self) {
        self.busy = !self.killed;
    }

    fn debug_state(&self) -> String {
        format!("seq={} outstanding={:?} pending={} outbox={} cause={:02X} busy={} killed={} caps={:02X}",
            self.seq, self.outstanding, self.pending.len(), self.outbox.len(), self.cause, self.busy, self.killed, self.caps)
    }

    fn wants_frame(&self) -> bool {
        !self.killed && self.backend.wants_frame()
    }

    fn drive_busy(&mut self, on: bool) {
        self.backend.drive_busy(on);
    }

    fn wants_catalog(&self) -> bool {
        !self.killed && self.backend.wants_catalog()
    }

    fn disk_catalog(&mut self, text: &str) {
        self.backend.disk_catalog(text);
    }

    fn wants_picture(&self) -> bool {
        !self.killed && self.backend.wants_picture()
    }

    fn screen_picture(&mut self, text: &str) {
        self.backend.screen_picture(text);
    }

    /// Only while this card's proposal is in flight in a session that
    /// posted code (the Palimpsest driver's EXEC or EVAL).
    fn wants_stop(&self) -> bool {
        !self.killed && self.code_posted && !self.outstanding.is_empty() && self.backend.wants_stop()
    }

    fn code_stopped(&mut self, running: bool) {
        self.backend.code_stopped(running);
    }

    fn wants_text(&self) -> bool {
        !self.killed && self.backend.wants_text()
    }

    fn screen_text(&mut self, text: &str) {
        if !self.killed { self.backend.screen_text(text); }
    }

    /// The clock and the status follow the backend's word (the status must
    /// see a program's end, past its verdict). A key is `next_key`'s to gate.
    fn wants_live(&self) -> bool {
        !self.killed && self.backend.wants_live()
    }

    /// Never a Ctrl-C, in either form (the ROM looks at seven bits): at the
    /// queue's head that is the user's, a hard stop with no result (vm_poll,
    /// #52). The agent has `stop`.
    fn next_key(&mut self) -> Option<u8> {
        // As `wants_stop`: only while this card's proposal is in flight in a
        // session that posted code.
        if !self.wants_live() || !self.code_posted || self.outstanding.is_empty() { return None; }
        let key = std::iter::from_fn(|| self.backend.next_key()).find(|&k| k & 0x7F != 3)?;
        self.audit.push(AuditEntry::Key { key });
        Some(key)
    }

    fn live_status(&mut self, status: &crate::slot::LiveStatus) {
        if !self.killed { self.backend.live_status(status); }
    }

    fn video_mode(&mut self, mode: u8) {
        if !self.killed { self.backend.video_mode(mode); }
    }

    fn video_frame(&mut self, px: &[u32], w: usize, h: usize) {
        if self.killed { return; }
        // FNV-1a over the pixels: a cheap reference for the history record.
        let mut hash = 0x811C_9DC5u32;
        for p in px {
            hash = (hash ^ (p ^ p >> 8 ^ p >> 16)).wrapping_mul(0x0100_0193);
        }
        self.last_frame_hash = hash;
        self.backend.frame(px, w, h);
    }

    fn irq(&self) -> bool {
        !self.killed && self.control & control::IRQ_ENABLE != 0 && self.cause != 0
    }

    fn dma(&mut self) -> Option<crate::slot::DmaRequest> {
        // The switch is in series with the drivers: nothing gets past it.
        if !self.dma_live() { return None; }
        self.dma_queue.pop_front()
    }

    fn reset(&mut self) {
        // A reset the card caused itself (a KILL in a full-control session)
        // leaves KILLED latched, and the session full control: only an
        // external /RST (Ctrl-Reset, power) clears them.
        self.attach_req = false;
        self.orphaned.clear();
        self.set_pause(None); // the machine starts over
        if !std::mem::take(&mut self.reset_req) {
            self.killed = false;
            self.code_posted = false;
        }
        self.reset_at = None;
        self.caps = 0;
        self.caps_armed = false;
        self.dma_queue.clear();
        self.dma_armed = false;   // physical arm doesn't survive /RST
        self.grants_open = true;  // only /RST reopens the grant window
        self.new_challenge();
        self.soft_reset();
        // Nothing a session before the reset produced reaches the next one.
        self.backend.reset();
    }

    fn set_dma_switch(&mut self, on: bool) {
        self.set_switch(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::system::System;
    use backend::{Echo, Event};

    #[test]
    fn a_default_state_result_round_trips() {
        // A STATE always carries the text page's 24 rows; so does the default.
        let d = StateResult::default();
        assert_eq!(d.rows.len(), StateResult::ROWS);
        assert_eq!(StateResult::decode(&d.encode()), Some(d));
    }

    #[test]
    fn a_zero_written_to_caps_always_revokes() {
        // Mailbox #55 (the verifier's c6 finding): with a $FF challenge the
        // arm value was $00, so "revoke with zero" armed instead, once a boot
        // in 256. Seed $2C9 gave that challenge; c6's sequence on it:
        let mut s = System::new(vec![0xEA; 0x2_0000], 2);
        s.insert_card(4, Box::new(Pythia::new(4).with_seed(0x2C9).with_dma_switch(true))).unwrap();
        s.write(0x00_C02D, 0x10);
        let card = s.slots[4].as_mut().unwrap();
        card.set_dma_switch(false);
        card.set_dma_switch(true);
        let c = s.read(0x00_C0C7);
        assert_ne!(c, 0xFF, "a $FF challenge is re-rolled");
        s.write(0x00_C0C8, c ^ 0xFF);
        s.write(0x00_C0C8, CAP_DMA);
        assert_eq!(s.read(0x00_C0C8), CAP_DMA);
        s.write(0x00_C0C8, 0x00);
        assert_eq!(s.read(0x00_C0C8), 0, "revoked");
        s.write(0x00_C0C8, CAP_DMA);
        assert_eq!(s.read(0x00_C0C8), 0, "and the next write is no grant");
        // No seed gives a $FF challenge, at power-on or after resets.
        for seed in 0..4096 {
            let mut p = Pythia::new(4).with_seed(seed);
            for _ in 0..4 { assert_ne!(p.challenge, 0xFF, "seed {seed}"); p.new_challenge(); }
        }
    }

    fn sys() -> System {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::new(4))).unwrap();
        s.write(0x00_C02D, 0x10);
        s
    }

    #[test]
    fn slot_rom_identifies_and_is_not_bootable() {
        let mut s = sys();
        let rom: Vec<u8> = (0..0x100).map(|i| s.read(0x00_C400 + i)).collect();
        let block_device = rom[1] == 0x20 && rom[3] == 0x00 && rom[5] == 0x03;
        assert!(!block_device, "ProDOS boot signature");
        assert_eq!(&rom[0x20..0x26], b"PYTHIA");
        assert_eq!(rom[0x27], VERSION);
    }

    #[test]
    fn slot_rom_bytes_the_firmware_reads_are_pinned() {
        // Ground: both ROMs read $Cn00/01/05/FB at startup; ROM 01 also
        // $Cn0B/0C (Pascal 1.1 ID). Each value here is deliberate.
        let rom = slot_rom(4);
        assert_eq!(rom[0x00], 0x38, "SEC: PR#n/IN#n return at once");
        assert_eq!(rom[0x01], 0x60, "RTS; not $20 (ProDOS block device)");
        assert_eq!(rom[0x05], 0x00, "not $03 (block device) nor $38 (Pascal 1.1)");
        assert_eq!(rom[0x07], 0x00, "not $3C/$18 (Disk II, Pascal)");
        assert_eq!(rom[0x0B], 0x00, "not $01: never claim Pascal generic firmware");
        assert_eq!(rom[0x0C], 0x00, "no Pascal device class");
        assert_eq!(rom[0xFB], 0x00, "not $D6 (mouse) or a SmartPort ID");
    }

    #[test]
    fn id_registers_are_stateless() {
        // A stray read (debugger, slot scan) must not desync identification.
        let mut s = sys();
        for _ in 0..3 {
            assert_eq!(s.read(0x00_C0CF), b'P');
            assert_eq!(s.read(0x00_C0CE), VERSION);
        }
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

    /// Write a request frame into page 0 from Rust and ring the doorbell.
    fn request(s: &mut System, op: u8, payload: &[u8], crc: u16) {
        s.read(0x00_C400);
        s.write(0x00_C0C3, 0);
        let mut f = vec![1, 0, op, HEADER_VERSION << 4, payload.len() as u8, (payload.len() >> 8) as u8];
        f.extend(crc.to_le_bytes());
        f.extend(payload);
        for (i, b) in f.iter().enumerate() { s.write(0x00_C800 + i as u32, *b); }
        s.write(0x00_C0C2, op);
    }

    fn page1(s: &mut System) -> Vec<u8> {
        s.read(0x00_C400);
        s.write(0x00_C0C3, 1);
        (0..HEADER as u32 + 4).map(|i| s.read(0x00_C800 + i)).collect()
    }

    #[test]
    fn request_header_version_is_checked() {
        let mut s = sys();
        s.write(0x00_C0C4, 0xFF);
        s.read(0x00_C400);
        s.write(0x00_C0C3, 0);
        // flags byte with version nibble 0 (not HEADER_VERSION).
        let payload = b"HI";
        let mut f = vec![1, 0, op::PROMPT, 0x00, payload.len() as u8, 0];
        f.extend(crc16(payload).to_le_bytes());
        f.extend(payload);
        for (i, b) in f.iter().enumerate() { s.write(0x00_C800 + i as u32, *b); }
        s.write(0x00_C0C2, op::PROMPT);
        s.slots[4].as_mut().unwrap().tick(0);
        let r = page1(&mut s);
        assert_eq!((r[2], r[HEADER]), (op::ERROR, error::BAD_VERSION));
        // A card frame carries the current header version in the flags nibble.
        assert_eq!(r[3] >> 4, HEADER_VERSION);
    }

    #[test]
    fn crc16_is_ccitt_false() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(crc16(b""), 0xFFFF);
    }

    #[test]
    fn bad_crc_and_op_mismatch_post_error_frames() {
        let mut s = sys();
        s.write(0x00_C0C4, 0xFF);
        request(&mut s, op::PROMPT, b"HI", crc16(b"HI") ^ 1);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(s.read(0x00_C0C4), cause::ERROR);
        assert_eq!(s.read(0x00_C0C0) & status::ERROR, status::ERROR);
        let f = page1(&mut s);
        assert_eq!((f[2], f[4], f[HEADER]), (op::ERROR, 1, error::CRC));
        s.write(0x00_C0C4, cause::ERROR);
        request(&mut s, op::PROMPT, b"HI", crc16(b"HI"));
        s.write(0x00_C0C2, op::GENERATE);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[0], f[2], f[HEADER]), (2, op::ERROR, error::OP_MISMATCH), "second frame, seq 2");
    }

    #[test]
    fn generate_streams_tokens_into_page1_one_frame_per_ack() {
        let mut s = sys();
        s.write(0x00_C0C4, 0xFF);
        request(&mut s, op::PROMPT, b"A B", crc16(b"A B"));
        request(&mut s, op::GENERATE, b"", 0xFFFF);
        assert_eq!(s.read(0x00_C0C0) & status::BUSY, status::BUSY);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[3], f[4], f[HEADER], f[HEADER + 1]), (op::TOKENS, HEADER_VERSION << 4, 2, b'A', b' '));
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(page1(&mut s)[HEADER], b'A', "next frame waits for the ack");
        s.write(0x00_C0C4, cause::RESPONSE);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[3], f[HEADER], s.read(0x00_C0C6)), (HEADER_VERSION << 4 | LAST, b'B', 2));
        assert_eq!(s.read(0x00_C0C0) & status::BUSY, 0);
    }

    /// Records what the card tells the backend, behind a shared handle.
    struct Recorder {
        out: std::collections::VecDeque<Event>,
        seen: std::sync::Arc<std::sync::Mutex<Vec<Request>>>,
    }
    impl Backend for Recorder {
        fn submit(&mut self, r: Request) { self.seen.lock().unwrap().push(r); }
        fn poll(&mut self) -> Option<Event> { self.out.pop_front() }
        fn reset(&mut self) {} // the script survives the test's resets
    }

    #[test]
    fn a_refused_proposal_still_gets_a_denied_verdict_with_its_reason() {
        // The backend waits for a verdict on every proposal; a silent refusal
        // used to hang the agent for its whole timeout.
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let rec = Recorder { out: [Event::Propose(Action::KeyInject(b'A'))].into(), seen: seen.clone() };
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(rec)))).unwrap();
        s.slots[4].as_mut().unwrap().tick(0); // no CAP_INPUT granted
        let got = seen.lock().unwrap().clone();
        assert!(got.iter().any(|r| matches!(r, Request::Result { verdict: 1, value: refusal::NO_CAPABILITY, .. })), "{got:?}");
    }

    #[test]
    fn a_read_mem_result_carries_the_bytes_back_to_the_backend() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let rec = Recorder { out: [Event::Propose(Action::ReadMem { addr: 0x67, len: 4 })].into(), seen: seen.clone() };
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(rec)))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(page1(&mut s)[2], op::PROPOSE);
        s.write(0x00_C0C4, cause::PROPOSAL);
        let r = [1, 0, 0, 0, 0x01, 0x08, 0x20, 0x08];
        request(&mut s, op::RESULT, &r, crc16(&r));
        let got = seen.lock().unwrap().clone();
        assert!(got.iter().any(|r| matches!(r, Request::Result { verdict: 0, data, .. } if data == &[0x01, 0x08, 0x20, 0x08])), "{got:?}");
    }

    #[test]
    fn audit_read_returns_proposals_and_verdicts() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None })]);
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(s.read(0x00_C0C0) & status::PROPOSAL, status::PROPOSAL);
        let f = page1(&mut s);
        assert_eq!((f[0], f[2], f[HEADER], f[HEADER + 1]), (1, op::PROPOSE, 3, 0x51));
        request(&mut s, op::RESULT, &[1, 0, 1, 0], crc16(&[1, 0, 1, 0]));
        s.write(0x00_C0C4, cause::PROPOSAL);
        request(&mut s, op::RESULT, &[1, 0, 0, 0], crc16(&[1, 0, 0, 0]));
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(page1(&mut s)[HEADER], error::NO_SUCH_PROPOSAL, "answered twice");
        s.write(0x00_C0C4, cause::ERROR);
        request(&mut s, op::AUDIT_READ, &[], 0xFFFF);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!(f[2], op::AUDIT);
        // [kind, seq lo, seq hi, detail]: 1 proposed (detail = action kind), 2 verdict.
        assert_eq!(&f[4..6], &[8, 0]);
        assert_eq!(&f[HEADER..HEADER + 4], &[1, 1, 0, 3]);
    }

    #[test]
    fn exec_eval_and_state_encode_and_need_no_capability() {
        // docs/design/pythia-palimpsest.md P2: full control, no grant.
        assert_eq!(Action::Exec { frame: GLOBALS, source: b"x = 6*7".to_vec() }.encode(), [&[7, 0xFF, 0xFF, 7, 0][..], b"x = 6*7"].concat());
        assert_eq!(Action::Drive { source: b"x".to_vec() }.encode(), vec![13, 0xFF, 0xFF, 1, 0, b'x']);
        assert_eq!(Action::Eval { frame: GLOBALS, source: b"x".to_vec() }.encode(), vec![8, 0xFF, 0xFF, 1, 0, b'x']);
        // P6: a pause's frame, u16 (mailbox #7)
        assert_eq!(Action::Eval { frame: 0x0102, source: b"x".to_vec() }.encode(), vec![8, 2, 1, 1, 0, b'x']);
        assert_eq!(Action::State.encode(), vec![9]);
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Propose(Action::Exec { frame: GLOBALS, source: b"print(1)".to_vec() })]);
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER], f[HEADER + 3]), (op::PROPOSE, 7, 8), "posted with no CAPS grant");
    }

    #[test]
    fn an_exec_result_frame_round_trips() {
        let r = ExecResult { output: b"42\n".to_vec(), repr: b"'a'".to_vec(), error: b"NameError: name 'y' is not defined".to_vec() };
        assert_eq!(ExecResult::decode(&r.encode()), Some(r.clone()));
        assert_eq!(ExecResult::decode(&[1, 0]), None, "truncated");
        // a driver that ran out of room keeps the fields' order, cut short
        assert_eq!(r.encode()[..2], (r.output.len() as u16).to_le_bytes());
    }

    #[test]
    fn a_state_result_round_trips() {
        let s = StateResult {
            total: 3,
            globals: vec![(b"x".to_vec(), b"int".to_vec(), b"42".to_vec()), (b"s".to_vec(), b"str".to_vec(), b"'a'".to_vec())],
            output: b"hi\n".to_vec(),
            mode: b"text".to_vec(),
            rows: (0..StateResult::ROWS).map(|i| format!(">>> {i}").into_bytes()).collect(),
        };
        assert_eq!(StateResult::decode(&s.encode()), Some(s.clone()));
        let e = s.encode();
        assert_eq!(StateResult::decode(&e[..e.len() - 1]), None, "truncated");
        assert_eq!(StateResult::decode(&[e.as_slice(), &[0]].concat()), None, "trailing bytes");
    }

    #[test]
    fn the_audit_log_holds_each_exec_hash_and_length_before_it_runs() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let src = b"while True: pass".to_vec();
        let echo = Echo::scripted([Event::Propose(Action::Eval { frame: GLOBALS, source: src.clone() })]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.slots[4].as_mut().unwrap().tick(0);
        // posted, and no RESULT yet: already in the log, with its hash
        let e = audit.entries();
        assert!(e.contains(&AuditEntry::Code { seq: 1, kind: 8, len: src.len() as u16, hash: fnv1a(&src) }), "{e:?}");
        s.write(0x00_C0C4, 0xFF);
        let r = [1, 0, 0, 0];
        request(&mut s, op::RESULT, &r, crc16(&r));
        request(&mut s, op::AUDIT_READ, &[], 0xFFFF);
        s.slots[4].as_mut().unwrap().tick(0);
        s.write(0x00_C0C3, 1);
        let f: Vec<u8> = (0..HEADER as u32 + 12).map(|i| s.read(0x00_C800 + i)).collect();
        assert_eq!(f[2], op::AUDIT);
        // [kind, seq lo, seq hi, detail]: 10 = code (detail: its hash's low byte)
        assert_eq!(&f[HEADER + 4..HEADER + 8], &[10, 1, 0, fnv1a(&src) as u8]);
    }

    /// Mailbox #5 R1, #9, #39: a KILL in a full-control session (the card
    /// has posted code since /RST) asserts /RES after a short grace,
    /// whatever is pending or written; the card stays KILLED through the
    /// reset it caused, and full control with it.
    #[test]
    fn kill_in_a_full_control_session_always_resets_the_machine() {
        for (pending, forge) in [(true, false), (true, true), (false, false)] {
            let mut s = System::new(vec![0xEE; 0x2_0000], 2);
            s.reset();
            let echo = Echo::scripted([Event::Propose(Action::Exec { frame: GLOBALS, source: b"while True: poke(0xC010, 0)".to_vec() })]);
            s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)))).unwrap();
            s.write(0x00_C02D, 0x10);
            s.slots[4].as_mut().unwrap().tick(0);
            assert_eq!(page1(&mut s)[2], op::PROPOSE);
            if !pending { // answered: nothing pending, the session still full control
                s.write(0x00_C0C4, cause::PROPOSAL);
                let r = [1, 0, 0, 0];
                request(&mut s, op::RESULT, &r, crc16(&r));
            }
            s.write(0x00_C0C9, KILL_KEY);
            if forge { s.write(0x00_C0C9, 0x5A); } // ce02f0b's KILL_ACK: no such thing now
            let card = s.slots[4].as_mut().unwrap();
            card.tick(KILL_RESET_TICKS / 2);
            assert!(!card.reset_line(), "a grace first");
            card.tick(KILL_RESET_TICKS);
            assert!(card.reset_line(), "pending {pending}, forged {forge}");
            s.reset(); // the reset the card asserted
            assert!(!s.slots[4].as_mut().unwrap().reset_line(), "released");
            assert_eq!(s.read(0x00_C0C0) & status::KILLED, status::KILLED, "still KILLED");
            s.reset(); // an external /RST (Ctrl-Reset, power)
            assert_eq!(s.read(0x00_C0C0) & status::KILLED, 0, "cleared by /RST");
            s.write(0x00_C0C9, KILL_KEY); // and full control with it: no reset now
            let card = s.slots[4].as_mut().unwrap();
            card.tick(10 * KILL_RESET_TICKS);
            assert!(!card.reset_line());
        }
        // KILL in a mediated session (no code ever posted): as before, no reset.
        let mut s = sys();
        s.write(0x00_C0C9, KILL_KEY);
        let card = s.slots[4].as_mut().unwrap();
        card.tick(10 * crate::timing::TICKS_PER_SECOND);
        assert!(!card.reset_line());
    }

    #[test]
    fn a_cancelled_session_ends_with_its_own_error_code() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Error(backend::CANCELLED.to_vec()), Event::Error(b"oops".to_vec())]);
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[4], f[HEADER]), (op::ERROR, 1, error::CANCELLED));
        s.write(0x00_C0C4, cause::ERROR);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER], f[HEADER + 1]), (op::ERROR, error::BACKEND, b'o'), "any other error as before");
    }

    #[test]
    fn code_is_never_posted_once_killed() {
        // Mailbox #35: refused because the card is KILLED, whatever the caps.
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Propose(Action::Exec { frame: GLOBALS, source: b"1".to_vec() }),
            Event::Propose(Action::Eval { frame: GLOBALS, source: b"1".to_vec() }), Event::Propose(Action::State)]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C9, KILL_KEY);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(s.read(0x00_C0C0) & (status::PROPOSAL | status::PENDING), 0, "nothing posted");
        assert_eq!(audit.entries(), vec![AuditEntry::Killed], "and nothing proposed or run");
    }

    /// Mailbox #54: the host's attach request waits in ATTACH b0 until the
    /// IIgs takes it (any write); KILLED or a reset drops it.
    #[test]
    fn an_attach_request_waits_until_taken() {
        let mut s = sys();
        assert_eq!(s.read(0x00_C0CA), 0);
        s.slots[4].as_mut().unwrap().request_attach();
        assert_eq!(s.read(0x00_C0CA), 1);
        assert_eq!(s.read(0x00_C0CA), 1, "a read doesn't take it");
        s.write(0x00_C0CA, 0);
        assert_eq!(s.read(0x00_C0CA), 0, "taken");
        s.slots[4].as_mut().unwrap().request_attach();
        s.reset();
        assert_eq!(s.read(0x00_C0CA), 0, "a reset drops it");
        s.slots[4].as_mut().unwrap().request_attach();
        s.write(0x00_C0C9, KILL_KEY);
        assert_eq!(s.read(0x00_C0CA), 0, "never while KILLED");
    }

    #[test]
    fn action_vocabulary_encodes_mouse_to_and_has_no_screen_capture() {
        // docs/inquiry/ai-card.md §4: perception is the video output, so the
        // closed set has MOUSE_TO (display pixels) and no SCREEN_CAPTURE.
        let a = Action::MouseTo { x: 0x0123, y: 0x0045, button: true };
        assert_eq!(a.encode(), vec![6, 0x23, 0x01, 0x45, 0x00, 1]);
    }

    fn grant(s: &mut System) -> u8 {
        let c = s.read(0x00_C0C7);
        s.write(0x00_C0C8, c ^ 0xFF);
        s.write(0x00_C0C8, CAP_DMA);
        s.read(0x00_C0C8)
    }

    /// The host-only DMA switch, through the SlotCard trait (never a bus
    /// path). Arms DMA only on an off->on edge after /RST, before the first
    /// proposal.
    fn arm_switch(s: &mut System) {
        s.slots[4].as_mut().unwrap().set_dma_switch(false);
        s.slots[4].as_mut().unwrap().set_dma_switch(true);
    }

    #[test]
    fn declare_regions_enforced_at_every_alias_protect_wins() {
        let mut p = Pythia::new(4);
        p.declare_region(true, 0x0300, 0x030F);   // protect driver code
        p.declare_region(false, 0x8000, 0x80FF);  // writable data buffer
        p.declare_region(false, 0x0300, 0x030F);  // overlapping writable: protect wins
        let w = |a: u32| Action::WriteMem { addr: a, data: vec![0] };
        for bank in [0x00u32, 0x01, 0xE0, 0xE1] {
            assert!(!p.refusal(&w(bank << 16 | 0x0300)).is_none(), "protected at bank {bank:02X}");
        }
        // Declared writable: no CAP_MEMORY needed.
        assert!(p.refusal(&w(0x00_8000)).is_none());
        assert!(p.refusal(&w(0x01_80FF)).is_none());
        // Outside both still needs CAP_MEMORY.
        assert!(!p.refusal(&w(0x00_4000)).is_none());
    }

    #[test]
    fn declare_doorbell_gated_by_the_grant_latch() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([
            Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
            Event::Propose(Action::WriteMem { addr: 0x00_0300, data: vec![0x60] }),
        ]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        // DECLARE $0300-$030F protected, before any proposal: accepted.
        let dec = [0u8, 0x00, 0x03, 0x0F, 0x03];
        request(&mut s, op::DECLARE, &dec, crc16(&dec));
        s.slots[4].as_mut().unwrap().tick(0); // posts the SoftSwitch proposal (latches)
        s.write(0x00_C0C4, cause::PROPOSAL);
        request(&mut s, op::RESULT, &[1, 0, 0, 0], crc16(&[1, 0, 0, 0]));
        s.slots[4].as_mut().unwrap().tick(0); // the WriteMem $0300 proposal
        assert!(audit.entries().contains(
            &AuditEntry::Refused { action: Action::WriteMem { addr: 0x00_0300, data: vec![0x60] } }),
            "before-latch DECLARE was enforced");
        // DECLARE after the latch: refused and audited, regions unchanged.
        let dec2 = [1u8, 0x00, 0x90, 0xFF, 0x90];
        request(&mut s, op::DECLARE, &dec2, crc16(&dec2));
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER]), (op::ERROR, error::LATCHED));
        assert!(audit.entries().contains(&AuditEntry::DeclareRefused));
    }

    #[test]
    fn write_mem_confined_to_display_memory_until_cap_memory() {
        let mut p = Pythia::new(4);
        let w = |a: u32, n: usize| Action::WriteMem { addr: a, data: vec![0; n] };
        // Display memory in E0/E1: text/lores $0400-$0BFF, hires/SHR $2000-$9FFF.
        assert!(p.refusal(&w(0xE1_0400, 1)).is_none());
        assert!(p.refusal(&w(0xE0_07FF, 1)).is_none());
        assert!(p.refusal(&w(0xE1_2000, 0x200)).is_none());
        assert!(p.refusal(&w(0xE1_9FFF, 1)).is_none());
        // Not display memory, and no CAP_MEMORY: refused.
        assert!(!p.refusal(&w(0x00_0300, 1)).is_none(), "bank-0 RAM (code can live here)");
        assert!(!p.refusal(&w(0xE1_D000, 1)).is_none(), "language-card RAM");
        assert!(!p.refusal(&w(0xE1_0C00, 1)).is_none(), "just past the text page");
        assert!(!p.refusal(&w(0xE1_1FFF_u32, 2)).is_none(), "straddles into hires");
        assert!(!p.refusal(&w(0xFE_0000, 1)).is_none(), "ROM");
        // Reading RAM is not code execution: allowed without a capability.
        assert!(p.refusal(&Action::ReadMem { addr: 0x00_0300, len: 2 }).is_none());
        assert!(!p.refusal(&Action::ReadMem { addr: 0x00_C0E8, len: 1 }).is_none(), "I/O read has side effects");
        // CAP_MEMORY lifts the default to all RAM outside the deny set, but
        // never ROM.
        p.caps |= CAP_MEMORY;
        assert!(p.refusal(&w(0x00_0300, 1)).is_none());
        assert!(p.refusal(&w(0xE1_D000, 1)).is_none());
        assert!(!p.refusal(&w(0xFE_0000, 1)).is_none(), "ROM is never writable");
        assert!(!p.refusal(&w(0x00_C0E9, 1)).is_none(), "I/O never, even with CAP_MEMORY");
    }

    #[test]
    fn soft_switch_is_an_enumerated_display_set() {
        let p = Pythia::new(4);
        let ss = |a: u16| Action::SoftSwitch { addr: a, write: None };
        let wss = |a: u16| Action::SoftSwitch { addr: a, write: Some(0) };
        for a in [0xC050u16, 0xC051, 0xC054, 0xC057, 0xC05E, 0xC05F, 0xC00C, 0xC00F, 0xC021, 0xC022] {
            assert!(p.refusal(&ss(a)).is_none(), "${a:04X} is a display switch");
            assert!(p.refusal(&wss(a)).is_none(), "${a:04X} write");
        }
        for a in [0xC026u16, 0xC031, 0xC033, 0xC034, 0xC041, 0xC047, 0xC029, 0xC05A, 0xC000, 0xC010, 0xC08B] {
            assert!(!p.refusal(&ss(a)).is_none(), "${a:04X} must not be a SOFT_SWITCH");
        }
    }

    /// Drive one agent step from Rust: reasoning + proposal in, RESULT out.
    /// Returns the proposal seq.
    fn one_step(s: &mut System, reasoning: &[u8], action: Action, verdict: u8) {
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        s.write(0x00_C0C4, cause::PROPOSAL);
        let seq = s.read(0x00_C0C6);
        request(s, op::RESULT, &[seq, 0, verdict, 0], crc16(&[seq, 0, verdict, 0]));
        let _ = (reasoning, action);
    }

    /// A backend that records the history context the card hands it, so a
    /// test can see what would seed the next prompt.
    struct CtxSpy { out: std::collections::VecDeque<Event>, ctx: std::sync::Arc<std::sync::Mutex<Vec<u8>>> }
    impl Backend for CtxSpy {
        fn submit(&mut self, req: Request) {
            if let Request::History(c) = req { *self.ctx.lock().unwrap() = c; }
        }
        fn reset(&mut self) {} // the script survives the test's resets
        fn poll(&mut self) -> Option<Event> { self.out.pop_front() }
    }

    fn history_card(events: Vec<Event>) -> (System, std::sync::Arc<std::sync::Mutex<Vec<u8>>>) {
        let ctx = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let spy = CtxSpy { out: events.into(), ctx: ctx.clone() };
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(spy)))).unwrap();
        s.write(0x00_C02D, 0x10);
        (s, ctx)
    }

    /// The context the card would seed the next prompt with (empty while
    /// quarantined): ring GENERATE and read what the backend received.
    fn prompt_ctx(s: &mut System, ctx: &std::sync::Mutex<Vec<u8>>) -> Vec<u8> {
        request(s, op::GENERATE, &[], 0xFFFF);
        let c = ctx.lock().unwrap().clone();
        // End it, as a real GENERATE ends: a busy card refuses the next (#46).
        request(s, op::CANCEL, &[], 0xFFFF);
        c
    }

    fn read_history(s: &mut System) -> Vec<u8> {
        s.write(0x00_C0C4, 0xFF);
        request(s, op::HISTORY_READ, &[], 0xFFFF);
        s.slots[4].as_mut().unwrap().tick(0);
        s.read(0x00_C400);
        s.write(0x00_C0C3, 1);
        assert_eq!(s.read(0x00_C802), op::HISTORY);
        let len = s.read(0x00_C804) as u32 | (s.read(0x00_C805) as u32) << 8;
        (0..len).map(|i| s.read(0x00_C800 + HEADER as u32 + i)).collect()
    }

    #[test]
    fn history_records_a_step_and_history_read_copies_it_out() {
        let (mut s, _ctx) = history_card(vec![
            Event::Reasoning(b"text mode is on".to_vec()),
            Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
        ]);
        one_step(&mut s, b"text mode is on", Action::SoftSwitch { addr: 0xC051, write: None }, 0);
        let rec = read_history(&mut s);
        // [kind=3 (SOFT_SWITCH), verdict=0, value=0, hash u32, rlen u16, reasoning]
        assert_eq!((rec[0], rec[1]), (3, 0));
        let rlen = u16::from_le_bytes([rec[7], rec[8]]) as usize;
        assert_eq!(&rec[9..9 + rlen], b"text mode is on");
        // A bus write into the page HISTORY_READ filled must not touch the store.
        s.read(0x00_C400);
        s.write(0x00_C0C3, 1);
        for i in 0..64 { s.write(0x00_C800 + HEADER as u32 + i, 0xFF); }
        s.read(0x00_CFFF);
        s.write(0x00_C0C4, cause::RESPONSE);
        let again = read_history(&mut s);
        assert_eq!(again, rec, "the store is copied out, never mapped");
    }

    /// Answer the next posted proposal with `verdict` and `data`, as the
    /// driver would.
    fn answer(s: &mut System, verdict: u8, data: &[u8]) {
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        let seq = s.read(0x00_C0C6);
        let p = [&[seq, 0, verdict, 0][..], data].concat();
        request(s, op::RESULT, &p, crc16(&p));
    }

    #[test]
    fn earlier_sessions_show_each_action_as_text_with_its_result() {
        // The 2026-10-18 run log: EARLIER SESSIONS showed an EXEC as its
        // request frame's bytes in hex ("[07, FF, FF, 67, 00, 70, ...]").
        let (mut s, ctx) = history_card(vec![
            Event::Reasoning(b"say hi".to_vec()),
            Event::Propose(Action::Exec { frame: GLOBALS, source: b"print('hi')\nx = 1\ny = 2".to_vec() }),
            Event::Propose(Action::Eval { frame: GLOBALS, source: b"nope".to_vec() }),
            Event::Propose(Action::State),
        ]);
        answer(&mut s, 0, &ExecResult { output: b"hi\n".to_vec(), ..ExecResult::default() }.encode());
        answer(&mut s, 0, &ExecResult { error: b"NameError: name 'nope' is not defined".to_vec(), ..ExecResult::default() }.encode());
        answer(&mut s, 0, &StateResult::default().encode());
        let c = String::from_utf8(prompt_ctx(&mut s, &ctx)).unwrap();
        assert_eq!(c, "- say hi -> exec \"print('hi')\" (+2 lines): printed \"hi\\x0A\"\n\
            - eval nope: raised NameError: name 'nope' is not defined\n\
            - state: done\n");
    }

    #[test]
    fn the_digest_drops_whole_lines_only() {
        // web-4's EARLIER SESSIONS opened mid-line ("79, 2C, 77, ...").
        let mut h = History::new(300);
        for i in 0..20 {
            h.append(Step { goal: vec![], reasoning: format!("step {i} {}", "x".repeat(30)).into_bytes(),
                action: Action::State, verdict: 0, value: 0, outcome: "done".into(), frame_hash: 0 });
        }
        let c = String::from_utf8(h.prompt_context(2)).unwrap();
        assert!(c.lines().all(|l| l.starts_with("- step ")), "{c}");
    }

    #[test]
    fn kill_quarantines_history_then_keep_or_clear_releases_it() {
        let (mut s, ctx) = history_card(vec![
            Event::Reasoning(b"typed I".to_vec()),
            Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
        ]);
        one_step(&mut s, b"typed I", Action::SoftSwitch { addr: 0xC051, write: None }, 0);
        assert!(!prompt_ctx(&mut s, &ctx).is_empty(), "history feeds the prompt");
        s.write(0x00_C0C9, KILL_KEY);
        s.reset(); // /RST clears the kill but history persists, still quarantined
        s.write(0x00_C02D, 0x10);
        assert!(prompt_ctx(&mut s, &ctx).is_empty(), "KILL quarantines it across /RST");
        assert!(!read_history(&mut s).is_empty(), "still readable for forensics");
        // The driver rings KEEP after a hardware-$C000 confirm.
        request(&mut s, op::KEEP, &[], crc16(&[]));
        s.slots[4].as_mut().unwrap().tick(0);
        assert!(!prompt_ctx(&mut s, &ctx).is_empty(), "KEEP releases it back into the prompt");
    }

    #[test]
    fn keep_is_gated_by_the_trust_window() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None })]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        // Before any proposal the trust window is open: KEEP is honoured.
        request(&mut s, op::KEEP, &[], crc16(&[]));
        s.slots[4].as_mut().unwrap().tick(0);
        assert!(!audit.entries().contains(&AuditEntry::KeepRefused));
        // The first proposal closes the window.
        s.slots[4].as_mut().unwrap().tick(0);
        s.write(0x00_C0C4, cause::PROPOSAL);
        request(&mut s, op::RESULT, &[1, 0, 0, 0], crc16(&[1, 0, 0, 0]));
        // KEEP now widens trust after the latch: refused and audited.
        request(&mut s, op::KEEP, &[], crc16(&[]));
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER]), (op::ERROR, error::LATCHED));
        assert!(audit.entries().contains(&AuditEntry::KeepRefused));
    }

    #[test]
    fn caps_grant_latches_closed_at_the_first_proposal() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([
            Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
            Event::Propose(Action::SoftSwitch { addr: 0xC052, write: None }),
        ]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        // Grant works before any proposal.
        assert_eq!(grant(&mut s), CAP_DMA);
        s.write(0x00_C0C8, 0x00); // revoke, still open
        // First proposal posts and latches grants closed.
        s.slots[4].as_mut().unwrap().tick(0);
        s.write(0x00_C0C4, cause::PROPOSAL);
        // Answer it: grants stay closed even though nothing is outstanding now.
        request(&mut s, op::RESULT, &[1, 0, 0, 0], crc16(&[1, 0, 0, 0]));
        // Nothing is outstanding now, so this is the latch, not the mid-action rule.
        assert_eq!(grant(&mut s), 0, "grant after the first proposal");
        assert!(audit.entries().contains(&AuditEntry::GrantRefused));
    }

    #[test]
    fn dma_needs_a_physical_arm_after_each_reset() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        // Constructed with the switch already on: not an arm.
        s.insert_card(4, Box::new(Pythia::new(4).with_dma_switch(true))).unwrap();
        s.write(0x00_C02D, 0x10);
        assert_eq!(grant(&mut s), CAP_DMA);
        assert_eq!(s.read(0x00_C0C0) & status::DMA_LIVE, 0, "on across /RST is not armed");
        // off->on edge after /RST arms it.
        arm_switch(&mut s);
        assert_eq!(s.read(0x00_C0C0) & status::DMA_LIVE, status::DMA_LIVE);
        // A /RST disarms; the switch stays on, but DMA is dead until re-armed.
        s.reset();
        s.write(0x00_C02D, 0x10);
        assert_eq!(grant(&mut s), CAP_DMA);
        assert_eq!(s.read(0x00_C0C0) & status::DMA_LIVE, 0, "/RST disarmed");
        arm_switch(&mut s);
        assert_eq!(s.read(0x00_C0C0) & status::DMA_LIVE, status::DMA_LIVE);
    }

    #[test]
    fn no_grant_and_no_audit_read_while_a_proposal_is_outstanding() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None })]);
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)).with_dma_switch(true))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(grant(&mut s), 0, "granted while the agent was mid-action");
        s.write(0x00_C0C4, cause::PROPOSAL);
        request(&mut s, op::AUDIT_READ, &[], 0xFFFF);
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(page1(&mut s)[HEADER], error::AGENT_BUSY);
        s.write(0x00_C0C4, cause::ERROR);
        request(&mut s, op::RESULT, &[1, 0, 0, 0], crc16(&[1, 0, 0, 0]));
        // The proposal is answered, but the window latched shut at the first
        // proposal: only /RST reopens it (the grant-latch test covers that).
        assert_eq!(grant(&mut s), 0, "latched closed since the first proposal");
    }

    #[test]
    fn control_soft_reset_revokes_grants_and_leaves_irq_disabled() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::new(4).with_dma_switch(true))).unwrap();
        s.write(0x00_C02D, 0x10);
        assert_eq!(grant(&mut s), CAP_DMA);
        s.write(0x00_C0C1, control::IRQ_ENABLE | control::SOFT_RESET);
        assert_eq!(s.read(0x00_C0C8), 0, "grant survived soft reset");
        assert_eq!(s.read(0x00_C0C1) & control::IRQ_ENABLE, 0);
        assert!(!s.irq_line());
    }

    #[test]
    fn default_challenge_is_unpredictable() {
        // OS randomness unless a seed is given: two cards, 4 boots each.
        let seq = || {
            let mut s = System::new(vec![0xEE; 0x2_0000], 2);
            s.insert_card(4, Box::new(Pythia::new(4))).unwrap();
            s.write(0x00_C02D, 0x10);
            (0..4).map(|_| { let c = s.read(0x00_C0C7); s.reset(); c }).collect::<Vec<_>>()
        };
        assert_ne!(seq(), seq(), "same challenges twice: fixed default seed");
    }

    #[test]
    fn challenge_sequence_is_reproducible_from_the_seed() {
        let seq = |seed| {
            let mut s = System::new(vec![0xEE; 0x2_0000], 2);
            s.insert_card(4, Box::new(Pythia::new(4).with_seed(seed))).unwrap();
            s.write(0x00_C02D, 0x10);
            let mut v = vec![];
            for _ in 0..4 { v.push(s.read(0x00_C0C7)); s.reset(); }
            v
        };
        assert_eq!(seq(7), seq(7));
        assert_ne!(seq(7), seq(8));
        let v = seq(7);
        assert!(v.windows(2).any(|w| w[0] != w[1]), "challenge changes per reset: {v:?}");
    }

    #[test]
    fn frames_reach_the_backend_until_killed() {
        use std::sync::{Arc, Mutex};
        struct Eye(Arc<Mutex<Vec<(u32, usize, usize)>>>);
        impl Backend for Eye {
            fn submit(&mut self, _: Request) {}
            fn poll(&mut self) -> Option<Event> { None }
            fn reset(&mut self) {}
            fn frame(&mut self, px: &[u32], w: usize, h: usize) { self.0.lock().unwrap().push((px[0], w, h)); }
        }
        let seen = Arc::new(Mutex::new(vec![]));
        let mut p = Pythia::with_backend(4, Box::new(Eye(seen.clone())));
        p.video_frame(&[0xABCDEF, 0], 2, 1);
        p.devsel(reg::KILL, Some(KILL_KEY), 0);
        p.video_frame(&[1, 0], 2, 1);
        assert_eq!(*seen.lock().unwrap(), vec![(0xABCDEF, 2, 1)]);
    }

    #[test]
    fn backend_errors_carry_their_message_after_the_code() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let echo = Echo::scripted([Event::Error(b"no JSON action".to_vec())]);
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(echo)))).unwrap();
        s.write(0x00_C02D, 0x10);
        s.write(0x00_C0C4, 0xFF);
        s.slots[4].as_mut().unwrap().tick(0);
        s.read(0x00_C400);
        s.write(0x00_C0C3, 1);
        let f: Vec<u8> = (0..HEADER as u32 + 15).map(|i| s.read(0x00_C800 + i)).collect();
        assert_eq!((f[2], f[4]), (op::ERROR, 15));
        assert_eq!(f[HEADER], error::BACKEND);
        assert_eq!(&f[HEADER + 1..], b"no JSON action");
    }

    // ---- P6: exceptions to the agent -----------------------------------

    fn pythia(s: &System) -> &Pythia {
        s.slots[4].as_ref().unwrap().as_any().unwrap().downcast_ref().unwrap()
    }

    fn sample_frames() -> FramesResult {
        FramesResult {
            class: b"ZeroDivisionError".to_vec(),
            message: b"division by zero".to_vec(),
            trigger: trigger::AGENT,
            total: 2,
            frames: vec![
                PauseFrame { function: b"f".to_vec(), line: 3, flags: 0, total: 1,
                    locals: vec![(b"x".to_vec(), b"int".to_vec(), b"0".to_vec())] },
                PauseFrame { function: b"<module>".to_vec(), line: 1, flags: frame_flag::BASE, total: 0, locals: vec![] },
            ],
        }
    }

    #[test]
    fn frames_steer_and_catch_encode_and_need_no_capability() {
        // docs/design/pythia-palimpsest.md P6.
        assert_eq!(Action::Frames.encode(), vec![10]);
        // Frame indexes are u16 (mailbox #7): a stack can be 900 deep.
        assert_eq!(Action::Steer { act: SteerAct::Unwind, frame: 0x0102, source: b"1".to_vec() }.encode(), vec![11, 0, 2, 1, 1, 0, b'1']);
        assert_eq!(Action::Catch { names: b"ZeroDivisionError".to_vec() }.encode(),
            [&[12, 17, 0][..], b"ZeroDivisionError"].concat());
        for a in [Action::Frames, Action::Steer { act: SteerAct::Unwind, frame: 0, source: vec![] }, Action::Catch { names: vec![] }] {
            assert!(!mandatory_denied(&a));
            assert_eq!(Pythia::new(4).refusal(&a), None, "{a:?}");
        }
    }

    #[test]
    fn a_frames_result_round_trips_and_decodes_strictly() {
        let f = sample_frames();
        let e = f.encode();
        assert_eq!(FramesResult::decode(&e), Some(f.clone()));
        assert_eq!(FramesResult::decode(&e[..e.len() - 1]), None, "truncated");
        assert_eq!(FramesResult::decode(&[e.as_slice(), &[0]].concat()), None, "trailing bytes");
        // the layout the driver writes: class, message, trigger, total, given
        assert_eq!(&e[..2], &17u16.to_le_bytes());
        assert_eq!(&e[2 + 17 + 2 + 16..2 + 17 + 2 + 16 + 5], &[trigger::AGENT, 2, 0, 2, 0]);
    }

    #[test]
    fn a_pause_note_round_trips_and_says_where_it_stopped() {
        let p = Pause { trigger: trigger::UNCAUGHT, frames: 2, line: 3, class: b"ZeroDivisionError".to_vec(),
            message: b"division by zero".to_vec(), function: b"f".to_vec() };
        assert_eq!(Pause::decode(&p.encode()), Some(p.clone()));
        assert_eq!(Pause::decode(&p.encode()[..5]), None);
        assert_eq!(p.at(), "ZeroDivisionError in f, line 3");
        assert_eq!(p.summary(), "ZeroDivisionError: division by zero in f, line 3 (2 frames)");
    }

    #[test]
    fn a_steer_is_audited_before_it_runs_and_frames_and_catch_are_full_control() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let steer = Action::Steer { act: SteerAct::Unwind, frame: 0, source: vec![] };
        let catch = Action::Catch { names: b"KeyError".to_vec() };
        let echo = Echo::scripted([Event::Propose(Action::Frames), Event::Propose(steer.clone()), Event::Propose(catch.clone())]);
        let card = Pythia::with_backend(4, Box::new(echo));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        s.slots[4].as_mut().unwrap().tick(0);
        assert!(pythia(&s).code_posted(), "FRAMES is a full-control kind: a KILL resets");
        s.write(0x00_C0C4, 0xFF);
        let r = [1, 0, 0, 0];
        request(&mut s, op::RESULT, &r, crc16(&r));
        s.slots[4].as_mut().unwrap().tick(0);
        // posted, no RESULT yet: already in the log, with its digest
        let body = &steer.encode()[1..];
        let e = audit.entries();
        assert!(e.contains(&AuditEntry::Proposed { seq: 2, action: steer.clone() }), "{e:?}");
        assert!(e.contains(&AuditEntry::Code { seq: 2, kind: 11, len: body.len() as u16, hash: fnv1a(body) }), "{e:?}");
        // CATCH too, for a uniform kind (mailbox #12)
        s.write(0x00_C0C4, 0xFF);
        let r = [2, 0, 0, 0];
        request(&mut s, op::RESULT, &r, crc16(&r));
        s.slots[4].as_mut().unwrap().tick(0);
        let body = &catch.encode()[1..];
        assert!(audit.entries().contains(&AuditEntry::Code { seq: 3, kind: 12, len: body.len() as u16, hash: fnv1a(body) }));
    }

    #[test]
    fn a_paused_note_from_the_guest_is_kept_for_the_host_and_never_reaches_the_backend() {
        use std::sync::{Arc, Mutex};
        struct Ear(Arc<Mutex<Vec<Request>>>);
        impl Backend for Ear {
            fn submit(&mut self, r: Request) { self.0.lock().unwrap().push(r); }
            fn poll(&mut self) -> Option<Event> { None }
            fn reset(&mut self) {}
        }
        let heard = Arc::new(Mutex::new(vec![]));
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Ear(heard.clone()))))).unwrap();
        s.write(0x00_C02D, 0x10);
        assert_eq!(pythia(&s).pause(), None);
        let p = Pause { trigger: trigger::UNCAUGHT, frames: 2, line: 3, class: b"ZeroDivisionError".to_vec(),
            message: b"division by zero".to_vec(), function: b"f".to_vec() };
        let e = p.encode();
        request(&mut s, op::PAUSED, &e, crc16(&e));
        assert_eq!(pythia(&s).pause(), Some(&p), "no session needed");
        assert!(heard.lock().unwrap().is_empty(), "no model call: the backend hears nothing");
        request(&mut s, op::PAUSED, &[], crc16(&[]));
        assert_eq!(pythia(&s).pause(), None, "empty: the pause closed");
        request(&mut s, op::PAUSED, &e[..4], crc16(&e[..4]));
        assert_eq!(pythia(&s).pause(), None);
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER]), (op::ERROR, error::MALFORMED), "a note that doesn't parse is an error");
        // a reset or a KILL ends any pause: nothing can resume it through the card
        request(&mut s, op::PAUSED, &e, crc16(&e));
        s.reset();
        assert_eq!(pythia(&s).pause(), None, "a reset ends it");
    }

    /// Mailbox #12: a parked chain is code the card can't trust to stop, so
    /// a KILL during a type (b) pause resets the machine, even with no
    /// session ever started (#39's rule).
    #[test]
    fn kill_during_a_pause_with_no_session_resets_the_machine() {
        let mut s = sys();
        let e = Pause { trigger: trigger::UNCAUGHT, frames: 1, line: 1, class: b"KeyError".to_vec(),
            message: b"'k'".to_vec(), function: b"<module>".to_vec() }.encode();
        request(&mut s, op::PAUSED, &e, crc16(&e));
        assert!(pythia(&s).code_posted(), "a pause note makes it full control");
        s.write(0x00_C0C9, KILL_KEY);
        assert_eq!(pythia(&s).pause(), None, "a KILL ends it");
        let card = s.slots[4].as_mut().unwrap();
        card.tick(KILL_RESET_TICKS / 2);
        assert!(!card.reset_line(), "a grace first");
        card.tick(KILL_RESET_TICKS);
        assert!(card.reset_line(), "then /RES");
        s.reset(); // the reset the card asserted
        assert_eq!(s.read(0x00_C0C0) & status::KILLED, status::KILLED, "still KILLED");
        assert!(pythia(&s).code_posted(), "and full control: only a cold start clears them");
        s.reset(); // an external /RST
        assert_eq!(s.read(0x00_C0C0) & status::KILLED, 0);
        assert!(!pythia(&s).code_posted());
        // A close note alone (no pause opened) doesn't make it full control.
        request(&mut s, op::PAUSED, &[], crc16(&[]));
        assert!(!pythia(&s).code_posted());
    }

    #[test]
    fn the_debugger_switch_is_the_hosts_and_reads_zero_when_off_or_killed() {
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::new(4))).unwrap();
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C0CB), 0, "off by default");
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::new(4).with_debugger(true))).unwrap();
        s.write(0x00_C02D, 0x10);
        assert_eq!(s.read(0x00_C0CB), 1);
        s.write(0x00_C0CB, 0);
        assert_eq!(s.read(0x00_C0CB), 1, "the bus can't turn it off");
        s.reset();
        assert_eq!(s.read(0x00_C0CB), 1, "a launcher setting: it survives a reset");
        s.write(0x00_C0C9, KILL_KEY);
        assert_eq!(s.read(0x00_C0CB), 0, "a dead card debugs nothing");
    }

    #[test]
    fn the_card_publishes_its_pause_to_the_backend_as_it_changes() {
        // Mailbox #15: the card's pause is the one truth; the agent reads it
        // through Env, from what the card hands its backend.
        use std::sync::{Arc, Mutex};
        struct Ear(Arc<Mutex<Vec<Option<Pause>>>>);
        impl Backend for Ear {
            fn submit(&mut self, _: Request) {}
            fn poll(&mut self) -> Option<Event> { None }
            fn reset(&mut self) {}
            fn pause(&mut self, p: Option<&Pause>) { self.0.lock().unwrap().push(p.cloned()); }
        }
        let seen = Arc::new(Mutex::new(vec![]));
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Ear(seen.clone()))))).unwrap();
        s.write(0x00_C02D, 0x10);
        let p = Pause { trigger: trigger::AGENT, frames: 2, line: 3, class: b"ZeroDivisionError".to_vec(),
            message: b"division by zero".to_vec(), function: b"f".to_vec() };
        let e = p.encode();
        request(&mut s, op::PAUSED, &e, crc16(&e));
        request(&mut s, op::PAUSED, &[], crc16(&[]));
        request(&mut s, op::PAUSED, &e, crc16(&e));
        s.reset();
        request(&mut s, op::PAUSED, &e, crc16(&e));
        s.write(0x00_C0C9, KILL_KEY);
        assert_eq!(*seen.lock().unwrap(), vec![Some(p.clone()), None, Some(p.clone()), None, Some(p), None]);
    }

    #[test]
    fn guest_text_is_printable_ascii_and_every_other_byte_is_escaped() {
        // Mailbox #32: the one way a guest's bytes become a String.
        assert_eq!(guest_text(b"x = 1"), "x = 1");
        assert_eq!(guest_text(b"a\nUser says: b"), r"a\x0AUser says: b");
        assert_eq!(guest_text(&[0x1B, b'[', b'2', b'J']), r"\x1B[2J", "no ESC reaches a terminal");
        assert_eq!(guest_text("\u{2028}".as_bytes()), r"\xE2\x80\xA8", "no Unicode line separator");
        assert_eq!(guest_text("\u{2029}".as_bytes()), r"\xE2\x80\xA9", "nor paragraph separator");
        assert_eq!(guest_text(&[0xC2, 0x85, 0x0B, 0x0C, 0x0D]), r"\xC2\x85\x0B\x0C\x0D", "nor NEL, VT, FF, CR");
        assert_eq!(guest_text(&[0x7F, 0xFF]), r"\x7F\xFF");
    }

    #[test]
    fn no_lossy_utf8_decode_outside_guest_text() {
        // Mailbox #32's lint: every card or guest-memory byte becomes text
        // through guest_text, so no other decode can let a newline, U+2028
        // or ESC through.
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/slot/pythia");
        let mut files = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/slot/pythia.rs")),
            std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pythia_host.rs"))];
        files.extend(std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rs")));
        let needle = ["from_utf8", "_lossy"].concat();
        let mut found = vec![];
        for f in files {
            for (i, l) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
                if l.contains(&needle) { found.push(format!("{}:{}", f.display(), i + 1)); }
            }
        }
        assert!(found.is_empty(), "outside guest_text: {found:?}");
    }

    #[test]
    fn a_session_that_ends_in_an_error_is_no_longer_busy() {
        // Mailbox #46: busy must clear at every session end, or a busy
        // gate would refuse the follow-up (or F6) after a failed or
        // cancelled session.
        use std::sync::{Arc, Mutex};
        struct Later(Arc<Mutex<std::collections::VecDeque<Event>>>);
        impl Backend for Later {
            fn submit(&mut self, _: Request) {}
            fn poll(&mut self) -> Option<Event> { self.0.lock().unwrap().pop_front() }
            fn reset(&mut self) {}
        }
        // (An exact backend: Echo ends every AGENT with a last TOKENS, which
        // clears busy and would hide this.)
        for (start, end) in [(op::AGENT, Event::Error(b"no JSON action".to_vec())), (op::AGENT, Event::Error(backend::CANCELLED.to_vec())),
            (op::GENERATE, Event::Error(b"server down".to_vec()))] {
            let events = Arc::new(Mutex::new(std::collections::VecDeque::new()));
            let mut s = System::new(vec![0xEE; 0x2_0000], 2);
            s.reset();
            s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Later(events.clone()))))).unwrap();
            s.write(0x00_C02D, 0x10);
            request(&mut s, start, &[], crc16(&[]));
            assert_eq!(s.read(0x00_C0C0) & status::BUSY, status::BUSY, "a session runs");
            events.lock().unwrap().push_back(end.clone());
            s.slots[4].as_mut().unwrap().tick(0);
            assert_eq!(s.read(0x00_C0C0) & status::BUSY, 0, "ended by {end:?}");
        }
    }

    #[test]
    fn a_soft_reset_ends_the_session_as_a_reset_does() {
        // Mailbox #46 (b): Request::Cancel and the backend's reset (its
        // generation bump, #51), so nothing the old session produces reaches
        // the next.
        use std::sync::{Arc, Mutex};
        struct Ear(Arc<Mutex<Vec<String>>>);
        impl Backend for Ear {
            fn submit(&mut self, r: Request) { self.0.lock().unwrap().push(format!("{r:?}")); }
            fn poll(&mut self) -> Option<Event> { None }
            fn reset(&mut self) { self.0.lock().unwrap().push("reset".into()); }
        }
        let heard = Arc::new(Mutex::new(vec![]));
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Ear(heard.clone()))))).unwrap();
        s.write(0x00_C02D, 0x10);
        request(&mut s, op::AGENT, &[], crc16(&[]));
        heard.lock().unwrap().clear();
        s.write(0x00_C0C1, control::SOFT_RESET);
        assert_eq!(*heard.lock().unwrap(), ["Cancel", "reset"]);
        assert_eq!(s.read(0x00_C0C0) & status::BUSY, 0);
    }

    #[test]
    fn while_a_session_runs_prompt_generate_and_agent_are_refused_silently_and_audited() {
        // Mailbox #46 (a), the lead's choice (1): agent code that pokes the
        // card can't start an unasked model call or cancel the session; no
        // frame is posted (the guest's serve() ends on any ERROR).
        use std::sync::{Arc, Mutex};
        struct Ear(Arc<Mutex<Vec<String>>>);
        impl Backend for Ear {
            fn submit(&mut self, r: Request) { self.0.lock().unwrap().push(format!("{r:?}")); }
            fn poll(&mut self) -> Option<Event> { None }
            fn reset(&mut self) {}
        }
        let heard = Arc::new(Mutex::new(vec![]));
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let card = Pythia::with_backend(4, Box::new(Ear(heard.clone())));
        let audit = card.audit();
        s.insert_card(4, Box::new(card)).unwrap();
        s.write(0x00_C02D, 0x10);
        request(&mut s, op::AGENT, &[], crc16(&[]));
        heard.lock().unwrap().clear();
        for o in [op::GENERATE, op::PROMPT, op::AGENT] {
            let p = if o == op::PROMPT { b"say hi".to_vec() } else { vec![] };
            request(&mut s, o, &p, crc16(&p));
        }
        s.slots[4].as_mut().unwrap().tick(0);
        assert!(heard.lock().unwrap().is_empty(), "nothing submitted: {:?}", heard.lock().unwrap());
        assert_eq!(s.read(0x00_C0C0) & (status::ERROR | status::RESPONSE), 0, "no frame posted");
        assert_eq!(s.read(0x00_C0C0) & status::BUSY, status::BUSY, "the session goes on");
        let refused: Vec<_> = audit.entries().into_iter().filter(|e| matches!(e, AuditEntry::BusyRefused { .. })).collect();
        assert_eq!(refused, [AuditEntry::BusyRefused { op: op::GENERATE }, AuditEntry::BusyRefused { op: op::PROMPT }, AuditEntry::BusyRefused { op: op::AGENT }]);
        assert_eq!(pythia(&s).audit_records()[..4], [12, 0, 0, op::GENERATE], "AUDIT_READ kind 12");
        // Once the session ends, they're taken again.
        s.write(0x00_C0C0 + reg::CONTROL as u32, control::SOFT_RESET);
        request(&mut s, op::GENERATE, &[], crc16(&[]));
        assert!(heard.lock().unwrap().iter().any(|r| r == "Generate"), "{:?}", heard.lock().unwrap());
    }

    #[test]
    fn a_soft_reset_mid_session_tells_the_guest_and_swallows_the_late_result() {
        // Mailbox #52: the guest's serve() must hear the session ended
        // (backend.reset() drops the backend's own CANCELLED), and the RESULT
        // of the proposal the reset dropped mustn't draw an ERROR that would
        // end the next session.
        // An exact backend: one proposal and nothing else (Echo's last
        // TOKENS would end the session before the reset).
        struct One(Option<Event>);
        impl Backend for One {
            fn submit(&mut self, _: Request) {}
            fn poll(&mut self) -> Option<Event> { self.0.take() }
            fn reset(&mut self) {} // the script survives the insert's reset
        }
        let mut s = System::new(vec![0xEE; 0x2_0000], 2);
        s.reset();
        let one = One(Some(Event::Propose(Action::Exec { frame: GLOBALS, source: b"poke(0xC0C1, 64)".to_vec() })));
        s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(one)))).unwrap();
        s.write(0x00_C02D, 0x10);
        request(&mut s, op::AGENT, &[], crc16(&[]));
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!(f[2], op::PROPOSE);
        s.write(0x00_C0C4, 0xFF); // the driver takes it; the EXEC runs...
        s.write(0x00_C0C1, control::SOFT_RESET); // ...and its code soft-resets the card
        s.slots[4].as_mut().unwrap().tick(0);
        let f = page1(&mut s);
        assert_eq!((f[2], f[HEADER]), (op::ERROR, error::CANCELLED), "the guest hears the session ended");
        s.write(0x00_C0C4, 0xFF);
        let r = [1, 0, 0, 0]; // the EXEC's RESULT, late
        request(&mut s, op::RESULT, &r, crc16(&r));
        s.slots[4].as_mut().unwrap().tick(0);
        assert_eq!(s.read(0x00_C0C0) & (status::ERROR | status::RESPONSE), 0, "no NO_SUCH_PROPOSAL left for the next session");
    }
}

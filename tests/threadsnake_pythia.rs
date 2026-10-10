//! Pythia and Palimpsest (docs/design/pythia-palimpsest.md, P2 and P3):
//! the card's EXEC/EVAL/STATE protocol against a booted Palimpsest.

use honeycrisp::cpu::Bus;
use honeycrisp::slot::pythia::backend::{Echo, Event};
use honeycrisp::slot::pythia::{status, Action, AuditEntry, AuditLog, Pythia, KILL_KEY};
use honeycrisp::threadsnake::{screen, Repl};

/// A machine at >>> with a card proposing `actions`; `k = 1` set first.
fn rig(actions: Vec<Action>) -> (Repl, AuditLog) {
    let mut r = Repl::boot().unwrap();
    r.exec("k = 1", 100).unwrap();
    let echo = Echo::scripted(actions.into_iter().map(Event::Propose));
    let card = Pythia::with_backend(4, Box::new(echo));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card));
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10); // slot 4: the card
    (r, audit)
}

/// Type `line` (no driver: the card's exec stays posted) and let it run;
/// then a sentinel on the text page that only a reset (HOME) clears
/// (mailbox #46).
fn run_typed(r: &mut Repl, line: &str) {
    for c in line.bytes().chain(*b"\r\r") {
        r.press(c);
    }
    r.frames(20);
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.frames(2);
    assert_eq!(r.m.sys.read(SENTINEL), b'Q' | 0x80, "nothing clears it but a reset");
}
const SENTINEL: u32 = 0x00_07F7;

/// KILL, then: the card resets the machine within `frames` (the sentinel
/// gone, KillReset logged), Palimpsest comes back to >>> cold (the
/// session's `k` gone), and the card is still KILLED until an external
/// /RST.
fn kill_resets(r: &mut Repl, audit: &AuditLog, frames: u64) {
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.frames(frames);
    assert!(audit.entries().contains(&AuditEntry::KillReset), "the card reset the machine");
    assert_ne!(r.m.sys.read(SENTINEL), b'Q' | 0x80, "and the machine really reset");
    let mut back = false;
    for _ in 0..600 {
        r.m.run_frame();
        if screen(&r.m).iter().any(|l| l.starts_with(">>>")) {
            back = true;
            break;
        }
    }
    assert!(back, "Palimpsest back at >>>:\n{}", screen(&r.m).join("\n"));
    // A cold start: the session's globals are gone (and the serial copy
    // is off, as at power-on: the harness turns it back on).
    r.m.sys.write(honeycrisp::rom::TS_FLAGS as u32, honeycrisp::rom::TS_SERIAL);
    r.sync();
    let out = r.exec("print(k)", 200).unwrap().text;
    assert!(out.contains("NameError: name 'k' is not defined"), "a cold start: {out}");
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::KILLED, status::KILLED, "still KILLED after its own reset");
    r.m.reset();
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::KILLED, 0, "an external /RST clears it");
}

/// Mailbox #5 R1 / #9 / #39: KILL in a full-control session resets the
/// machine, whatever the code does: masking the keyboard, ...
#[test]
fn kill_resets_a_session_whose_code_masks_the_keyboard() {
    let (mut r, audit) = rig(vec![Action::Exec { source: b"while True: poke(0xC010, 0)".to_vec() }]);
    run_typed(&mut r, "while True: poke(0xC010, 0)");
    assert!(audit.entries().iter().any(|e| matches!(e, AuditEntry::Code { kind: 7, .. })), "posted");
    kill_resets(&mut r, &audit, 30);
}

/// ... forging the old KILL_ACK (ce02f0b's, now gone) ...
#[test]
fn kill_resets_a_session_whose_code_forges_an_ack() {
    let (mut r, audit) = rig(vec![Action::Exec { source: b"x".to_vec() }]);
    run_typed(&mut r, "while True: poke(0xC010, 0); poke(0xC0C9, 0x5A)");
    kill_resets(&mut r, &audit, 30);
}

/// ... or nothing pending at all: an idle full-control session.
#[test]
fn kill_resets_an_idle_full_control_session() {
    let (mut r, audit) = rig(vec![Action::Eval { source: b"1".to_vec() }]);
    r.frames(2);
    // the driver's answer (a RESULT for seq 1), written as the driver would
    let s = &mut r.m.sys;
    s.write(0x00_C0C4, 0x07);
    let p = [1u8, 0, 0, 0];
    s.read(0x00_C400);
    s.write(0x00_C0C3, 0);
    let crc = honeycrisp::slot::pythia::crc16(&p);
    let h = [1u8, 0, honeycrisp::slot::pythia::op::RESULT, 0x10, 4, 0, crc as u8, (crc >> 8) as u8];
    for (i, b) in h.iter().chain(&p).enumerate() {
        s.write(0x00_C800 + i as u32, *b);
    }
    s.write(0x00_C0C2, honeycrisp::slot::pythia::op::RESULT);
    r.frames(2);
    assert!(audit.entries().iter().any(|e| matches!(e, AuditEntry::Verdict { seq: 1, .. })), "answered: nothing pending");
    run_typed(&mut r, "print('idle')");
    kill_resets(&mut r, &audit, 30);
}

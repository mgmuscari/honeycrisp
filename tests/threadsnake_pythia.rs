//! Pythia and Palimpsest (docs/design/pythia-palimpsest.md, P2 and P3):
//! the card's EXEC/EVAL/STATE protocol against a booted Palimpsest.

use honeycrisp::cpu::Bus;
use honeycrisp::slot::pythia::backend::{Echo, Event};
use honeycrisp::slot::pythia::{status, Action, AuditEntry, Pythia, KILL_KEY};
use honeycrisp::threadsnake::{screen, Repl};

/// Mailbox #5 R1 / #9: a KILL during an exec whose code masks the keyboard
/// (so Ctrl-C can't reach it) and never comes back to >>> to ack: half a
/// second later the card resets the machine, Palimpsest comes back up, and
/// the card stays KILLED until an external /RST.
#[test]
fn kill_during_masked_code_resets_the_machine_and_stays_killed() {
    let mut r = Repl::boot().unwrap();
    let echo = Echo::scripted([Event::Propose(Action::Exec { source: b"while True: poke(0xC010, 0)".to_vec() })]);
    let card = Pythia::with_backend(4, Box::new(echo));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card));
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10); // slot 4: the card
    // The code the exec would run, typed in (P3's driver isn't here: the
    // card only sees an exec posted and no ack).
    for c in b"while True: poke(0xC010, 0)\r\r" {
        r.press(*c);
    }
    r.frames(20);
    assert!(audit.entries().iter().any(|e| matches!(e, AuditEntry::Code { kind: 7, .. })), "posted");
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.frames(10);
    assert!(!audit.entries().contains(&AuditEntry::KillReset), "not yet");
    r.frames(40);
    assert!(audit.entries().contains(&AuditEntry::KillReset), "the card reset the machine");
    let mut back = false;
    for _ in 0..600 {
        r.m.run_frame();
        if screen(&r.m).iter().any(|l| l.starts_with(">>>")) {
            back = true;
            break;
        }
    }
    assert!(back, "Palimpsest back at >>>:\n{}", screen(&r.m).join("\n"));
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::KILLED, status::KILLED, "still KILLED after its own reset");
    r.m.reset();
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::KILLED, 0, "an external /RST clears it");
}

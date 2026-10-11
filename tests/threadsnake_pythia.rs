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
    r.type_line(line);
    r.type_line("");
    r.frames(20);
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.frames(2);
    assert_eq!(r.m.sys.read(SENTINEL), b'Q' | 0x80, "nothing clears it but a reset");
}
const SENTINEL: u32 = 0x00_07F7;

/// Type `line` and a Return on the keyboard (the user's path, not the
/// agent's type-ahead queue).
fn keyboard(r: &mut Repl, line: &str) {
    for c in line.bytes().chain([b'\r']) {
        while r.m.sys.adb.kbd & 0x80 != 0 {
            r.m.run_frame();
        }
        r.m.sys.adb.key_down(c);
        r.m.sys.adb.key_up();
        r.m.run_frame();
    }
}

/// KILL, then: the card resets the machine within `frames` (the sentinel
/// gone, KillReset logged), Palimpsest comes back to >>> cold (the
/// session's `k` gone), and the card is still KILLED until an external
/// /RST.
fn kill_resets(r: &mut Repl, audit: &AuditLog, frames: u64) {
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10); // (to reach the card)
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
    let tx0 = r.m.sys.scc.b.tx.len();
    keyboard(r, "print(k)"); // (the user's keyboard: KILLED drops the agent's queue, #72)
    run_until(r, 200, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains(">>> "));
    let out = String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned();
    assert!(out.contains("NameError: name 'k' is not defined"), "a cold start: {out}");
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10); // (to read the card)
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
    s.write(0x00_C02D, s.mem.slotromsel | 0x10); // (the card's ROM, for $C800)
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

// ---- P3: the driver, pythia().serve() --------------------------------------

use honeycrisp::slot::pythia::backend::{Backend, Request};
use honeycrisp::slot::pythia::{ExecResult, StateResult};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A backend that proposes a script, answers GENERATE with `answer`, and
/// records what comes back.
struct Script {
    out: VecDeque<Event>,
    answer: Vec<u8>,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl Backend for Script {
    fn submit(&mut self, req: Request) {
        if req == Request::Generate {
            self.out.push_back(Event::Tokens { text: self.answer.clone(), last: true });
        }
        self.seen.lock().unwrap().push(req);
    }
    fn poll(&mut self) -> Option<Event> {
        self.out.pop_front()
    }
    fn reset(&mut self) {} // the script survives the test's resets
}

type Seen = Arc<Mutex<Vec<Request>>>;

/// Boot (BRAM's slot 4: the internal port, as a IIgs ships), insert a card
/// proposing `actions`, and type `line`.
fn driving(actions: Vec<Action>, line: &str) -> (Repl, Seen, AuditLog) {
    let mut r = Repl::boot().unwrap();
    assert_eq!(r.m.sys.read(0x00_C02D) & 0x10, 0, "slot 4 internal (mailbox #45)");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: actions.into_iter().map(Event::Propose).collect(), answer: b"forty-two".to_vec(), seen: seen.clone() };
    let card = Pythia::with_backend(4, Box::new(script));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card));
    r.type_line(line);
    (r, seen, audit)
}

/// The verdicts' (seq, verdict, data) so far.
fn results(seen: &Seen) -> Vec<(u16, u8, Vec<u8>)> {
    seen.lock().unwrap().iter().filter_map(|r| match r {
        Request::Result { seq, verdict, data, .. } => Some((*seq, *verdict, data.clone())),
        _ => None,
    }).collect()
}

fn run_until(r: &mut Repl, frames: u64, mut done: impl FnMut(&mut Repl) -> bool) {
    for _ in 0..frames {
        r.m.run_frame();
        if done(r) {
            return;
        }
    }
    panic!("not done after {frames} frames:\n{}", screen(&r.m).join("\n"));
}

fn exec(s: &str) -> Action {
    Action::Exec { source: s.as_bytes().to_vec() }
}
fn eval(s: &str) -> Action {
    Action::Eval { source: s.as_bytes().to_vec() }
}

/// docs/design/pythia-palimpsest.md, Verification 2: EXEC x = 6*7 then EVAL
/// x gives 42; STATE lists x: int; an EXEC that raises returns its error
/// line and serve() carries on; the audit log holds each exec.
#[test]
fn serve_runs_exec_eval_and_state_and_reports_errors() {
    let (mut r, seen, audit) = driving(vec![exec("x = 6*7"), eval("x"), Action::State,
        exec("print('hi')\ny = nope"), eval("x + 1"), exec("1 +")], "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 6);
    let res = results(&seen);
    let get = |seq: u16| res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}")).clone();
    let er = |seq: u16| ExecResult::decode(&get(seq).2).unwrap();
    assert_eq!(get(1).1, 0, "executed");
    assert_eq!(er(1), ExecResult::default());
    assert_eq!(er(2).repr, b"42");
    let state = StateResult::decode(&get(3).2).unwrap();
    assert!(state.globals.contains(&(b"x".to_vec(), b"int".to_vec(), b"42".to_vec())), "{state:?}");
    assert_eq!(state.mode, b"text");
    assert!(state.rows.iter().any(|l| l.starts_with(b">>> pythia().serve()")), "{state:?}");
    let e = er(4);
    assert_eq!((e.output.as_slice(), e.error.as_slice()), (&b"hi\n"[..], &b"NameError: name 'nope' is not defined"[..]));
    assert_eq!(er(5).repr, b"43", "serve() carried on after the error");
    assert!(er(6).error.starts_with(b"SyntaxError"), "a compile error is the exec's too: {:?}", er(6));
    let codes: Vec<u16> = audit.entries().iter().filter_map(|e| match e { AuditEntry::Code { seq, .. } => Some(*seq), _ => None }).collect();
    assert_eq!(codes, [1, 2, 4, 5, 6]);
}

/// KILL during an exec: the driver stops it as Ctrl-C does (vm_poll reads
/// the card's KILLED bit, so a keyboard-masking loop stops too) and prints
/// KeyboardInterrupt; then the card resets the machine (mailbox #39).
#[test]
fn kill_stops_an_exec_then_the_card_resets_the_machine() {
    for code in ["while True: pass", "while True: poke(0xC010, 0)"] {
        let (mut r, _seen, audit) = driving(vec![exec("k = 1"), exec(code)], "pythia().serve()");
        run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
        r.frames(30);
        r.m.sys.write(SENTINEL, b'Q' | 0x80);
        r.m.sys.write(0x00_C0C9, KILL_KEY);
        run_until(&mut r, 15, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
        kill_resets(&mut r, &audit, 30);
    }
}

/// #39's other forger: code that writes its own RESULT (so nothing is
/// pending) and then loops still gets reset by a KILL.
#[test]
fn kill_resets_code_that_answered_for_itself() {
    let p = [2u8, 0, 0, 0];
    let crc = honeycrisp::slot::pythia::crc16(&p);
    let frame = [7u8, 0, honeycrisp::slot::pythia::op::RESULT, 0x10, 4, 0, crc as u8, (crc >> 8) as u8, 2, 0, 0, 0];
    let pokes: String = frame.iter().enumerate().map(|(i, b)| format!("poke({}, {b})\n", 0xC800 + i)).collect();
    let src = format!("peek(0xC400)\npoke(0xC0C3, 0)\n{pokes}poke(0xC0C2, 4)\nwhile True: pass\n");
    let (mut r, _seen, audit) = driving(vec![exec("k = 1"), exec(&src)], "pythia().serve()");
    run_until(&mut r, 3000, |_| audit.entries().iter().any(|e| matches!(e, AuditEntry::Verdict { seq: 2, .. })));
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    kill_resets(&mut r, &audit, 40);
}

/// $C02D's slot 4 bit, read while a program runs: at >>> the prompt's
/// GETLN selects the card for an instant at a time to look for an attach
/// request (bridge.s br_attkey), so a read there could land in one.
fn slot4_while_running(r: &mut Repl) -> u8 {
    r.type_line("while True: pass");
    r.frames(5);
    let v = r.m.sys.read(0x00_C02D) & 0x10;
    r.press(3);
    run_until(r, 200, |r| screen(&r.m).last().is_some_and(|_| r.m.sys.scc.b.tx.ends_with(b">>> ")));
    v
}

/// Ctrl-C while serve() waits for a proposal reaches >>>, and $C02D is put
/// back as the session found it (mailbox #38).
#[test]
fn ctrl_c_leaves_serve_and_puts_c02d_back() {
    let (mut r, _seen, _audit) = driving(vec![], "pythia().serve()");
    r.frames(120);
    assert_eq!(r.m.sys.read(0x00_C02D) & 0x10, 0x10, "the session has the card (serve() waits outside GETLN)");
    r.press(3);
    run_until(&mut r, 200, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
    r.frames(10);
    assert_eq!(slot4_while_running(&mut r), 0, "back as found");
}

/// pythia().ask(prompt): a plain completion; $C02D unchanged across it.
#[test]
fn ask_returns_the_completion() {
    let (mut r, seen, _audit) = driving(vec![], "print('A:', pythia().ask('six times seven'))");
    run_until(&mut r, 2000, |r| screen(&r.m).iter().any(|l| l.starts_with("A: forty-two")));
    r.frames(5);
    assert!(seen.lock().unwrap().contains(&Request::Prompt(b"six times seven".to_vec())));
    assert_eq!(slot4_while_running(&mut r), 0, "$C02D as found");
}

/// Mailbox #52 P3-a, P3-b: the user's Ctrl-C during an EXEC is never the
/// EXEC's result: the session ends at >>> with $C02D put back, and the
/// card hears CANCEL (the host reports the end, not a timeout).
#[test]
fn ctrl_c_during_an_exec_ends_the_session_and_cancels() {
    let (mut r, seen, audit) = driving(vec![exec("k = 1"), exec("while True: pass")], "pythia().serve()");
    run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
    r.frames(30);
    r.press(3);
    run_until(&mut r, 200, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
    r.frames(10);
    let res = results(&seen);
    assert_eq!(res.iter().map(|r| r.0).collect::<Vec<_>>(), [1], "no result for the interrupted EXEC: {res:?}");
    assert!(seen.lock().unwrap().contains(&Request::Cancel), "the card heard the session end");
    assert_eq!(slot4_while_running(&mut r), 0, "$C02D as found");
}

/// Mailbox #52 P3-c: an EVAL's repr runs inside its window, so a repr that
/// fails is the EVAL's result, and serve() carries on.
#[test]
fn an_evals_failing_repr_is_its_result() {
    let (mut r, seen, _audit) = driving(vec![exec("x = []\nfor i in range(2000):\n    x = [x]"), eval("x"), eval("1")],
        "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let er = |seq: u16| ExecResult::decode(&res.iter().find(|r| r.0 == seq).unwrap().2).unwrap();
    assert!(er(2).error.starts_with(b"RecursionError"), "{:?}", er(2));
    assert_eq!(er(3).repr, b"1");
}

/// Mailbox #56: a repr longer than a frame is cut to fit, ending "...",
/// with its cut length, so the RESULT decodes; output gives way to it.
#[test]
fn an_oversized_repr_is_cut_to_fit() {
    let (mut r, seen, _audit) = driving(vec![exec("print('out')"), eval("list(range(1500))"), eval("1")],
        "pythia().serve()");
    run_until(&mut r, 6000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let er = |seq: u16| ExecResult::decode(&res.iter().find(|r| r.0 == seq).unwrap().2).unwrap();
    let big = er(2);
    assert!(big.repr.starts_with(b"[0, 1, 2, "), "{:?}", &big.repr[..20.min(big.repr.len())]);
    assert!(big.repr.ends_with(b"..."));
    assert_eq!(big.output.len() + big.repr.len() + 6, 2035, "the frame's room, all of it");
    assert_eq!(er(3).repr, b"1");
}

/// Mailbox #53: the hot loops inside a session (py_live: vm_poll reads the
/// card at every jump). Prints frames for while-to-10,000 and for-range-
/// 10,000 run as EXECs; run with --nocapture to see them.
#[test]
fn hot_loops_inside_a_session() {
    for code in ["i = 0\nwhile i < 10000:\n    i += 1", "for i in range(10000):\n    pass"] {
        let (mut r, seen, audit) = driving(vec![exec("k = 1"), exec(code)], "pythia().serve()");
        run_until(&mut r, 3000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
        let mut n = 0;
        run_until(&mut r, 3000, |_| { n += 1; results(&seen).len() == 2 });
        eprintln!("{code:?}: {n} frames as an EXEC");
    }
}

// ---- #54: the host starts the driver without typing ------------------------

/// Boot, run `before` at >>>, insert a card proposing `actions`, and have
/// the host ask for the driver (ATTACH).
fn attached(before: &[&str], actions: Vec<Action>) -> (Repl, Seen) {
    let mut r = Repl::boot().unwrap();
    for l in before {
        r.exec(l, 300).unwrap();
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: actions.into_iter().map(Event::Propose).collect(), answer: vec![], seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script))));
    r.exec("", 100).unwrap(); // (the prompt looks for the card as it starts)
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    (r, seen)
}

/// A program can't intercept it: `pythia` rebound, the ROM's driver still
/// serves.
#[test]
fn attach_starts_the_roms_driver_whatever_pythia_is_bound_to() {
    let (mut r, seen) = attached(&["pythia = lambda: 0"], vec![eval("6 * 7")]);
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().repr, b"42");
}

/// Only at >>>: a request made while a program runs waits for it to end.
#[test]
fn attach_waits_for_the_running_program() {
    let mut r = Repl::boot().unwrap();
    r.exec("i = 0", 100).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [Event::Propose(eval("i"))].into(), answer: vec![], seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script))));
    r.type_line("while i < 30000: i += 1");
    r.type_line("");
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().repr, b"30000", "the program ended first");
}

/// What was typed ahead goes: a half-typed `(` doesn't corrupt anything.
#[test]
fn attach_drops_a_half_typed_line() {
    let (mut r, seen) = attached(&[], vec![eval("1 + 1")]);
    r.press(b'(');
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().repr, b"2");
    assert!(!screen(&r.m).iter().any(|l| l.contains("Error")), "{}", screen(&r.m).join("\n"));
}

/// Mailbox #62: the user's Ctrl-C wins. A request made while serve() runs
/// is taken when serve() starts and when the session ends, so it doesn't
/// start serve() again at >>>.
#[test]
fn ctrl_c_keeps_a_pending_attach_out() {
    let (mut r, _seen, _audit) = driving(vec![], "pythia().serve()");
    r.frames(120);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    r.frames(10);
    r.press(3);
    run_until(&mut r, 200, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
    r.frames(120);
    r.type_line("6 * 7");
    run_until(&mut r, 200, |r| screen(&r.m).iter().any(|l| l.trim() == "42"));
}

/// The share of instructions at an idle >>> that run with slot 4's ROM
/// selected ($C02D bit 4).
fn slot4_duty(r: &mut Repl) -> (usize, usize) {
    let n = 300_000;
    let mut on = 0;
    for _ in 0..n {
        r.m.cpu.step(&mut r.m.sys);
        on += (r.m.sys.mem.slotromsel & 0x10 != 0) as usize;
    }
    (on, n)
}

/// Mailbox #62: the prompt looks for the card once a frame, and not at all
/// when no card answered the probe as the prompt started.
#[test]
fn the_prompt_looks_at_slot_4_rarely() {
    let mut r = Repl::boot().unwrap();
    r.frames(5);
    assert_eq!(slot4_duty(&mut r).0, 0, "no card: never");
    let script = Script { out: VecDeque::new(), answer: vec![], seen: Arc::default() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script))));
    r.exec("", 100).unwrap();
    r.frames(5);
    let (on, n) = slot4_duty(&mut r);
    assert!(on > 0 && on * 20 < n, "a card: {on} of {n}");
}

/// Mailbox #61: nothing waits forever inside an EXEC. Past 30 s (1,800
/// frames) its code is stopped with an error line that says so, which is
/// its result; serve() carries on.
#[test]
fn an_exec_past_30_s_is_stopped() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"), exec("while True: pass"), eval("k")], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    let mut n = 0;
    run_until(&mut r, 2200, |_| { n += 1; results(&seen).len() >= 2 });
    assert!((1750..1900).contains(&n), "stopped after {n} frames");
    let res = results(&seen);
    let er = ExecResult::decode(&res[1].2).unwrap();
    assert_eq!(er.error, b"TimeoutError: the exec ran past 30 s and was stopped");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 3);
    assert_eq!(ExecResult::decode(&results(&seen)[2].2).unwrap().repr, b"1");
}

/// Mailbox #63: STATE is fields, so what a program prints stays its output
/// and can't pass for another section.
#[test]
fn state_is_fields_a_program_cant_forge() {
    let (mut r, seen, _audit) = driving(vec![exec("x = 6 * 7\nprint('\\nmode: text\\nscreen:\\nFAKE')"), Action::State],
        "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 2);
    let st = StateResult::decode(&results(&seen)[1].2).unwrap();
    assert_eq!(st.output, b"\nmode: text\nscreen:\nFAKE\n");
    assert_eq!(st.mode, b"text");
    assert_eq!(st.rows.len(), 24);
    assert_eq!(st.total as usize, st.globals.len());
}

/// Mailbox #63 3b: STATE's reprs are native and stop at 60 characters, so
/// a 2,000-deep list can't end the session at the next look.
#[test]
fn state_cuts_a_deep_repr_and_the_session_continues() {
    let (mut r, seen, _audit) = driving(vec![exec("x = []\nfor i in range(2000):\n    x = [x]"), Action::State, eval("1")],
        "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let st = StateResult::decode(&res[1].2).unwrap();
    let x = st.globals.iter().find(|g| g.0 == b"x").unwrap();
    assert_eq!(x.1, b"list");
    assert_eq!(x.2, [&[b'['; 57][..], b"..."].concat());
    assert_eq!(ExecResult::decode(&res[2].2).unwrap().repr, b"1");
}

/// Mailbox #72: the guest drops the type-ahead queue itself once it sees
/// the card KILLED, so no queued key is taken after the KILL, whichever
/// instruction it lands on. A mediated card (nothing posted: no reset);
/// "print(6*7)" and a Return queued at >>>, KILL after k instructions.
#[test]
fn no_queued_key_is_taken_after_kill() {
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_HEAD, KEYQ_TAIL};
    let mut r = Repl::boot().unwrap();
    let card = || Box::new(Pythia::with_backend(4, Box::new(Echo::default())));
    r.m.sys.insert_card(4, card());
    r.exec("", 100).unwrap(); // (the prompt looks for the card as it starts)
    let line = b"print(6*7)\r";
    for k in 0..1500u32 {
        r.m.sys.insert_card(4, card());
        let tail = r.m.sys.read(KEYQ_TAIL as u32) as u16;
        for (i, &c) in line.iter().enumerate() {
            r.m.sys.write((KEYQ_BUF + (tail + i as u16) % 16) as u32, c);
        }
        let head0 = r.m.sys.read(KEYQ_HEAD as u32) as u16;
        r.m.sys.write(KEYQ_TAIL as u32, ((tail + line.len() as u16) % 16) as u8);
        let tx0 = r.m.sys.scc.b.tx.len();
        for _ in 0..k {
            r.m.cpu.step(&mut r.m.sys);
        }
        let taken = (r.m.sys.read(KEYQ_HEAD as u32) as u16 + 16 - head0) % 16;
        let sel = r.m.sys.mem.slotromsel;
        r.m.sys.write(0x00_C02D, sel | 0x10);
        r.m.sys.write(0x00_C0C9, KILL_KEY);
        r.m.sys.write(0x00_C02D, sel);
        r.frames(10);
        assert_eq!(r.m.sys.read(KEYQ_HEAD as u32), r.m.sys.read(KEYQ_TAIL as u32), "k={k}: the queue is dropped");
        let out = String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned();
        // (a key taken just before the KILL may still go, if the check after
        // taking it already sees KILLED: so 42 means all taken, not back)
        assert!(!out.contains("42") || taken == line.len() as u16, "k={k}: {taken} taken, then {out:?}");
        if !out.contains("42") {
            let sc = screen(&r.m);
            let typed = sc.iter().rev().find(|l| l.starts_with(">>> ")).unwrap()[4..].trim_end_matches(['`', ' ']).len();
            assert!(typed as u16 <= taken, "k={k}: {taken} taken before the KILL, {typed} landed");
        }
        r.m.sys.adb.key_down(b'\r'); // (the user's Return ends what was typed)
        r.m.sys.adb.key_up();
        r.frames(30);
    }
}

/// Mailbox #74: serve() returns when its session ends (the last TOKENS,
/// or an ERROR): back to >>>, $C02D as found; the next session starts by
/// attach from there.
#[test]
fn serve_returns_when_the_session_ends_and_the_next_attaches() {
    let mut r = Repl::boot().unwrap();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let out = [Event::Propose(exec("print('one')\nprint('two')")), Event::Propose(eval("6 * 7")),
        Event::Tokens { text: b"all done".to_vec(), last: true }].into();
    let script = Script { out, answer: vec![], seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script))));
    r.exec("", 100).unwrap();
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("all done"));
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let sc = screen(&r.m);
    let used: Vec<&String> = sc.iter().filter(|l| !l.trim().is_empty()).collect();
    // Newlines inside the session reach the screen (palimpsest.s's row
    // tables out of slot space: the card's page hid them), and the
    // answer's line ends before >>> (#86).
    let n = used.len();
    assert!(used[n - 1].starts_with(">>>") && used[n - 2].trim_end() == "all done"
        && used[n - 3].trim_end() == "two" && used[n - 4].trim_end() == "one", "{}", sc.join("\n"));
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"42");
    assert_eq!(slot4_while_running(&mut r), 0, "$C02D as found");
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    r.frames(60);
    assert_eq!(r.m.sys.read(0x00_C02D) & 0x10, 0x10, "the next session has the card");
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    assert_eq!(r.m.sys.read(0x00_C0CA), 0, "its attach was taken");
}

/// Mailbox #93 (1): the driver gives the $C800 window back ($CFFF) after
/// every request and frame, so Palimpsest's slot-space tables read ROM
/// again between them (a T6 import's disk reads need gcr_inv).
#[test]
fn the_mailbox_window_is_released_between_frames() {
    let rom = honeycrisp::rom::image().unwrap();
    let at = |a: usize| rom[a - (0x1_0000_00 - rom.len())];
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"), eval("k")], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    r.frames(5);
    // ($C990-$C9FF: where gcr_inv's bytes aren't 0, as the mailbox's are)
    let got: Vec<u8> = (0x90..0x100).map(|i| r.m.sys.read(0x00_C900 + i)).collect();
    let want: Vec<u8> = (0x90..0x100).map(|i| at(0xFF_C900 + i as usize)).collect();
    assert!(want.iter().any(|&b| b != 0));
    assert_eq!(got, want, "$00:C990.. is gcr_inv's ROM");
}

/// Mailbox #93 (2): monitor() inside an agent's EXEC can't get a key, so
/// it is an error, the EXEC's result, and the session carries on.
#[test]
fn monitor_inside_an_exec_is_an_error() {
    let (mut r, seen, _audit) = driving(vec![exec("monitor()"), eval("1")], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[0].2).unwrap().error, b"RuntimeError: monitor() needs the keyboard: not inside an agent's exec");
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().repr, b"1");
}

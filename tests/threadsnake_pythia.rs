//! Pythia and Palimpsest (docs/design/pythia-palimpsest.md, P2 and P3):
//! the card's EXEC/EVAL/STATE protocol against a booted Palimpsest.

use honeycrisp::cpu::Bus;
use honeycrisp::slot::pythia::backend::{Echo, Event};
use honeycrisp::slot::pythia::{status, Action, AuditEntry, AuditLog, Pythia, GLOBALS, KILL_KEY};
use honeycrisp::threadsnake::{screen, Repl};

/// A machine at >>> with a card proposing `actions`; `k = 1` set first.
fn rig(actions: Vec<Action>) -> (Repl, AuditLog) {
    let mut r = Repl::boot().unwrap();
    r.exec("k = 1", 100).unwrap();
    let echo = Echo::scripted(actions.into_iter().map(Event::Propose));
    let card = Pythia::with_backend(4, Box::new(echo));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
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
    let (mut r, audit) = rig(vec![Action::Exec { frame: GLOBALS, source: b"while True: poke(0xC010, 0)".to_vec() }]);
    run_typed(&mut r, "while True: poke(0xC010, 0)");
    assert!(audit.entries().iter().any(|e| matches!(e, AuditEntry::Code { kind: 7, .. })), "posted");
    kill_resets(&mut r, &audit, 30);
}

/// ... forging the old KILL_ACK (ce02f0b's, now gone) ...
#[test]
fn kill_resets_a_session_whose_code_forges_an_ack() {
    let (mut r, audit) = rig(vec![Action::Exec { frame: GLOBALS, source: b"x".to_vec() }]);
    run_typed(&mut r, "while True: poke(0xC010, 0); poke(0xC0C9, 0x5A)");
    kill_resets(&mut r, &audit, 30);
}

/// ... or nothing pending at all: an idle full-control session.
#[test]
fn kill_resets_an_idle_full_control_session() {
    let (mut r, audit) = rig(vec![Action::Eval { frame: GLOBALS, source: b"1".to_vec() }]);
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
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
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
    Action::Exec { frame: GLOBALS, source: s.as_bytes().to_vec() }
}
fn eval(s: &str) -> Action {
    Action::Eval { frame: GLOBALS, source: s.as_bytes().to_vec() }
}
fn drive(s: &str) -> Action {
    Action::Drive { source: s.as_bytes().to_vec() }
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

/// An EXEC's ExecResult is exactly its three fields, whatever was in
/// the heap before it: the run log of 2026-10-18 had most results come
/// back "(no result from the driver)" once a session's heap had been
/// used, because an EXEC with no repr never wrote its error field's
/// length and the result's last two bytes were left as the heap had them.
/// Torture collects at every allocation and poisons what it frees, so the
/// result's str is cut from freed (dirty) memory, as in a long session.
#[test]
fn an_execs_result_is_whole_after_the_heap_is_used() {
    let churn = "junk = [str(i) * 40 for i in range(30)]\njunk = None";
    let mut acts = vec![];
    for i in 0..3 {
        acts.push(exec(churn));
        acts.push(exec(&format!("print('hi {i}')")));
    }
    let n = acts.len();
    let (mut r, seen, _audit) = driving(acts, "pythia().serve()");
    r.torture();
    run_until(&mut r, 20_000, |_| results(&seen).len() >= n);
    for (seq, verdict, data) in results(&seen) {
        assert_eq!(verdict, 0, "executed");
        let want = if seq % 2 == 0 {
            ExecResult { output: format!("hi {}\n", seq / 2 - 1).into_bytes(), ..ExecResult::default() }
        } else {
            ExecResult::default()
        };
        assert_eq!(data, want.encode(), "seq {seq}: {data:02X?}");
    }
}

/// A proposal that fills the page (payload MAX_PAYLOAD: an EXEC of 2034
/// bytes) is read whole, header included. The 2026-10-18 run log: two runs
/// ended "no verdict from the driver" on such an EXEC, because py_wait's
/// 16-bit read of the payload's last byte also read $CFFF, released the
/// $C800 window, and the frame's seq and op were then read from the ROM
/// behind it: serve() dropped the proposal and waited on.
#[test]
fn a_proposal_that_fills_the_page_is_read_whole() {
    use honeycrisp::slot::pythia::MAX_PAYLOAD;
    let head = "print('whole')\n#";
    let src = format!("{head}{}", "x".repeat(MAX_PAYLOAD - 5 - head.len()));
    assert_eq!(exec(&src).encode().len(), MAX_PAYLOAD);
    let (mut r, seen, _audit) = driving(vec![exec(&src), eval("6*7")], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[0].2).unwrap().output, b"whole\n");
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().repr, b"42", "and serve() goes on");
}

/// T6b U2 (mailbox #3, Seam 3): an agent's EXEC that turns SHR on and
/// then raises leaves the picture up (the flip to text is the REPL's
/// top-level traceback print, never the raise), and STATE says so.
#[test]
fn an_exec_error_leaves_super_hires_up() {
    let (mut r, seen, _audit) = driving(vec![exec("import iigs; iigs.shr(); 1//0"), Action::State], "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 2);
    let res = results(&seen);
    let e = ExecResult::decode(&res[0].2).unwrap();
    assert!(e.error.starts_with(b"ZeroDivisionError"), "{e:?}");
    let state = StateResult::decode(&res[1].2).unwrap();
    assert_eq!(state.mode, b"super hi-res");
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80);
}

/// T6b U2 (mailbox #3, Seam 3): a KILL ends the session in text, whatever
/// the agent's EXEC left on the screen.
#[test]
fn kill_after_super_hires_comes_back_in_text() {
    let (mut r, seen, audit) = driving(vec![exec("import iigs; iigs.shr()"), exec("while True: pass")], "pythia().serve()");
    run_until(&mut r, 4000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap(), ExecResult::default());
    r.frames(60);
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80, "the EXEC's picture, the loop running");
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    run_until(&mut r, 15, |r| r.m.sys.video.newvideo & 0x80 == 0);
    kill_resets(&mut r, &audit, 30);
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0);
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

/// The PROMPTs' bytes, joined: a prompt longer than one frame comes in
/// several, and every backend joins them.
fn prompted(seen: &Seen) -> Vec<u8> {
    seen.lock().unwrap().iter().filter_map(|r| match r { Request::Prompt(p) => Some(p.clone()), _ => None }).flatten().collect()
}

/// Maddy, 2026-10-18: a 2561-byte launcher goal on a fresh Palimpsest
/// (debugger on). The host sent it as one PROMPT frame, over MAX_PAYLOAD:
/// the card refused it (TOO_LONG), the job started with no goal, and the
/// guest's driver read the ERROR first, printed "pythia: card error 4"
/// and stopped serving; the host then gave the attach up.
#[test]
fn a_launch_goal_longer_than_a_frame_is_served_whole() {
    let goal: String = (0..34).map(|i| format!("{i:02}. a window manager for an agentic cyberdeck \u{2014} draw, clip, stack\n"))
        .collect::<String>() + &".".repeat(2561 - 34 * 68);
    assert_eq!(goal.len(), 2561);
    let mut r = Repl::boot().unwrap();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [Event::Propose(Action::State)].into(), answer: vec![], seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)).with_debugger(true))).unwrap();
    r.exec("", 100).unwrap();
    let _w = honeycrisp::pythia_host::start_palimpsest(&mut r.m, 4, &goal);
    run_until(&mut r, 3000, |r| !results(&seen).is_empty() || screen(&r.m).iter().any(|l| l.contains("card error")));
    assert!(!screen(&r.m).iter().any(|l| l.contains("card error")), "{}", screen(&r.m).join("\n"));
    assert!(StateResult::decode(&results(&seen)[0].2).is_some(), "the driver served the first look");
    assert_eq!(prompted(&seen), goal.as_bytes());
}

/// The guest's own ask()/agent() send a long prompt whole too (py_send
/// cut it at one frame).
#[test]
fn ask_sends_a_prompt_longer_than_a_frame_whole() {
    let (mut r, seen, _audit) = driving(vec![], "print('A:', pythia().ask('ab' * 2500))");
    run_until(&mut r, 3000, |r| screen(&r.m).iter().any(|l| l.starts_with("A: forty-two")));
    assert_eq!(prompted(&seen), b"ab".repeat(2500));
}

/// A request the card refuses ends the guest's serve(): what it prints
/// names the refusal, not a bare "card error 4".
#[test]
fn a_card_error_is_named_on_the_guests_screen() {
    let (mut r, seen) = attached(&[], vec![eval("1")]);
    // A request whose length field is past MAX_PAYLOAD, before the
    // driver starts: its ERROR is the driver's first frame.
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    r.m.sys.read(0x00_C400);
    r.m.sys.write(0x00_C0C3, 0);
    for (i, b) in [1u8, 0, 1, 0x10, 0xF8, 0x07, 0, 0].iter().enumerate() {
        r.m.sys.write(0x00_C800 + i as u32, *b);
    }
    r.m.sys.write(0x00_C0C2, 1);
    r.m.sys.read(0x00_CFFF);
    run_until(&mut r, 3000, |r| screen(&r.m).iter().any(|l| l.contains("card error")));
    r.frames(30);
    let sc = screen(&r.m).join("\n");
    assert!(sc.contains("card error 4") && sc.contains("request too long"), "{sc}");
    let _ = seen;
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
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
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
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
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
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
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

/// Graphics C5b (reviewer #31): the 30 s limit counts frames by the
/// crossing test, so code that spends whole blanks in natives (blits, a
/// sort) is stopped when a plain loop is: within 1% (18 frames). The old
/// level test of $C019 ran 7-15% long there.
#[test]
fn an_exec_in_blit_heavy_code_is_stopped_on_time() {
    let mut stop = vec![];
    for code in ["while True: pass", "while True:\n    iigs.blit(0, 0, 20, 20, b)\n    x = sorted(range(200))"] {
        let setup = "import iigs\niigs.shr()\nb = bytearray(200)";
        let (mut r, seen, _audit) = driving(vec![exec(setup), exec(code)], "pythia().serve()");
        run_until(&mut r, 2000, |_| !results(&seen).is_empty());
        let mut n = 0;
        run_until(&mut r, 2400, |_| { n += 1; results(&seen).len() >= 2 });
        let er = ExecResult::decode(&results(&seen)[1].2).unwrap();
        assert_eq!(er.error, b"TimeoutError: the exec ran past 30 s and was stopped", "{code}");
        stop.push(n);
    }
    assert!((stop[1] as i64 - stop[0] as i64).abs() <= 18, "stopped after {stop:?} frames");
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
    r.m.sys.insert_card(4, card()).unwrap();
    r.exec("", 100).unwrap(); // (the prompt looks for the card as it starts)
    let line = b"print(6*7)\r";
    for k in 0..1500u32 {
        r.m.sys.remove_card(4);
        r.m.sys.insert_card(4, card()).unwrap();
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
            // (a KILL throws away a line holding the agent's keys, T5 U6d,
            // mailbox #30: then what landed is on the killed `>>> ` line,
            // the one above KeyboardInterrupt, not the fresh prompt)
            let sc = screen(&r.m);
            let killed = out.contains("KeyboardInterrupt");
            let end = if killed {
                sc.iter().rposition(|l| l.trim_end() == "KeyboardInterrupt").unwrap_or_else(|| panic!("k={k}: {sc:#?}"))
            } else {
                sc.len()
            };
            let at = sc[..end].iter().rposition(|l| l.starts_with(">>> ")).unwrap_or_else(|| panic!("k={k}: {sc:#?}"));
            let typed = sc[at][4..].trim_end_matches(['`', ' ']).len();
            assert!(typed as u16 <= taken, "k={k}: {taken} taken before the KILL, {typed} landed {out:?} {sc:#?}");
        }
    }
}

/// T5 U6d (mailbox #30): a KILL while the agent is mid-statement at the
/// prompt throws the statement away, as Ctrl-C does (KeyboardInterrupt,
/// a fresh >>>), so the user's next Return runs nothing of it: a line
/// half-typed at >>>, and a block whose `...` line is still empty.
#[test]
fn a_kill_mid_line_then_the_users_return_runs_nothing() {
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_TAIL};
    for keys in [&[&b"print(77"[..]][..], &[b"if 1:\r", b"    print(78)\r"]] {
        let mut r = Repl::boot().unwrap();
        r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Echo::default())))).unwrap();
        r.exec("", 100).unwrap();
        for part in keys {
            // (the queue holds 15: a part at a time)
            let tail = r.m.sys.read(KEYQ_TAIL as u32) as u16;
            for (i, &c) in part.iter().enumerate() {
                r.m.sys.write((KEYQ_BUF + (tail + i as u16) % 16) as u32, c);
            }
            r.m.sys.write(KEYQ_TAIL as u32, ((tail + part.len() as u16) % 16) as u8);
            r.frames(30); // (all of it typed)
        }
        let tx0 = r.m.sys.scc.b.tx.len();
        let sel = r.m.sys.mem.slotromsel;
        r.m.sys.write(0x00_C02D, sel | 0x10);
        r.m.sys.write(0x00_C0C9, KILL_KEY);
        r.m.sys.write(0x00_C02D, sel);
        r.frames(10);
        r.m.sys.adb.key_down(b'\r'); // the user's Return
        r.m.sys.adb.key_up();
        r.frames(30);
        let out = String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned();
        assert!(out.contains("KeyboardInterrupt"), "{out:?}");
        assert!(!out.contains("77") && !out.contains("78"), "the agent's statement ran: {out:?}");
        let tx1 = r.m.sys.scc.b.tx.len(); // (the REPL goes on, from the keyboard:
        for &c in b"print(6*7)\r" {      // queued keys go while KILLED)
            r.m.sys.adb.key_down(c);
            r.m.sys.adb.key_up();
            r.frames(2);
        }
        r.frames(30);
        let out = String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx1..]).into_owned();
        assert!(out.contains("42"), "{out:?}");
    }
}

/// T5 U6e (mailbox #34, #35): KEYIN's wait again through KSW after it
/// drops a KILLed queued key is Threadsnake's prompt hook's alone
/// (kq_rewait). Any other KSW hook that jsr's KEYIN (a DOS-style input
/// intercept) keeps KEYIN's own wait: its prologue runs once.
#[test]
fn a_foreign_ksw_hook_runs_once_when_a_killed_key_is_dropped() {
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_TAIL, SOURCE, ROM_BASE, ROM_SIZE};
    let syms = honeycrisp::asm::assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap().symbols;
    let keyin = (syms["keyin"] & 0xFFFF) as u16;
    let mut r = Repl::boot().unwrap();
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Echo::default())))).unwrap();
    r.type_line("monitor()");
    r.frames(30); // (at the monitor's `*`, KSW = KEYIN)
    // the hook at $0300: inc $0310; jsr KEYIN; rts
    let hook = [0xEE, 0x10, 0x03, 0x20, keyin as u8, (keyin >> 8) as u8, 0x60];
    for (i, b) in hook.iter().enumerate() {
        r.m.sys.write(0x0300 + i as u32, *b);
    }
    r.m.sys.write(0x0310, 0);
    r.m.sys.write(0x38, 0x00);
    r.m.sys.write(0x39, 0x03);
    r.press(b'A'); // (KEYIN, waiting under the old KSW, returns; the next read is the hook's)
    r.frames(10);
    assert_eq!(r.m.sys.read(0x0310), 1, "the hook waits");
    let sel = r.m.sys.mem.slotromsel;
    r.m.sys.write(0x00_C02D, sel | 0x10);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.m.sys.write(0x00_C02D, sel);
    let tail = r.m.sys.read(KEYQ_TAIL as u32) as u16;
    r.m.sys.write((KEYQ_BUF + tail % 16) as u32, b'B');
    r.m.sys.write(KEYQ_TAIL as u32, ((tail + 1) % 16) as u8);
    r.frames(10);
    assert_eq!(r.m.sys.read(0x0310), 1, "the dropped key re-entered the hook");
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
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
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

/// Mailbox #61, #65: serve() can't answer inside an EXEC, so input() there
/// is CPython's with no stdin: the prompt, then EOFError, which its code
/// may catch; the session carries on.
#[test]
fn input_inside_an_exec_is_eoferror() {
    let (mut r, seen, _audit) = driving(vec![
        exec("x = input('? ')"),
        exec("try:\n    input()\nexcept EOFError as e:\n    print('caught', e)"),
        eval("1"),
    ], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let first = ExecResult::decode(&res[0].2).unwrap();
    assert_eq!(first.error, b"EOFError: EOF when reading a line");
    assert_eq!(first.output, b"? ");
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().output, b"caught EOF when reading a line\n");
    assert_eq!(ExecResult::decode(&res[2].2).unwrap().repr, b"1");
}

/// Mailbox #65: a program waiting in input() can't be attached into; the
/// request waits for >>>, and its answer is still the program's.
#[test]
fn a_program_waiting_in_input_is_never_attached_into() {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [Event::Propose(eval("x"))].into(), answer: vec![], seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.type_line("x = input()");
    r.frames(30);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    r.frames(600); // (an attach at >>> answers within about 113)
    assert!(results(&seen).is_empty(), "attached while input() waits");
    let shown = honeycrisp::threadsnake::screen(&r.m);
    let bottom = shown.iter().rev().map(|l| l.trim_end().trim_end_matches('`')).find(|l| !l.is_empty()).unwrap();
    assert_eq!(bottom, ">>> x = input()", "input() still waiting, not back at >>>");
    r.type_line("mine");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().repr, b"'mine'");
}

// ---- a driven EXEC (docs/design/agent-live-keys.md) ------------------------

/// The agent's run: input() reads a line, where the same code in an EXEC
/// gets EOFError. Its output and result come back as an EXEC's do.
#[test]
fn a_driven_exec_reads_a_line_where_an_exec_gets_eoferror() {
    let (mut r, seen, audit) = driving(vec![exec("a = input()"), drive("b = input('? ')\nprint('got', b)"), eval("b")], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, b"EOFError: EOF when reading a line");
    r.frames(120);
    assert_eq!(results(&seen).len(), 1, "waiting for its line");
    r.type_line("mine");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let driven = ExecResult::decode(&res[1].2).unwrap();
    assert_eq!((driven.output.as_slice(), driven.error.as_slice()), (&b"? got mine\n"[..], &b""[..]));
    assert_eq!(ExecResult::decode(&res[2].2).unwrap().repr, b"'mine'");
    assert!(audit.entries().iter().any(|e| matches!(e, AuditEntry::Code { kind: 13, .. })), "audited as code");
}

/// It still can't take the machine.
#[test]
fn monitor_inside_a_driven_exec_is_still_an_error() {
    let (mut r, seen, _audit) = driving(vec![drive("monitor()"), eval("1")], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[0].2).unwrap().error, b"RuntimeError: monitor() needs the keyboard: not inside an agent's exec");
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().repr, b"1");
}

const KQHEAD: u32 = honeycrisp::rom::KEYQ_HEAD as u32;
const KQTAIL: u32 = honeycrisp::rom::KEYQ_TAIL as u32;

/// A key the program never read goes when it ends: it can't land in the
/// next program, or at >>>.
#[test]
fn a_key_a_driven_exec_left_unread_goes_when_it_ends() {
    let (mut r, seen, _audit) = driving(vec![drive("for i in range(4000):\n    pass"), eval("1")], "pythia().serve()");
    run_until(&mut r, 400, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 2);
    r.press(b'Q');
    assert_ne!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL), "still in the queue while it runs");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    assert_eq!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL));
}

/// A plain EXEC is as it was: its keys are nobody's to clear.
#[test]
fn a_key_after_a_plain_exec_stays() {
    let (mut r, seen, _audit) = driving(vec![exec("1"), eval("1")], "pythia().serve()");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    r.press(b'Q');
    r.frames(10);
    assert_ne!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL));
}

/// A pause and its resume are still the same driven program: it reads its
/// line, and what it leaves unread goes when it ends.
#[test]
fn a_key_left_unread_after_a_resume_goes_too() {
    let cont = Action::Steer { act: SteerAct::Continue, frame: 0, source: vec![] };
    let (mut r, seen, _) = pausing(vec![
        Event::Propose(drive("breakpoint()\nfor i in range(20000):\n    pass")),
        Event::Propose(cont),
        Event::Propose(eval("1")),
    ], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    run_until(&mut r, 2000, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 2);
    r.press(b'Q');
    assert_ne!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL), "still in the queue while it runs");
    run_until(&mut r, 3000, |_| results(&seen).len() >= 3);
    assert_eq!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL));
}

/// The user's hard stop of a driven program paused in a try: its finally gets
/// the grace it always had, and an input() there is EOFError, not a wait.
#[test]
fn input_in_a_let_go_finally_doesnt_wait_even_driven() {
    let (mut r, seen, _) = pausing(vec![Event::Propose(drive("try:\n    breakpoint()\nfinally:\n    x = input()"))], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(30);
    r.press(3);
    r.frames(180);
    let shown = honeycrisp::threadsnake::screen(&r.m);
    let bottom = shown.iter().rev().map(|l| l.trim_end().trim_end_matches('`').trim_end()).find(|l| !l.is_empty()).unwrap().to_string();
    assert_eq!(bottom, ">>>", "{shown:?}");
}

/// Only a Drive is driven: every other input() in a session is EOFError, whatever
/// driven program came before it, paused, resumed or unwound. (An EXEC at the
/// globals unwinds an open pause first, which restores the driven context.)
#[test]
fn after_a_driven_exec_every_other_input_is_eoferror() {
    let cont = || Action::Steer { act: SteerAct::Continue, frame: 0, source: vec![] };
    let eof = b"EOFError: EOF when reading a line";
    let ev = vec![
        drive("1 // 0"), exec("input()"),                  // its pause open, unwound by the EXEC
        drive("breakpoint()"), exec("input()"),            // the same, at a breakpoint
        drive("breakpoint()\nprint('tail')"),
        Action::Exec { frame: 0, source: b"input()".to_vec() }, // in its parked frame
        cont(), exec("input()"),                           // resumed to its end, then an EXEC
        eval("1"),
    ];
    let n = ev.len();
    let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= n);
    let res: Vec<ExecResult> = results(&seen).iter().map(|x| ExecResult::decode(&x.2).unwrap()).collect();
    for i in [1, 3, 5, 7] {
        assert_eq!(res[i].error, eof, "proposal {i}: {:?}", String::from_utf8_lossy(&res[i].error));
    }
    assert_eq!(res[8].repr, b"1");
}

// ---- waiting in input() stops as a loop does ------------------------------

/// A driven program waiting in input(), and its card. Waits for the wait.
fn waiting_in_input() -> (Repl, Seen, AuditLog) {
    let (mut r, seen, audit) = driving(vec![drive("x = input()"), eval("1")], "pythia().serve()");
    run_until(&mut r, 2000, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 2);
    r.frames(60);
    (r, seen, audit)
}

fn bottom(r: &Repl) -> String {
    let shown = honeycrisp::threadsnake::screen(&r.m);
    shown.iter().rev().map(|l| l.trim_end().trim_end_matches('`').trim_end()).find(|l| !l.is_empty()).unwrap().to_string()
}

const TIMEOUT: &[u8] = b"TimeoutError: the exec ran past 30 s and was stopped";

/// How run's stop works (rom::PY_TICKS), so stop reaches a program waiting there.
#[test]
fn the_stop_tap_reaches_a_program_waiting_in_input() {
    let (mut r, seen, _) = waiting_in_input();
    let t = honeycrisp::rom::PY_TICKS as usize;
    r.m.sys.mem.fast[t..t + 2].copy_from_slice(&(honeycrisp::rom::PY_LIMIT - 1).to_le_bytes());
    run_until(&mut r, 10, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
    run_until(&mut r, 600, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"1", "the session goes on");
}

/// Nobody holding it open: the clock still runs, so it can't wait forever.
#[test]
fn a_program_nobody_answers_times_out_in_input() {
    let (mut r, seen, _) = waiting_in_input();
    r.frames(1000);
    assert!(results(&seen).is_empty(), "too soon");
    run_until(&mut r, honeycrisp::rom::PY_LIMIT as u64, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
}

/// KILL: the KeyboardInterrupt its grace is for, then the card's reset.
#[test]
fn kill_stops_a_program_waiting_in_input_within_its_grace() {
    let (mut r, _seen, audit) = waiting_in_input();
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.frames(10); // well inside the quarter second
    assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("KeyboardInterrupt"), "{:?}", honeycrisp::threadsnake::screen(&r.m));
    kill_resets(&mut r, &audit, 60);
}

/// The user's Ctrl-C in the wait is what it is in a loop: hard, no result.
#[test]
fn ctrl_c_in_a_driven_input_is_a_hard_stop() {
    let (mut r, seen, _) = waiting_in_input();
    r.press(3);
    r.frames(120);
    assert_eq!(bottom(&r), ">>>");
    assert!(results(&seen).is_empty(), "no result for it (#52)");
}

/// And a finally after it gets the grace, not a second wait.
#[test]
fn ctrl_c_in_a_driven_input_doesnt_wait_again_in_a_finally() {
    let (mut r, _seen, _) = driving(vec![drive("try:\n    input()\nfinally:\n    input()")], "pythia().serve()");
    run_until(&mut r, 2000, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 2);
    r.frames(60);
    r.press(3);
    r.frames(120);
    assert_eq!(bottom(&r), ">>>");
}

/// No session: a card KILLed long ago has no say in the user's own program.
#[test]
fn a_killed_card_with_no_session_leaves_input_alone() {
    let mut r = Repl::boot().unwrap();
    let script = Script { out: Default::default(), answer: vec![], seen: Default::default() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.frames(5);
    // (the real keyboard: KEYIN drops a queued key once the card is KILLED)
    keyboard(&mut r, "x = input()");
    r.frames(120);
    keyboard(&mut r, "mine");
    r.frames(60);
    keyboard(&mut r, "print('got', x)");
    r.frames(60);
    assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("got mine"), "{:?}", honeycrisp::threadsnake::screen(&r.m));
}

// ---- the live taps (docs/design/agent-live-keys.md) ------------------------

use honeycrisp::slot::LiveStatus;

/// What the agent's side of a live program holds, shared with the test.
#[derive(Default)]
struct Live {
    on: bool,
    stop: bool,
    keys: VecDeque<u8>,
    status: Option<LiveStatus>,
    want_text: bool,
    text: Option<String>,
}
type LiveCtl = Arc<Mutex<Live>>;

struct LiveScript { script: Script, ctl: LiveCtl }

/// The same, with a guest's PAUSED notes heard.
struct LivePausing { inner: Pausing, ctl: LiveCtl }

impl Backend for LivePausing {
    fn submit(&mut self, req: Request) { self.inner.submit(req) }
    fn poll(&mut self) -> Option<Event> { self.inner.poll() }
    fn reset(&mut self) {}
    fn pause(&mut self, p: Option<&Pause>) { self.inner.pause(p) }
    fn wants_live(&self) -> bool { self.ctl.lock().unwrap().on }
    fn next_key(&mut self) -> Option<u8> { self.ctl.lock().unwrap().keys.pop_front() }
}

impl Backend for LiveScript {
    fn submit(&mut self, req: Request) { self.script.submit(req) }
    fn poll(&mut self) -> Option<Event> { self.script.poll() }
    fn reset(&mut self) {}
    fn wants_live(&self) -> bool { self.ctl.lock().unwrap().on }
    fn next_key(&mut self) -> Option<u8> { self.ctl.lock().unwrap().keys.pop_front() }
    fn live_status(&mut self, s: &LiveStatus) { self.ctl.lock().unwrap().status = Some(*s); }
    fn wants_stop(&self) -> bool { self.ctl.lock().unwrap().stop }
    fn code_stopped(&mut self, _running: bool) { self.ctl.lock().unwrap().stop = false; }
    fn wants_text(&self) -> bool { self.ctl.lock().unwrap().want_text }
    fn screen_text(&mut self, text: &str) {
        let mut c = self.ctl.lock().unwrap();
        c.text = Some(text.to_string());
        c.want_text = false;
    }
}

fn live(actions: Vec<Action>, on: bool, keys: &[u8]) -> (Repl, Seen, AuditLog, LiveCtl) {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let ctl: LiveCtl = Arc::new(Mutex::new(Live { on, keys: keys.iter().copied().collect(), ..Live::default() }));
    let script = Script { out: actions.into_iter().map(Event::Propose).collect(), answer: vec![], seen: seen.clone() };
    let card = Pythia::with_backend(4, Box::new(LiveScript { script, ctl: ctl.clone() }));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.type_line("pythia().serve()");
    (r, seen, audit, ctl)
}

fn driven(r: &mut Repl) {
    run_until(r, 2000, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 2);
}

#[test]
fn the_lease_keeps_a_driven_program_past_30_s_and_ending_it_starts_the_clock() {
    let (mut r, seen, _, ctl) = live(vec![drive("while True:\n    pass")], true, &[]);
    driven(&mut r);
    r.frames(2400);
    assert!(results(&seen).is_empty(), "held open past 30 s");
    ctl.lock().unwrap().on = false;
    r.frames(1000);
    assert!(results(&seen).is_empty(), "the clock starts from 0, not from where it was");
    run_until(&mut r, 1000, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
}

/// A stop gives up the lease first (a program held open would have its clock
/// put back), as `Env::stop_code` does.
#[test]
fn a_stop_ends_a_program_the_lease_held() {
    let (mut r, seen, _, ctl) = live(vec![drive("x = input()")], true, &[]);
    driven(&mut r);
    r.frames(60);
    {
        let mut c = ctl.lock().unwrap();
        (c.on, c.stop) = (false, true);
    }
    run_until(&mut r, 20, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
}

/// One at a time: more keys than the queue holds, to a program that doesn't
/// read them for a while, all arrive in order, and the queue never holds two.
#[test]
fn keys_arrive_one_at_a_time_and_in_order() {
    let line: Vec<u8> = (0..40).map(|i| b'a' + i % 26).chain([b'\r']).collect();
    let (mut r, seen, audit, ctl) = live(vec![drive("for i in range(3000):\n    pass\nx = input()"), eval("x")], true, &line);
    driven(&mut r);
    let mut most = 0;
    run_until(&mut r, 3000, |r| {
        most = most.max((r.m.sys.read(KQTAIL) as i32 - r.m.sys.read(KQHEAD) as i32).rem_euclid(16));
        results(&seen).len() >= 2
    });
    assert_eq!(most, 1);
    let want: String = line[..40].iter().map(|&k| k as char).collect();
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, format!("'{want}'").as_bytes());
    assert!(ctl.lock().unwrap().keys.is_empty());
    let keys: Vec<u8> = audit.entries().iter().filter_map(|e| match e { AuditEntry::Key { key } => Some(*key), _ => None }).collect();
    assert_eq!(keys, line, "each in the audit log");
}

/// The agent's way to stop is stop: a Ctrl-C in the queue would be the user's.
#[test]
fn a_ctrl_c_never_reaches_the_queue() {
    // (0x83 too: vm_poll and GETLN look at seven bits, or at KEYIN's high one)
    let (mut r, seen, _, _ctl) = live(vec![drive("x = input()"), eval("x")], true, &[3, b'o', 0x83, b'k', b'\r']);
    run_until(&mut r, 3000, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"'ok'");
}

/// A pause isn't the program's end: the key queued as it opens waits for the
/// resume. (The wait serving the pause emptied the queue: 'ello'.) Each length
/// of loop puts the pause at another moment in the keys' flow.
#[test]
fn a_key_queued_as_a_pause_opens_isnt_lost() {
    for n in [0, 20, 50, 100, 200, 500, 1000, 2000, 3000] {
        let src = format!("for i in range({n}):\n    pass\nbreakpoint()\nb = input()");
        let cont = Action::Steer { act: SteerAct::Continue, frame: 0, source: vec![] };
        let ctl: LiveCtl = Arc::new(Mutex::new(Live { on: true, keys: b"hello\r".iter().copied().collect(), ..Live::default() }));
        let mut r = Repl::boot().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let script = Script { out: [Event::Propose(drive(&src)), Event::Propose(cont), Event::Propose(eval("b"))].into(), answer: vec![], seen: seen.clone() };
        let pauses = Arc::new(Mutex::new(Vec::new()));
        let inner = Pausing { script, pauses };
        let card = Pythia::with_backend(4, Box::new(LivePausing { inner, ctl: ctl.clone() }));
        r.m.sys.insert_card(4, Box::new(card)).unwrap();
        r.type_line("pythia().serve()");
        run_until(&mut r, 4000, |_| results(&seen).len() >= 3);
        assert_eq!(ExecResult::decode(&results(&seen)[2].2).unwrap().repr, b"'hello'", "pause after {n}");
    }
}

/// A pause that's never resumed: its stale key still goes, and never reaches >>>.
#[test]
fn a_key_left_at_a_pause_goes_when_the_session_ends() {
    let (mut r, seen, _, ctl) = live(vec![drive("for i in range(300):\n    pass\nbreakpoint()")], true, b"QQQQQQQQQQQQQQQQQQQQQQQQQQQQQQ");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    ctl.lock().unwrap().keys.clear();
    r.frames(10);
    assert_ne!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL), "the queue held one at the pause");
    r.m.sys.adb.key_down(3); // the user's Ctrl-C at the pause: the session goes
    r.frames(4);
    r.m.sys.adb.key_up();
    r.frames(240);
    assert_eq!(r.m.sys.read(KQHEAD), r.m.sys.read(KQTAIL));
    assert_eq!(bottom(&r), ">>>");
}

fn undelivered(r: &mut Repl, ctl: &LiveCtl, when: &str) {
    let tail = r.m.sys.read(KQTAIL);
    r.frames(30);
    assert_eq!(r.m.sys.read(KQTAIL), tail, "{when}: the queue");
    assert_eq!(ctl.lock().unwrap().keys.len(), 1, "{when}: still the agent's");
}

/// Only in a driven program: never at >>>, in serve(), in a plain exec, during
/// a pause, or after a KILL.
#[test]
fn a_key_lands_only_in_a_running_driven_program() {
    // serve(), nothing proposed
    let (mut r, _, _, ctl) = live(vec![], true, b"Q");
    r.frames(120);
    undelivered(&mut r, &ctl, "in serve()");
    // a plain exec
    let (mut r, _, _, ctl) = live(vec![exec("while True:\n    pass")], true, b"Q");
    run_until(&mut r, 2000, |r| r.m.sys.read(honeycrisp::rom::PY_INEXEC) == 1);
    undelivered(&mut r, &ctl, "in an exec");
    // >>>, no session
    let mut r = Repl::boot().unwrap();
    let ctl: LiveCtl = Arc::new(Mutex::new(Live { on: true, keys: [b'Q'].into(), ..Live::default() }));
    let script = Script { out: Default::default(), answer: vec![], seen: Default::default() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(LiveScript { script, ctl: ctl.clone() })))).unwrap();
    undelivered(&mut r, &ctl, "at >>>");
    // a pause
    let (mut r, seen, _, ctl) = live(vec![drive("breakpoint()")], true, b"Q");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(10);
    undelivered(&mut r, &ctl, "at a pause");
    // after a KILL, its reset's grace included
    let (mut r, _, audit, ctl) = live(vec![drive("while True:\n    pass")], true, &[]);
    driven(&mut r);
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    ctl.lock().unwrap().keys.push_back(b'Q');
    r.frames(60); // (its reset comes in here, and clears the queue's pointers)
    assert_eq!(ctl.lock().unwrap().keys.len(), 1, "after a KILL: still the agent's");
    assert!(!audit.entries().iter().any(|e| matches!(e, AuditEntry::Key { .. })));
}

/// docs: libs/http/CARD.txt promises an agent can't type into getpass, which
/// reads the real keyboard only. Its loop, as written there: the agent's keys
/// never reach it, and the real keyboard still does.
#[test]
fn a_program_reading_the_keyboard_never_sees_an_agents_keys() {
    let getpass = "got = []\nwhile True:\n    k = peek(0xC000)\n    if k < 128:\n        continue\n    poke(0xC010, 0)\n    k = k & 127\n    if k == 13:\n        break\n    got.append(chr(k))\nx = ''.join(got)";
    let (mut r, seen, _, ctl) = live(vec![drive(getpass), eval("x")], true, b"hunter2\r");
    driven(&mut r);
    r.frames(300);
    assert!(results(&seen).is_empty(), "still waiting");
    assert_eq!(ctl.lock().unwrap().status.map(|s| s.key_unread), Some(true), "and its one queued key says so");
    assert_eq!(ctl.lock().unwrap().keys.len(), 7, "the rest held back");
    assert_eq!(r.m.sys.read(0x00_C000) & 0x80, 0, "nothing on the latch");
    for c in "me\r".bytes() {
        r.m.sys.adb.key_down(c);
        r.frames(4);
        r.m.sys.adb.key_up();
        r.frames(4);
    }
    run_until(&mut r, 600, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"'me'");
}

#[test]
fn the_status_says_what_a_driven_program_is_doing() {
    let (mut r, seen, _, ctl) = live(vec![drive("for i in range(500):\n    pass\nx = input()"), eval("1")], true, &[]);
    driven(&mut r);
    r.frames(2);
    assert_eq!(ctl.lock().unwrap().status, Some(LiveStatus { running: true, in_input: false, key_unread: false }));
    r.frames(200);
    assert_eq!(ctl.lock().unwrap().status, Some(LiveStatus { running: true, in_input: true, key_unread: false }));
    ctl.lock().unwrap().keys.extend(b"\r");
    run_until(&mut r, 600, |_| !results(&seen).is_empty());
    r.frames(2);
    assert_eq!(ctl.lock().unwrap().status.map(|s| s.running), Some(false));
}

/// An agent with no vision has only this.
#[test]
fn the_text_tap_reads_the_screen_while_a_program_runs() {
    let (mut r, _, _, ctl) = live(vec![drive("print('on the screen')\nwhile True:\n    pass")], true, &[]);
    driven(&mut r);
    r.frames(30);
    ctl.lock().unwrap().want_text = true;
    r.frames(2);
    let c = ctl.lock().unwrap();
    assert!(c.text.as_ref().unwrap().lines().any(|l| l.trim_end() == "on the screen"), "{:?}", c.text);
    assert!(!c.want_text);
}

// ---- iigs.key in a session -------------------------------------------------

/// Nothing can send an exec keys: as input(), not a 30 s wait.
#[test]
fn key_true_in_an_exec_is_eoferror() {
    let (mut r, seen, _audit) = driving(vec![exec("import iigs\niigs.key(True)"), eval("1")], "pythia().serve()");
    run_until(&mut r, 400, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, b"EOFError: EOF when reading a line");
}

/// A program the agent drives reads its keys with key(), as a game does.
#[test]
fn a_driven_program_reads_the_agents_keys_with_key() {
    let (mut r, seen, _, _ctl) = live(vec![drive("import iigs\nx = [iigs.key(True) for i in range(3)]"), eval("x")], true, b"abc");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"[97, 98, 99]");
}

/// And its wait is on the clock, as a loop's is.
#[test]
fn a_waiting_key_times_out_with_nobody_holding_it() {
    let (mut r, seen, _, _ctl) = live(vec![drive("import iigs\niigs.key(True)")], false, &[]);
    run_until(&mut r, 2200, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
}

/// A stop reaches it, by the same clock.
#[test]
fn a_stop_reaches_a_waiting_key() {
    let (mut r, seen, _, ctl) = live(vec![drive("import iigs\niigs.key(True)")], true, &[]);
    driven(&mut r);
    r.frames(60);
    {
        let mut c = ctl.lock().unwrap();
        (c.on, c.stop) = (false, true);
    }
    run_until(&mut r, 20, |_| !results(&seen).is_empty());
    assert_eq!(ExecResult::decode(&results(&seen)[0].2).unwrap().error, TIMEOUT);
}

/// The key parked for a paused program is that program's: code run in the
/// pause can't take it, and the resume finds it.
#[test]
fn code_in_a_pause_cant_take_a_key_parked_for_the_program() {
    let cont = Action::Steer { act: SteerAct::Continue, frame: 0, source: vec![] };
    let in_frame = Action::Eval { frame: 0, source: b"iigs.key()".to_vec() };
    let (mut r, seen, _) = pausing(vec![
        Event::Propose(drive("import iigs\nbreakpoint()\nx = iigs.key(True)")),
        Event::Propose(in_frame),
        Event::Propose(cont),
        Event::Propose(eval("x")),
    ], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.press(b'Q'); // parked: the queue's, the program's next
    run_until(&mut r, 3000, |_| results(&seen).len() >= 4);
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().repr, b"None", "code in the pause");
    assert_eq!(ExecResult::decode(&res[3].2).unwrap().repr, b"81", "the program, resumed");
}

/// KILL: a key taken after it goes nowhere (#77).
#[test]
fn a_key_after_a_kill_never_reaches_the_program() {
    let (mut r, _, audit, _ctl) = live(vec![drive("import iigs\nwhile True:\n    k = iigs.key()\n    if k:\n        poke(0x7F0, 1)")], true, &[]);
    driven(&mut r);
    r.frames(120); // (its import)
    let before = r.m.sys.read(0x00_07F0);
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    r.press(b'Q');
    r.frames(5);
    assert_eq!(r.m.sys.read(0x00_07F0), before, "the program never had it");
    kill_resets(&mut r, &audit, 60);
}

/// The manual says so: the agent's keys reach a program that captures events.
#[test]
fn a_driven_program_gets_the_agents_keys_through_events() {
    let src = "import iigs\niigs.events(True)\nx = []\nwhile len(x) < 3:\n    x += iigs.events()";
    let (mut r, seen, _, _ctl) = live(vec![drive(src), eval("x")], true, b"abc");
    run_until(&mut r, 2000, |_| results(&seen).len() >= 2);
    assert_eq!(ExecResult::decode(&results(&seen)[1].2).unwrap().repr, b"[('key', 97, 0), ('key', 98, 0), ('key', 99, 0)]");
}

// ---- P6a: a pause on the agent's uncaught error ---------------------------------

use honeycrisp::slot::pythia::{FramesResult, Pause, PauseFrame, SteerAct};

/// A backend as Script, keeping every PAUSED note the card hands it.
struct Pausing {
    script: Script,
    pauses: Arc<Mutex<Vec<Option<Pause>>>>,
}

impl Backend for Pausing {
    fn submit(&mut self, req: Request) { self.script.submit(req) }
    fn poll(&mut self) -> Option<Event> { self.script.poll() }
    fn pause(&mut self, p: Option<&Pause>) { self.pauses.lock().unwrap().push(p.cloned()); }
    fn reset(&mut self) {}
}

type Pauses = Arc<Mutex<Vec<Option<Pause>>>>;

/// As `driving`, keeping the PAUSED notes too.
fn pausing(events: Vec<Event>, line: &str) -> (Repl, Seen, Pauses) {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let pauses = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: events.into_iter().collect(), answer: b"forty-two".to_vec(), seen: seen.clone() };
    let card = Pythia::with_backend(4, Box::new(Pausing { script, pauses: pauses.clone() }));
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.type_line(line);
    (r, seen, pauses)
}

fn unwind() -> Action {
    Action::Steer { act: SteerAct::Unwind, frame: 0, source: vec![] }
}

const ZDIV: &[u8] = b"ZeroDivisionError: integer division or modulo by zero";

fn exec_at(frame: u16, s: &str) -> Action {
    Action::Exec { frame, source: s.as_bytes().to_vec() }
}
fn eval_at(frame: u16, s: &str) -> Action {
    Action::Eval { frame, source: s.as_bytes().to_vec() }
}

/// Verification 5 (a): an EXEC calling f(0), where f divides by its
/// argument, pauses: the host hears PAUSED before the EXEC's RESULT,
/// which says PAUSED with the output so far and the error's line; FRAMES
/// lists f (x = 0) and <module>; EVAL x in frame 0 gives 0, and an EXEC
/// there changes f's locals (FRAMES shows it); a name that isn't f's is
/// a global; frames past the last are refused; unwind closes the pause
/// and gets the ZeroDivisionError line; serve() carries on, and a frame
/// with no pause is refused.
#[test]
fn an_uncaught_error_in_an_exec_pauses_and_unwinds() {
    let ev = [exec("def f(x):\n    y = 'local'\n    return 1 // x\n"), exec("print('before')\nf(0)"),
        Action::Frames, eval_at(0, "x"), exec_at(0, "x = 5\ny = y + '!'\nz = 'global'"), eval_at(0, "(x, y, z)"),
        eval_at(1, "x"), eval_at(2, "1"), Action::Frames, unwind(), eval("6 * 7"), eval_at(0, "1"), eval("z")];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 9000, |_| results(&seen).len() >= 13);
    let res: Vec<(u16, u8, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
        _ => None,
    }).collect();
    let get = |seq: u16| res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}")).clone();
    let er = |seq: u16| ExecResult::decode(&get(seq).3).unwrap_or_else(|| panic!("{seq}: {:?}", get(seq)));
    let (_, verdict, value, _) = get(2);
    assert_eq!((verdict, value), (0, honeycrisp::slot::pythia::PAUSED), "the EXEC's RESULT says PAUSED");
    assert_eq!((er(2).output.as_slice(), er(2).error.as_slice()), (&b"before\n"[..], ZDIV));
    let p = pauses.lock().unwrap().clone();
    let opened = Pause { trigger: 0, frames: 2, line: 3, class: b"ZeroDivisionError".to_vec(),
        message: b"integer division or modulo by zero".to_vec(), function: b"f".to_vec() };
    assert_eq!(p, [Some(opened), None], "opened, then closed by the unwind");
    let fr = FramesResult::decode(&get(3).3).unwrap_or_else(|| panic!("FRAMES: {:?}", get(3)));
    assert_eq!(fr.class, b"ZeroDivisionError");
    assert_eq!((fr.trigger, fr.total), (0, 2));
    assert_eq!(fr.frames, [
        PauseFrame { function: b"f".to_vec(), line: 3, flags: 0, total: 2,
            locals: vec![(b"x".to_vec(), b"int".to_vec(), b"0".to_vec()), (b"y".to_vec(), b"str".to_vec(), b"'local'".to_vec())] },
        PauseFrame { function: b"<module>".to_vec(), line: 2, flags: 2, total: 0, locals: vec![] },
    ]);
    assert_eq!(er(4).repr, b"0", "EVAL x in frame 0");
    assert_eq!(er(5), ExecResult::default(), "an EXEC in frame 0");
    assert_eq!(er(6).repr, b"(5, 'local!', 'global')", "f's x and y changed; z a global");
    assert_eq!(er(7).error, b"NameError: name 'x' is not defined", "frame 1's names are <module>'s");
    assert_eq!((get(8).1, get(8).2), (1, 5), "no frame 2: NO_SUCH_FRAME");
    let fr = FramesResult::decode(&get(9).3).unwrap();
    assert_eq!(fr.frames[0].locals[0], (b"x".to_vec(), b"int".to_vec(), b"5".to_vec()), "FRAMES sees the change");
    let (_, verdict, value, _) = get(10);
    assert_eq!((verdict, value), (0, 0), "the unwind's RESULT: the EXEC's end");
    assert_eq!(er(10), ExecResult { output: vec![], repr: vec![], error: ZDIV.to_vec() }, "#30: no repr");
    assert_eq!(get(10).3.len(), 6 + ZDIV.len(), "#30: the three fields exactly");
    assert_eq!(er(11).repr, b"42", "serve() carried on");
    assert_eq!((get(12).1, get(12).2), (1, 4), "no pause: NO_PAUSE");
    assert_eq!(er(13).repr, b"'global'");
}

/// Ctrl-C at a pause lets it go (the user wins): the parked raise unwinds
/// to >>>, its line printed, and the host hears the pause close.
#[test]
fn ctrl_c_at_a_pause_unwinds_it() {
    let ev = [exec("def f(x):\n    try:\n        return 1 // x\n    finally:\n        print('finally ran')\n"), exec("f(0)")];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 2);
    r.frames(30);
    assert!(!screen(&r.m).iter().any(|l| l.contains("finally ran")), "nothing unwound yet");
    r.press(3);
    run_until(&mut r, 400, |r| screen(&r.m).iter().any(|l| l.contains("ZeroDivisionError")));
    let s = screen(&r.m).join("\n");
    assert!(s.contains("KeyboardInterrupt") && s.contains("finally ran"), "{s}");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None), "closed");
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    r.sync();
    assert_eq!(r.exec("print(6 * 7)", 200).unwrap().text, "42\n");
}

/// An error raised inside a try that catches it doesn't pause, nor one in
/// the agent's code while a pause is open (an EVAL, which leaves the
/// pause open: it's that code's result).
#[test]
fn caught_errors_and_errors_during_a_pause_dont_pause() {
    let ev = [exec("try:\n    1 // 0\nexcept ZeroDivisionError:\n    print('caught')"), exec("[][1]"), eval("{}['k']"), unwind()];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 6000, |_| results(&seen).len() >= 4);
    let res: Vec<(u16, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, value, data, .. } => Some((*seq, *value, data.clone())),
        _ => None,
    }).collect();
    assert_eq!(res[0].1, 0);
    assert_eq!(ExecResult::decode(&res[0].2).unwrap().output, b"caught\n");
    assert_eq!(res[1].1, 1, "the IndexError pauses");
    assert_eq!((res[2].1, ExecResult::decode(&res[2].2).unwrap().error), (0, b"KeyError: 'k'".to_vec()), "not during the pause");
    assert_eq!(ExecResult::decode(&res[3].2).unwrap().error, b"IndexError: list index out of range".to_vec());
    assert_eq!(pauses.lock().unwrap().iter().filter(|p| p.is_some()).count(), 1);
}

/// Verification 5: 1,000 suspended generators in a parked chain survive
/// collections made while it is parked (the pause's context is a root,
/// its frames down the chain): collected at every allocation meanwhile
/// (torture), they run on after.
#[test]
fn a_parked_chain_keeps_its_generators_through_collections() {
    let ev = [exec("def g(i):\n    while True:\n        yield i\n        i += 1\ndef f(n):\n    gens = [g(i) for i in range(n)]\n    for x in gens:\n        next(x)\n    return 1 // 0\n"),
        exec("f(1000)"),
        eval("len([str(k) * 3 for k in range(20)])"),
        eval_at(0, "sum(next(x) for x in gens)")];
    let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    let count = |r: &mut Repl| (0..4).map(|i| (r.m.sys.read(0x03A844 + i) as u32) << (8 * i)).sum::<u32>();
    run_until(&mut r, 20000, |_| results(&seen).len() >= 2);
    r.torture();
    let c0 = count(&mut r);
    run_until(&mut r, 60000, |_| results(&seen).len() >= 4);
    assert!(count(&mut r) > c0 + 20, "collections while it was parked");
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[2].2).unwrap().repr, b"20");
    let e = ExecResult::decode(&res[3].2).unwrap();
    assert_eq!(e.repr, b"500500", "each generator yields its i + 1: {e:?}");
}

/// Verification 5: the native stack is flat across 100 pause-and-steer
/// cycles (a pause restarts serve() on a fresh native stack; a steer's
/// run goes back to the VM's).
#[test]
fn a_hundred_pauses_and_unwinds_leave_the_native_stack_flat() {
    // The lowest native-mode S sampled at every frame's end, over n
    // pause-and-unwind cycles: one cycle's against a hundred's (#30).
    let lowest = |n: usize| {
        let mut ev = vec![exec("def f(x):\n    return 1 // x\n")];
        for _ in 0..n {
            ev.push(exec("f(0)"));
            ev.push(unwind());
        }
        ev.push(eval("6 * 7"));
        let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
        let mut low = 0xFFFFu16;
        for _ in 0..60000 {
            r.m.run_frame();
            if !r.m.cpu.e && r.m.cpu.s >= 0x0900 {
                low = low.min(r.m.cpu.s); // (Threadsnake's stack: not the bridge's 6502 page 1)
            }
            if results(&seen).len() >= 2 * n + 2 {
                break;
            }
        }
        let res = results(&seen);
        assert_eq!(ExecResult::decode(&res[2 * n + 1].2).unwrap().repr, b"42");
        assert_eq!(pauses.lock().unwrap().iter().filter(|p| p.is_some()).count(), n);
        low
    };
    let (one, hundred) = (lowest(1), lowest(100));
    assert!(hundred + 16 >= one, "lowest S: {one:04X} after one cycle, {hundred:04X} after a hundred");
}

/// Mailbox #28: Ctrl-C during a steer's run (a finally that loops) leaves
/// no parked context rooting a dead driver chain: after two such sessions
/// the heap's free space after a collection is what it was after one.
#[test]
fn ctrl_c_during_a_steers_run_leaves_nothing_parked() {
    let f = exec("def f(x):\n    try:\n        return 1 // x\n    finally:\n        while x == 0:\n            pass\n");
    let ev = [f, exec("f(0)"), unwind(), exec("f(0)"), unwind()];
    let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    let free = |r: &mut Repl| (0..4).map(|i| (r.m.sys.read(0x03A840 + i) as u32) << (8 * i)).sum::<u32>();
    let mut session = |r: &mut Repl, n: usize| {
        run_until(r, 6000, |_| results(&seen).len() >= n);
        r.frames(60); // the unwind's run: its finally loops
        r.press(3);
        run_until(r, 400, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
        r.sync();
        let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
        let (px, cells, size) = (img.symbols["px_old"], img.symbols["CX_CELLS"], img.symbols["CX_SIZE"]);
        let parked: Vec<u8> = (0..cells).chain(size..size + cells).map(|i| r.m.sys.read(px + i)).collect();
        assert!(parked.iter().all(|&b| b == 0), "nothing parked (px_old's and px_new's cells) at >>>: {parked:?}");
        r.load_program("").unwrap();
        r.exec("run()", 600).unwrap();
        free(r)
    };
    let f1 = session(&mut r, 2);
    r.type_line("pythia().serve()");
    let f2 = session(&mut r, 3);
    assert!(f2 + 256 >= f1, "free heap {f1} after one session, {f2} after two");
}

/// A pinned deviation (mailbox #28, docs/threadsnake-deviations.md): in
/// a frame paused inside a list comprehension, the comprehension's
/// variable (a hidden local, PEP 709's inlining) is neither listed by
/// FRAMES nor seen by an EVAL there; the function's own locals are.
#[test]
fn a_comprehensions_variable_is_hidden_in_a_paused_frame() {
    let ev = [exec("def f(xs):\n    n = len(xs)\n    return [10 // x for x in xs]\n"), exec("f([5, 0])"),
        Action::Frames, eval_at(0, "x"), eval_at(0, "n"), unwind()];
    let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 6000, |_| results(&seen).len() >= 6);
    let res = results(&seen);
    let fr = FramesResult::decode(&res[2].2).unwrap();
    let names: Vec<&[u8]> = fr.frames[0].locals.iter().map(|l| l.0.as_slice()).collect();
    assert_eq!(names, [&b"xs"[..], b"n"], "no x");
    assert_eq!(ExecResult::decode(&res[3].2).unwrap().error, b"NameError: name 'x' is not defined");
    assert_eq!(ExecResult::decode(&res[4].2).unwrap().repr, b"2");
}

/// U3: the user's Ctrl-C beats the agent's code: no except clause in an
/// EXEC catches it (its finally runs), and the session ends as before.
#[test]
fn an_execs_except_never_catches_the_users_ctrl_c() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"),
        exec("try:\n    while True:\n        pass\nexcept BaseException:\n    print('caught')\nfinally:\n    print('finally ran')")],
        "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(30);
    r.press(3);
    run_until(&mut r, 200, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
    let s = screen(&r.m).join("\n");
    assert!(s.contains("finally ran") && !s.contains("caught"), "{s}");
    assert_eq!(results(&seen).len(), 1, "no result for the interrupted EXEC");
    assert!(seen.lock().unwrap().contains(&Request::Cancel));
}

/// U3: an EXEC's TimeoutError is caught once (its handler runs); code
/// still running a second later is stopped for good, whatever it catches.
#[test]
fn a_caught_timeout_stops_the_exec_a_second_later() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"),
        exec("try:\n    while True:\n        pass\nexcept TimeoutError:\n    print('late')\nwhile True:\n    try:\n        while True:\n            pass\n    except BaseException:\n        pass"),
        eval("k")], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    let mut n = 0;
    run_until(&mut r, 2300, |_| { n += 1; results(&seen).len() >= 2 });
    assert!((1800..1960).contains(&n), "stopped after {n} frames");
    let er = ExecResult::decode(&results(&seen)[1].2).unwrap();
    assert_eq!((er.output.as_slice(), er.error.as_slice()), (&b"late\n"[..], &b"TimeoutError: the exec ran past 30 s and was stopped"[..]));
    run_until(&mut r, 2000, |_| results(&seen).len() >= 3);
    assert_eq!(ExecResult::decode(&results(&seen)[2].2).unwrap().repr, b"1");
}

/// Mailbox #28.3: a frame-mode EXEC stopped by its TimeoutError, or by
/// Ctrl-C, keeps the assignments it made (FRAME_OUT's cleanup runs):
/// FRAMES shows them, and so does the paused frame's finally.
#[test]
fn a_stopped_frame_exec_keeps_its_assignments() {
    let f = exec("def f(x):\n    try:\n        return 1 // x\n    finally:\n        print('x is', x)\n");
    let ev = [f, exec("f(0)"), exec_at(0, "x = 5\nwhile True:\n    pass"), Action::Frames, exec_at(0, "x = 7\nwhile True:\n    pass")];
    let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 6000, |_| results(&seen).len() >= 4);
    let res = results(&seen);
    assert!(ExecResult::decode(&res[2].2).unwrap().error.starts_with(b"TimeoutError"), "{:?}", res[2]);
    let fr = FramesResult::decode(&res[3].2).unwrap();
    assert_eq!(fr.frames[0].locals[0], (b"x".to_vec(), b"int".to_vec(), b"5".to_vec()), "after the TimeoutError");
    r.frames(60);
    r.press(3);
    run_until(&mut r, 400, |r| screen(&r.m).iter().any(|l| l.contains("ZeroDivisionError")));
    let s = screen(&r.m).join("\n");
    assert!(s.contains("x is 7"), "after Ctrl-C: {s}");
}

/// Mailbox #37: the user's Ctrl-C in the agent's code stays a hard stop
/// at every poll until >>>, so a finally that loops on (`continue`) can't
/// swallow it: >>> within a second, without KILL.
#[test]
fn the_users_ctrl_c_is_sticky_in_an_exec() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"),
        exec("while True:\n    try:\n        pass\n    finally:\n        continue")], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(30);
    r.press(3);
    run_until(&mut r, 60, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert_eq!(results(&seen).len(), 1, "no result for the interrupted EXEC");
}

/// Mailbox #65: in a session the user's Ctrl-C is hard wherever it lands,
/// not only in the agent's code: one pressed during a long native
/// operation can be taken after the code's PYDONE (or before the code
/// starts), in the driver's try around <py>(EXEC), and serve()'s except
/// must not make it the EXEC's result. The verifier's three, each
/// released, stepped k instructions, then Ctrl-C: >>>, with no RESULT for
/// the EXEC.
#[test]
fn the_users_ctrl_c_while_an_exec_is_served_is_hard() {
    let mut wrong = Vec::new();
    for (code, k) in [("x = 'ab' * 30000", 100_000u64), ("x = ','.join(['ab'] * 6000)", 1_400_000), ("x = {1<<6, 8+0}", 30_000)] {
        let (mut r, seen, audit) = driving(vec![exec("k = 1"), exec(code)], "pythia().serve()");
        run_until(&mut r, 3000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
        for _ in 0..k {
            r.m.cpu.step(&mut r.m.sys);
        }
        r.press(3);
        run_until(&mut r, 600, |r| r.m.sys.scc.b.tx.ends_with(b">>> ") || results(&seen).len() >= 2);
        r.frames(10);
        let late = results(&seen).into_iter().find(|q| q.0 == 2);
        if late.is_some() || !seen.lock().unwrap().contains(&Request::Cancel) {
            wrong.push(format!("{code} at {k}: {late:?}"));
        }
    }
    assert!(wrong.is_empty(), "a RESULT, not >>>: {wrong:#?}");
}

/// Mailbox #67 (docs/threadsnake-deviations.md): while a session runs,
/// Ctrl-C is a hard stop; outside one, KeyboardInterrupt is catchable.
/// (1) An agent EXEC whose last statement is a long native operation,
/// Ctrl-C during it: >>>, no RESULT, the card not busy. (2) A user
/// program's try around pythia().agent(): its finally runs, its except
/// doesn't, >>>, and the card isn't left busy (the next F6 isn't refused). (3) No session,
/// the debugger on: the except catches it.
#[test]
fn ctrl_c_in_a_session_is_hard_and_outside_one_catchable() {
    let (mut r, seen, audit) = driving(vec![exec("k = 1"), exec("x = sorted(range(20000))")], "pythia().serve()");
    run_until(&mut r, 3000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
    r.frames(4);
    r.press(3);
    run_until(&mut r, 120, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    r.frames(5);
    assert!(results(&seen).iter().all(|q| q.0 != 2), "no RESULT for the EXEC: {:?}", results(&seen));
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::BUSY, 0, "the card isn't busy");

    let (mut r, _seen, audit) = driving(vec![], "");
    r.load_program("try:\n    pythia().agent('wait')\nexcept KeyboardInterrupt:\n    print('caught')\nfinally:\n    print('fin')\n").unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    run_until(&mut r, 600, |r| r.m.sys.read(0x00_C02D) & 0x10 != 0);
    r.frames(10);
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("fin\nKeyboardInterrupt\n>>> ") && !tx.contains("caught"), "{tx:?}");
    r.frames(5);
    r.m.sys.write(0x00_C02D, r.m.sys.mem.slotromsel | 0x10);
    assert_eq!(r.m.sys.read(0x00_C0C0) & status::BUSY, 0, "not busy: the next F6 isn't refused");
    assert!(!audit.entries().iter().any(|e| matches!(e, AuditEntry::BusyRefused { .. })), "{:?}", audit.entries());

    let (mut r, _seen, pauses) = debugging(vec![]);
    run_program(&mut r, "try:\n    while True:\n        pass\nexcept KeyboardInterrupt:\n    print('caught')\n");
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with("caught\n>>> "));
    assert!(pauses.lock().unwrap().is_empty());
}

/// Mailbox #38: during the Ctrl-C grace (#37) the agent's finally is still
/// the agent's code: its run() is refused, so the user's Ctrl-C reaches
/// >>> and the program doesn't run.
#[test]
fn an_agents_finally_cant_run_the_program_after_ctrl_c() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"),
        exec("try:\n    while True:\n        pass\nfinally:\n    run()")], "pythia().serve()");
    r.load_program("print('PROGRAM' + ' RAN')\n").unwrap();
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(30);
    r.press(3);
    run_until(&mut r, 120, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    r.frames(30);
    assert!(!screen(&r.m).iter().any(|l| l.contains("PROGRAM RAN")), "{}", screen(&r.m).join("\n"));
}

/// Mailbox #46, Gate 1: agent code can't reach the driver. Every <py>
/// call while py_agent_code holds is a RuntimeError, so ask(), agent()
/// and serve() from an EXEC fail at once: no model request reaches the
/// card, and the session goes on.
#[test]
fn agent_code_cant_call_the_driver() {
    let tried = |call: &str| exec(&format!("try:\n    {call}\nexcept RuntimeError as e:\n    print(e)"));
    let (mut r, seen, _audit) = driving(vec![tried("pythia().ask('x')"), tried("pythia().agent('g')"),
        tried("pythia().serve()"), eval("6 * 7")], "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 4);
    let res = results(&seen);
    for i in 0..3 {
        let e = ExecResult::decode(&res[i].2).unwrap();
        assert_eq!((res[i].1, e.output.as_slice()), (0, &b"pythia() drives the session: not inside an agent's exec\n"[..]), "{i}: {e:?}");
    }
    assert_eq!(ExecResult::decode(&res[3].2).unwrap().repr, b"42", "the session went on");
    let reqs = seen.lock().unwrap().clone();
    assert!(!reqs.iter().any(|q| matches!(q, Request::Prompt(_) | Request::Generate | Request::Agent)), "{reqs:?}");
}

fn cont() -> Action {
    Action::Steer { act: SteerAct::Continue, frame: 0, source: vec![] }
}

/// P6b (c): breakpoint() in code an EXEC calls pauses there (trigger 2,
/// no exception): PAUSED, then the EXEC's RESULT says PAUSED; FRAMES
/// shows the caller's locals; unwind isn't offered, continue is:
/// breakpoint() returns None and the EXEC runs to its end, which is the
/// STEER's result; serve() carries on. While paused, breakpoint() does
/// nothing; continue at an error's pause isn't offered.
#[test]
fn a_breakpoint_in_an_exec_pauses_and_continue_resumes_it() {
    let ev = [exec("def g():\n    x = 41\n    breakpoint()\n    return x + 1\n"), exec("print('before')\nprint(g())"),
        Action::Frames, unwind(), eval_at(0, "breakpoint() or x"), exec_at(0, "x = 99"), cont(), eval("6 * 7"),
        exec("def h(y):\n    return 1 // y\n"), exec("h(0)"), cont(), unwind()];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 9000, |_| results(&seen).len() >= 12);
    let res: Vec<(u16, u8, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
        _ => None,
    }).collect();
    let get = |seq: u16| res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}")).clone();
    let er = |seq: u16| ExecResult::decode(&get(seq).3).unwrap_or_else(|| panic!("{seq}: {:?}", get(seq)));
    assert_eq!((get(2).1, get(2).2), (0, honeycrisp::slot::pythia::PAUSED));
    assert_eq!((er(2).output.as_slice(), er(2).error.as_slice()), (&b"before\n"[..], &b""[..]));
    let p = pauses.lock().unwrap().clone();
    assert_eq!(p[0], Some(Pause { trigger: 2, frames: 2, line: 3, class: vec![], message: vec![], function: b"g".to_vec() }));
    let fr = FramesResult::decode(&get(3).3).unwrap_or_else(|| panic!("FRAMES: {:?}", get(3)));
    assert_eq!((fr.trigger, fr.total, fr.class.as_slice()), (2, 2, &b""[..]));
    assert_eq!(fr.frames[0].locals, vec![(b"x".to_vec(), b"int".to_vec(), b"41".to_vec())]);
    assert_eq!((get(4).1, get(4).2), (1, 6), "unwind: NOT_OFFERED at a breakpoint");
    assert_eq!(er(5).repr, b"41", "breakpoint() while paused: nothing");
    assert_eq!((get(7).1, get(7).2), (0, 0), "continue: the EXEC's end");
    assert_eq!(er(7).output, b"100\n", "x changed in frame 0, then g returned");
    assert_eq!(er(8).repr, b"42", "serve() carried on");
    assert_eq!((get(10).1, get(10).2), (0, honeycrisp::slot::pythia::PAUSED), "h(0) pauses");
    assert_eq!((get(11).1, get(11).2), (1, 6), "continue: NOT_OFFERED at an error");
    assert_eq!(er(12).error, ZDIV);
}

/// Mailbox #44.1: continue into code that reaches breakpoint() again
/// (a loop at the EXEC's top level, a comprehension, a sort's key) pauses
/// again: the STEER's RESULT says PAUSED, with the output so far as its
/// ExecResult; the next continue ends the EXEC, every breakpoint() gave
/// None, and the session goes on.
#[test]
fn continue_into_a_second_breakpoint_pauses_again() {
    for (code, want) in [("r = []\nfor i in range(2):\n    print(i)\n    r.append(breakpoint())", "[None, None]"),
        ("r = [breakpoint() for i in range(2)]", "[None, None]"),
        ("r = sorted([2, 1], key=lambda x: (breakpoint(), x)[1])", "[1, 2]")] {
        let ev = [exec(code), cont(), cont(), eval("r"), eval("6 * 7")];
        let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
        run_until(&mut r, 6000, |_| results(&seen).len() >= 5);
        let res: Vec<(u16, u8, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
            Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
            _ => None,
        }).collect();
        let er = |i: usize| ExecResult::decode(&res[i].3).unwrap_or_else(|| panic!("{code}: {i}: {:?}", res[i]));
        assert_eq!((res[0].1, res[0].2), (0, honeycrisp::slot::pythia::PAUSED), "{code}");
        assert_eq!((res[1].1, res[1].2), (0, honeycrisp::slot::pythia::PAUSED), "{code}: continue, then paused again");
        assert_eq!(er(1).error, b"", "{code}: a breakpoint's pause has no error");
        if code.contains("print") {
            assert_eq!((er(0).output.as_slice(), er(1).output.as_slice()), (&b"0\n"[..], &b"1\n"[..]), "{code}");
        }
        assert_eq!((res[2].1, res[2].2, er(2)), (0, 0, ExecResult::default()), "{code}: continue to the end");
        assert_eq!(er(3).repr, want.as_bytes(), "{code}");
        assert_eq!(er(4).repr, b"42", "{code}: the session went on");
        let p = pauses.lock().unwrap().clone();
        assert_eq!(p.iter().map(|p| p.as_ref().map(|p| p.trigger)).collect::<Vec<_>>(), [Some(2), None, Some(2), None], "{code}");
    }
}

/// Mailbox #50.3: the same outside a session, the debugger on: a program's
/// loop reaches breakpoint() twice; F6's continue runs it on, it pauses
/// again, and a second F6's continue finishes it with both Nones.
#[test]
fn a_programs_second_breakpoint_pauses_again() {
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(cont()), Event::Propose(cont())]);
    run_program(&mut r, "r = []\nfor i in range(2):\n    r.append(breakpoint())\nprint(r)\n");
    assert_eq!(pauses.lock().unwrap().len(), 1);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |_| pauses.lock().unwrap().len() >= 3);
    r.frames(30);
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert_eq!(tx.matches("Paused: breakpoint() in <module>, line 3").count(), 2, "{tx:?}");
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("[None, None]\n>>> "), "{tx:?}");
    assert_eq!(results(&seen).len(), 2);
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
}

/// P6b (c), #16: Ctrl-C at a breakpoint() pause raises KeyboardInterrupt
/// from the call: the frame's finally runs, then >>>.
#[test]
fn ctrl_c_at_a_breakpoint_raises_keyboardinterrupt_from_it() {
    let ev = [exec("def g():\n    try:\n        breakpoint()\n        print('went on')\n    finally:\n        print('finally ran')\n"), exec("g()")];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 4000, |_| results(&seen).len() >= 2);
    r.frames(30);
    r.press(3);
    run_until(&mut r, 400, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("finally ran\nKeyboardInterrupt\n>>> ") && !tx.contains("went on"), "{tx:?}");
    assert_eq!(tx.matches("KeyboardInterrupt").count(), 1, "printed once, after the finally (#44.2): {tx:?}");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None), "closed");
}

/// Mailbox #43, #50.2: a pause of an agent's code let go by the user's
/// Ctrl-C stops that code HARD, as the user's Ctrl-C in an EXEC does (#37):
/// the breakpoint's KeyboardInterrupt passes an except clause, and the
/// quiet unwind of an error's pause can't be swallowed by a finally that
/// loops on. >>> within half a second, both ways.
#[test]
fn ctrl_c_at_an_agents_pause_stops_its_code_hard() {
    for code in ["try:\n    breakpoint()\nexcept KeyboardInterrupt:\n    pass\nwhile True:\n    pass",
        "def f():\n    while True:\n        try:\n            1 // 0\n        finally:\n            continue\nf()"] {
        let (mut r, seen, pauses) = pausing(vec![Event::Propose(exec(code))], "pythia().serve()");
        run_until(&mut r, 4000, |_| results(&seen).len() >= 1);
        assert_eq!(results(&seen)[0].1, 0);
        assert!(pauses.lock().unwrap()[0].is_some(), "{code}: paused");
        r.frames(10);
        r.press(3);
        run_until(&mut r, 30, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
        assert_eq!(pauses.lock().unwrap().last(), Some(&None), "{code}: closed");
    }
}

/// Mailbox #55.1: leaving an EXEC's code demotes only a hard TimeoutError.
/// Any other hard stop (here the next error made hard through ex_mkf, as
/// vm_poll makes its, while py_inexec is 1 and py_stop 0) stays hard: no
/// except catches it, serve()'s neither, no RESULT goes out, its line
/// prints at >>>.
#[test]
fn a_hard_stop_leaving_an_exec_is_never_demoted() {
    let (mut r, seen, _audit) = driving(vec![exec("k = 1"),
        exec("while True:\n    try:\n        [][0]\n    except IndexError:\n        pass")], "pythia().serve()");
    run_until(&mut r, 2000, |_| !results(&seen).is_empty());
    r.frames(30);
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let flags = img.symbols["EXF_HARD"] | img.symbols["EXF_NOPAUSE"];
    r.m.sys.write(img.symbols["ex_mkf"], flags as u8);
    run_until(&mut r, 60, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("IndexError: list index out of range\n>>> "), "{tx:?}");
    assert_eq!(results(&seen).len(), 1, "no RESULT for it");
}

/// Mailbox #43: the same when the session ends with the pause open (its
/// last TOKENS: the driver's done() lets it go): the agent's finally that
/// loops on is stopped within half a second, and the session ends.
#[test]
fn a_session_ending_at_an_agents_pause_stops_its_code_hard() {
    let f = "def f():\n    while True:\n        try:\n            1 // 0\n        finally:\n            continue\n";
    let (mut r, seen, pauses) = pausing(vec![Event::Propose(exec(f)), Event::Propose(exec("f()")),
        Event::Tokens { text: b"bye".to_vec(), last: true }], "pythia().serve()");
    run_until(&mut r, 4000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("bye"));
    run_until(&mut r, 40, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let paused = seen.lock().unwrap().iter().any(|q| matches!(q, Request::Result { seq: 2, value, .. } if *value == honeycrisp::slot::pythia::PAUSED));
    assert!(paused, "f() paused");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None), "closed");
    r.sync();
    assert_eq!(r.exec("print(6 * 7)", 200).unwrap().text, "42\n");
}

/// Mailbox #50.2: a user's own program paused outside a session keeps an
/// ordinary KeyboardInterrupt at Ctrl-C (R2 is the user against the agent):
/// its except clause catches it, and the program goes on.
#[test]
fn ctrl_c_at_a_programs_breakpoint_is_catchable() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    run_program(&mut r, "try:\n    breakpoint()\nexcept KeyboardInterrupt:\n    print('caught')\nprint('on')\n");
    assert_eq!(pauses.lock().unwrap().len(), 1);
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("let it go)\ncaught\non\n>>> "), "{tx:?}");
}

/// P6b (c): without Pythia attached, breakpoint() does nothing (a pinned
/// deviation: CPython's starts pdb).
#[test]
fn breakpoint_without_pythia_does_nothing() {
    let mut r = Repl::boot().unwrap();
    assert_eq!(r.exec("breakpoint(); print(1)", 200).unwrap().text, "1\n");
}

fn catch(names: &str) -> Action {
    Action::Catch { names: names.as_bytes().to_vec() }
}

/// P6b (c): a CATCH filter pauses at the raise of a matching class (or a
/// subclass) even when a handler would catch it (trigger 3); unwind hands
/// it to that handler. Once per exception object (a re-raise of it
/// doesn't fire); an empty filter clears it; an unknown name is refused.
#[test]
fn a_catch_filter_pauses_at_the_raise_and_unwind_hands_it_on() {
    let f = exec("def f(x):\n    try:\n        return 1 // x\n    except ZeroDivisionError:\n        return 'handled'\n");
    let again = exec("try:\n    1 // 0\nexcept ZeroDivisionError as e:\n    err = e\ntry:\n    raise err\nexcept ZeroDivisionError:\n    print('again')");
    let ev = [f, catch("ZeroDivisionError"), exec("print(f(0))"), Action::Frames, unwind(), catch("Nope"),
        catch(""), exec("print(f(0))"), catch("KeyError ArithmeticError"), again, unwind()];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 9000, |_| results(&seen).len() >= 11);
    let res: Vec<(u16, u8, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
        _ => None,
    }).collect();
    let get = |seq: u16| res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}")).clone();
    let er = |seq: u16| ExecResult::decode(&get(seq).3).unwrap_or_else(|| panic!("{seq}: {:?}", get(seq)));
    assert_eq!((get(2).1, get(2).2), (0, 0), "CATCH set");
    assert_eq!((get(3).1, get(3).2), (0, honeycrisp::slot::pythia::PAUSED), "paused at the raise");
    let p = pauses.lock().unwrap().clone();
    assert_eq!(p[0], Some(Pause { trigger: 3, frames: 2, line: 3, class: b"ZeroDivisionError".to_vec(),
        message: b"integer division or modulo by zero".to_vec(), function: b"f".to_vec() }));
    let fr = FramesResult::decode(&get(4).3).unwrap();
    assert_eq!((fr.trigger, fr.total), (3, 2));
    assert_eq!((get(5).1, get(5).2), (0, 0));
    assert_eq!(er(5).output, b"handled\n", "unwind: the handler caught it");
    assert_eq!((get(6).1, get(6).2), (1, 7), "an unknown class: refused");
    assert_eq!((get(7).1, get(7).2), (0, 0), "cleared");
    assert_eq!((get(8).1, get(8).2, er(8).output.as_slice()), (0, 0, &b"handled\n"[..]), "no pause once cleared");
    assert_eq!((get(10).1, get(10).2), (0, honeycrisp::slot::pythia::PAUSED), "ArithmeticError's subclass pauses");
    assert_eq!(er(11).output, b"again\n", "the re-raise of the same object didn't pause");
    assert_eq!(pauses.lock().unwrap().iter().filter(|p| p.is_some()).count(), 2);
}

/// U15: an exception of a class of its own pauses a CATCH filter naming a
/// builtin class it derives from (not one it doesn't), the pause names its
/// own class, FRAMES counts its frames, and unwind hands it to the handler.
#[test]
fn a_catch_filter_pauses_for_a_class_of_its_own() {
    let f = exec("class E(ValueError):\n    pass\ndef f(x):\n    try:\n        raise E('bad', x)\n    except E as e:\n        return e.args\n");
    let ev = [f, catch("ArithmeticError"), exec("print(f(1))"), catch("ValueError"), exec("print(f(2))"), Action::Frames, unwind()];
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 9000, |_| results(&seen).len() >= 7);
    let res: Vec<(u16, u8, u8, Vec<u8>)> = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
        _ => None,
    }).collect();
    let get = |seq: u16| res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}")).clone();
    let er = |seq: u16| ExecResult::decode(&get(seq).3).unwrap_or_else(|| panic!("{seq}: {:?}", get(seq)));
    assert_eq!((get(3).1, get(3).2, er(3).output.as_slice()), (0, 0, &b"('bad', 1)\n"[..]), "not under ArithmeticError: no pause");
    assert_eq!((get(5).1, get(5).2), (0, honeycrisp::slot::pythia::PAUSED), "under ValueError: paused at the raise");
    let p = pauses.lock().unwrap().clone();
    assert_eq!(p[0], Some(Pause { trigger: 3, frames: 2, line: 5, class: b"E".to_vec(),
        message: b"('bad', 2)".to_vec(), function: b"f".to_vec() }));
    let fr = FramesResult::decode(&get(6).3).unwrap();
    assert_eq!((fr.trigger, fr.total), (3, 2));
    assert_eq!((get(7).1, get(7).2, er(7).output.as_slice()), (0, 0, &b"('bad', 2)\n"[..]), "unwind: the handler caught it");
}

/// Boot with a debugging card (DEBUG b0, `--agent-debug`) proposing
/// `events` when attached; nothing attached yet.
fn debugging(events: Vec<Event>) -> (Repl, Seen, Pauses) {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let pauses = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: events.into_iter().collect(), answer: vec![], seen: seen.clone() };
    let card = Pythia::with_backend(4, Box::new(Pausing { script, pauses: pauses.clone() })).with_debugger(true);
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.exec("", 100).unwrap();
    (r, seen, pauses)
}

const FIN_ZDIV: &str = "def f(x):\n    try:\n        return 1 // x\n    finally:\n        print('fin')\nf(0)\n";

fn run_program(r: &mut Repl, src: &str) {
    r.load_program(src).unwrap();
    for c in b"run()\r" {
        r.press(*c);
    }
    r.frames(60);
}

/// P6b (b), #41: with the debugger on and no session, a program's uncaught
/// error pauses: the host hears PAUSED (trigger 1), the screen says so,
/// and the guest waits (not at >>>), nothing unwound. Ctrl-C lets it go:
/// the finally runs once, the error's line prints, >>>, and the pause
/// closes. With the debugger off, the error just prints.
#[test]
fn an_uncaught_error_pauses_for_the_debugger_and_ctrl_c_lets_it_go() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    run_program(&mut r, FIN_ZDIV);
    let s = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(s.ends_with("Paused: ZeroDivisionError: integer division or modulo by zero in f, line 3 (F6: Pythia, Ctrl-C: let it go)\n"), "{s:?}");
    assert!(!s.contains("fin"), "{s:?}");
    assert_eq!(pauses.lock().unwrap().clone(), [Some(Pause { trigger: 1, frames: 2, line: 3,
        class: b"ZeroDivisionError".to_vec(), message: b"integer division or modulo by zero".to_vec(), function: b"f".to_vec() })]);
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("fin\nZeroDivisionError: integer division or modulo by zero\n>>> "), "{tx:?}");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None), "closed");
    r.sync();
    assert_eq!(r.exec("print(6 * 7)", 200).unwrap().text, "42\n");

    let mut off = Repl::boot().unwrap();
    off.m.sys.insert_card(4, Box::new(Pythia::new(4))).unwrap();
    off.exec("", 100).unwrap();
    off.load_program(FIN_ZDIV).unwrap();
    assert_eq!(off.exec("run()", 300).unwrap().text, "fin\nZeroDivisionError: integer division or modulo by zero\n");
}

/// T6b U6a (mailbox #38, #43): a debugger pause's wait ticks the voices,
/// so a note's deadline ends it while the program is paused (it can't
/// drone); and with a card in slot 4, a note typed at >>> plays to its
/// deadline (bridge.s's KSW hook ticks there too).
#[test]
fn the_voices_tick_in_a_pause_and_at_the_prompt_with_a_card() {
    let sounding = |r: &Repl| r.m.sys.sound.osc[2].ctrl & 1 == 0;
    let (mut r, _seen, pauses) = debugging(vec![]);
    r.load_program("import iigs\niigs.note(0, 44000, 90)\n1 // 0\n").unwrap();
    for c in b"run()\r" { r.press(*c); }
    run_until(&mut r, 600, |_| pauses.lock().unwrap().iter().any(|p| p.is_some()));
    assert!(sounding(&r), "paused, the note still sounds");
    run_until(&mut r, 200, |r| !sounding(r));
    assert!(pauses.lock().unwrap().last().unwrap().is_some(), "still paused when the note ended");
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    r.sync();
    r.exec("iigs.note(0, 44000, 30)", 300).unwrap();
    let mut f = 0;
    while sounding(&r) && f < 100 { r.frames(1); f += 1; }
    assert!((25..=31).contains(&f), "a note at >>> with a card: {f} frames");
}

/// P6b (b), #41, #15: F6 starts a session with the pause open (FRAMES, an
/// EVAL in its frame); a session that ends leaves it open and the guest
/// waits again; the next F6's unwind answers the STEER with empty data,
/// closes the pause and ends the session, and the program's raise runs
/// on to its line and >>>.
#[test]
fn f6_sessions_at_a_debugger_pause_and_an_unwind_that_ends_it() {
    let ev = vec![Event::Propose(Action::Frames), Event::Propose(eval_at(0, "x")), Event::Propose(exec("y = 5")),
        Event::Tokens { text: b"looked".to_vec(), last: true }, Event::Propose(unwind())];
    let (mut r, seen, pauses) = debugging(ev);
    run_program(&mut r, FIN_ZDIV);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("looked"));
    r.frames(60);
    let res = results(&seen);
    let fr = FramesResult::decode(&res[0].2).unwrap();
    assert_eq!((fr.trigger, fr.total, fr.frames[0].function.as_slice()), (1, 2, &b"f"[..]));
    assert_eq!(ExecResult::decode(&res[1].2).unwrap().repr, b"0");
    assert_eq!(ExecResult::decode(&res[2].2).unwrap(), ExecResult::default(), "an EXEC at the globals: the pause stays");
    assert!(pauses.lock().unwrap().last().unwrap().is_some(), "still open after the session");
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert_eq!(tx.matches("(F6: Pythia, Ctrl-C: let it go)").count(), 2, "waiting again: {tx:?}");
    assert!(!tx.ends_with(">>> ") && !tx.contains("fin\n"), "{tx:?}");
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let res = results(&seen);
    assert_eq!((res[3].1, res[3].2.as_slice()), (0, &b""[..]), "the STEER: empty data, the program went on");
    assert!(seen.lock().unwrap().contains(&Request::Cancel));
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("fin\nZeroDivisionError: integer division or modulo by zero\n>>> "), "{tx:?}");
    r.sync();
    assert_eq!(r.exec("print(y)", 200).unwrap().text, "5\n");
}

/// P6b (c) outside a session, the debugger on: breakpoint() in a program
/// pauses and waits (trigger 2); F6's continue answers the STEER with
/// empty data, ends the session, and the program goes on from the call
/// with what the agent changed. Debugger off: breakpoint() does nothing.
#[test]
fn a_programs_breakpoint_waits_for_f6_and_continue_goes_on() {
    let prog = "def g():\n    x = 41\n    breakpoint()\n    print('after', x)\ng()\n";
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(eval_at(0, "x")), Event::Propose(exec_at(0, "x = 1")),
        Event::Propose(cont())]);
    run_program(&mut r, prog);
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("Paused: breakpoint() in g, line 3 (F6: Pythia, Ctrl-C: let it go)\n"), "{tx:?}");
    assert_eq!(pauses.lock().unwrap()[0].as_ref().map(|p| p.trigger), Some(2));
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let res = results(&seen);
    assert_eq!(ExecResult::decode(&res[0].2).unwrap().repr, b"41");
    assert_eq!((res[2].1, res[2].2.as_slice()), (0, &b""[..]), "continue: empty data, the program went on");
    assert!(seen.lock().unwrap().contains(&Request::Cancel));
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("after 1\n>>> "), "{tx:?}");

    let mut off = Repl::boot().unwrap();
    off.m.sys.insert_card(4, Box::new(Pythia::new(4))).unwrap();
    off.exec("", 100).unwrap();
    off.load_program(prog).unwrap();
    assert_eq!(off.exec("run()", 300).unwrap().text, "after 41\n");
}

/// P6b (c) outside a session: Ctrl-C at a program's breakpoint raises
/// KeyboardInterrupt from the call (#16): its finally runs, the line
/// prints, >>>.
#[test]
fn ctrl_c_at_a_programs_breakpoint_raises_keyboardinterrupt() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    run_program(&mut r, "def g():\n    try:\n        breakpoint()\n        print('went on')\n    finally:\n        print('fin')\ng()\n");
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("(F6: Pythia, Ctrl-C: let it go)\nfin\nKeyboardInterrupt\n>>> "), "{tx:?}");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
}

/// Mailbox #51: a CATCH filter lasts only for the session that set it. Set
/// in one session, it's gone when that session ends: at >>> with the
/// debugger on, a later program's raise of that class, caught by its
/// handler, doesn't pause.
#[test]
fn a_catch_filter_ends_with_its_session() {
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(catch("KeyError ZeroDivisionError")),
        Event::Tokens { text: b"set".to_vec(), last: true }]);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("set"));
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert_eq!(results(&seen)[0].1, 0, "CATCH set");
    run_program(&mut r, "try:\n    {}['x']\nexcept KeyError:\n    print('handled')\n");
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("handled\n>>> "), "{tx:?}");
    assert!(pauses.lock().unwrap().is_empty(), "no pause: {:?}", pauses.lock().unwrap());
}

/// Mailbox #43.2, #50.1: the driver's code is marked (CF_DRIVER) and hidden
/// from pauses, as the prelude's is: at >>> with the debugger on, an error
/// inside the driver (its state() calling a peek rebound in its own module,
/// through __globals__: since T6a U2 the user's globals are another
/// module's, which the driver never sees) prints as it is and never pauses.
#[test]
fn an_error_in_the_drivers_code_never_pauses() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    r.exec("pythia().state.__globals__['peek'] = 0", 1200).unwrap();
    let out = r.exec("pythia().state()", 1200).unwrap().text;
    assert_eq!(out, "TypeError: 'int' object is not callable\n");
    assert!(pauses.lock().unwrap().is_empty(), "no pause: {:?}", pauses.lock().unwrap());
}

/// T6a U5b (#18.2, #19.2): open()'s file class is compiled as the
/// driver's code is (CF_DRIVER), so it's hidden like the prelude: with the
/// debugger on, a read of a closed file prints CPython's ValueError and
/// never pauses in TextIOWrapper's own methods (CPython's are C).
#[test]
fn a_closed_files_valueerror_never_pauses() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let (mut r, _seen, pauses) = debugging(vec![]);
    let img = build(&[Node::File("x.txt".into(), b"x\n".to_vec())], "HIDE", BLOCKS_140K).unwrap();
    r.insert_disk(&img).unwrap();
    let out = r.exec("f = open('x.txt'); f.close(); f.read()", 3000).unwrap().text;
    assert_eq!(out, "ValueError: I/O operation on closed file.\n");
    assert!(pauses.lock().unwrap().is_empty(), "no pause: {:?}", pauses.lock().unwrap());
    let out = r.exec("for l in f: pass", 600).unwrap().text;
    assert_eq!(out, "ValueError: I/O operation on closed file.\n");
    assert!(pauses.lock().unwrap().is_empty(), "no pause: {:?}", pauses.lock().unwrap());
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
}

/// T6a U5b (#21): KILL during an agent's long disk read stops it within a
/// block (the read polls before each one), the motor off, and the card
/// resets the machine.
#[test]
fn kill_stops_a_long_disk_read_within_a_block() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let text: Vec<u8> = (0..30_000).map(|i| if i % 50 == 49 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    let img = build(&[Node::File("big.txt".into(), text)], "LONG", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [exec("k = 1"), exec("t = open('big.txt').read()")].into_iter().map(Event::Propose).collect(),
        answer: vec![], seen };
    let card = Pythia::with_backend(4, Box::new(script));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
    r.frames(300);
    assert!(r.m.sys.iwm.motor_on(), "mid-read");
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    let mut n = 0;
    run_until(&mut r, 30, |r| { n += 1; screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")) });
    assert!(n < 30, "KeyboardInterrupt within a block:\n{}", screen(&r.m).join("\n"));
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    kill_resets(&mut r, &audit, 30);
}

/// KILL lands anywhere in a long 5.25" read, not only where the test
/// above happens to put it: KeyboardInterrupt comes before the card's
/// own reset (KILL_RESET_TICKS, 15 frames) at every phase of the disk.
/// A block is a seek and up to a revolution's search per sector (12
/// frames and more), so polls only between sectors left some phases
/// to the reset (a KILL 292 frames in on main, 300 with a line more in
/// serve()'s loop). Swept over 18 frames: a block's cadence and more.
#[test]
fn kill_stops_a_long_disk_read_before_the_cards_reset_at_any_phase() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let text: Vec<u8> = (0..30_000).map(|i| if i % 50 == 49 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    let img = build(&[Node::File("big.txt".into(), text)], "LONG", BLOCKS_140K).unwrap();
    let mut late = vec![];
    for w in 290..308 {
        let mut r = Repl::boot().unwrap();
        r.insert_disk(&img).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let script = Script { out: [exec("k = 1"), exec("t = open('big.txt').read()")].into_iter().map(Event::Propose).collect(),
            answer: vec![], seen };
        let card = Pythia::with_backend(4, Box::new(script));
        let audit = card.audit();
        r.m.sys.insert_card(4, Box::new(card)).unwrap();
        r.type_line("pythia().serve()");
        run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
        r.frames(w);
        assert!(r.m.sys.iwm.motor_on(), "mid-read at {w}");
        r.m.sys.write(0x00_C0C9, KILL_KEY);
        let mut n = 0;
        while !screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")) && n < 30 {
            r.m.run_frame();
            n += 1;
        }
        if n >= 30 || audit.entries().contains(&AuditEntry::KillReset) {
            late.push((w, n));
        }
    }
    assert!(late.is_empty(), "the card's reset first (KILL at frame, frames waited): {late:?}");
}

/// T7a U5: KILL during an agent's long read from the 3.5" stops it within
/// a block, as T6a's 5.25" read does: KeyboardInterrupt, the drive's
/// motor and the IWM's enable off, nothing written, and the card resets
/// the machine.
#[test]
fn kill_stops_a_long_3_5_read_within_a_block() {
    use honeycrisp::prodos::{build, Node, BLOCKS_800K};
    let text: Vec<u8> = (0..30_000).map(|i| if i % 50 == 49 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    let img = build(&[Node::File("big.txt".into(), text)], "LONG", BLOCKS_800K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    assert!(r.m.sys.iwm.drives35[0].disk.is_some());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [exec("k = 1"), exec("t = open('big.txt').read()")].into_iter().map(Event::Propose).collect(),
        answer: vec![], seen };
    let card = Pythia::with_backend(4, Box::new(script));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
    run_until(&mut r, 1500, |r| r.m.sys.iwm.drives35[0].motor_on());
    r.frames(300);
    assert!(r.m.sys.iwm.drives35[0].motor_on(), "mid-read");
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    let mut n = 0;
    run_until(&mut r, 30, |r| { n += 1; screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")) });
    assert!(n < 30, "KeyboardInterrupt within a block:\n{}", screen(&r.m).join("\n"));
    assert!(!r.m.sys.iwm.drives35[0].motor_on(), "the 3.5\" motor off");
    assert!(!r.m.sys.iwm.motor_on() && !r.m.sys.iwm.sel35, "the enable off, $C031 back to slot 6");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    kill_resets(&mut r, &audit, 30);
}

/// T6a U11d (lead #47): KILL during a cold start's recalibration (the
/// first read after power-on finds track 0: about 3 s of head steps)
/// stops it within about 0.2 s, the motor off, as between blocks.
#[test]
fn kill_stops_a_cold_recalibration_within_a_fifth_of_a_second() {
    use honeycrisp::prodos::{build, Node, BLOCKS_140K};
    let img = build(&[Node::File("data.txt".into(), b"hi\n".to_vec())], "COLD", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [exec("k = 1"), exec("t = open('data.txt').read()")].into_iter().map(Event::Propose).collect(),
        answer: vec![], seen };
    let card = Pythia::with_backend(4, Box::new(script));
    let audit = card.audit();
    r.m.sys.insert_card(4, Box::new(card)).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 2000, |_| audit.entries().iter().filter(|e| matches!(e, AuditEntry::Code { .. })).count() == 2);
    run_until(&mut r, 200, |r| r.m.sys.read(0x00_6A10) == 0xFF && r.m.sys.iwm.motor_on() && r.m.sys.iwm.half_track[0] == 0);
    r.frames(60); // (well into the recal's steps)
    assert!(r.m.sys.iwm.motor_on(), "mid-recal");
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    r.m.sys.write(0x00_C0C9, KILL_KEY);
    run_until(&mut r, 12, |r| screen(&r.m).iter().any(|l| l.contains("KeyboardInterrupt")));
    assert!(!r.m.sys.iwm.motor_on(), "the motor is off");
    assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
    kill_resets(&mut r, &audit, 30);
}

/// A backend as Pausing whose one log keeps the order of what it hears:
/// "open", "close", "result <seq>", "cancel".
struct Ordered {
    script: Script,
    log: Arc<Mutex<Vec<String>>>,
}

impl Backend for Ordered {
    fn submit(&mut self, req: Request) {
        match &req {
            Request::Result { seq, .. } => self.log.lock().unwrap().push(format!("result {seq}")),
            Request::Cancel => self.log.lock().unwrap().push("cancel".into()),
            _ => {}
        }
        self.script.submit(req)
    }
    fn poll(&mut self) -> Option<Event> { self.script.poll() }
    fn pause(&mut self, p: Option<&Pause>) { self.log.lock().unwrap().push(if p.is_some() { "open" } else { "close" }.into()); }
    fn reset(&mut self) {}
}

/// Mailbox #49, #50.4: a steer of a pause outside a session ends it in one
/// order, the general rule's: the PAUSED close, then the STEER's RESULT
/// (empty), then CANCEL. For unwind and continue alike.
#[test]
fn a_steer_outside_a_session_closes_then_answers_then_cancels() {
    for (prog, steer) in [(FIN_ZDIV, unwind()), ("breakpoint()\nprint('on')\n", cont())] {
        let mut r = Repl::boot().unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let script = Script { out: [Event::Propose(Action::Frames), Event::Propose(steer)].into_iter().collect(),
            answer: vec![], seen: Arc::new(Mutex::new(Vec::new())) };
        let card = Pythia::with_backend(4, Box::new(Ordered { script, log: log.clone() })).with_debugger(true);
        r.m.sys.insert_card(4, Box::new(card)).unwrap();
        r.exec("", 100).unwrap();
        run_program(&mut r, prog);
        r.m.sys.slots[4].as_mut().unwrap().request_attach();
        run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
        assert_eq!(log.lock().unwrap().clone(), ["open", "result 1", "close", "result 2", "cancel"], "{prog:?}");
    }
}

/// Mailbox #68.1: px_hidden's CF_DRIVER itself: with the debugger on and
/// peek rebound to breakpoint in the driver's module (through __globals__,
/// T6a U2), pythia().state() calls breakpoint() from the driver's mode(),
/// and it doesn't pause there (a driver frame); the error that follows is
/// the driver's own and doesn't pause either.
#[test]
fn breakpoint_in_the_drivers_code_never_pauses() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    r.exec("pythia().state.__globals__['peek'] = breakpoint", 1200).unwrap();
    let out = r.exec("pythia().state()", 1200).unwrap().text;
    assert!(out.starts_with("TypeError"), "{out:?}");
    assert!(pauses.lock().unwrap().is_empty(), "no pause: {:?}", pauses.lock().unwrap());
}

/// Mailbox #68.2: py_endsess clears the CATCH filter too (the F6 session
/// that a steer outside a session ends): CATCH KeyError set at a (b)
/// pause, unwind ends the session and the program runs on; then at >>>
/// a caught {}['x'] doesn't pause.
#[test]
fn a_catch_filter_ends_with_an_f6_session_a_steer_ends() {
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(catch("KeyError")), Event::Propose(unwind())]);
    run_program(&mut r, FIN_ZDIV);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert_eq!(results(&seen)[0].1, 0, "CATCH set");
    run_program(&mut r, "try:\n    {}['x']\nexcept KeyError:\n    print('handled')\n");
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with("handled\n>>> "));
    assert_eq!(pauses.lock().unwrap().iter().filter(|p| p.is_some()).count(), 1, "only the program's first pause");
}

/// Mailbox #50.5: px_agent writes nothing, and a pause's boundary outside
/// an EXEC is the base whatever py_drv still says: after an F6 session
/// whose EXEC set it, a program's breakpoint() pauses (trigger 2, frames
/// counted to the program's base), and Ctrl-C lets it go.
#[test]
fn a_past_sessions_driver_frame_never_bounds_a_programs_pause() {
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(exec("q = 1")), Event::Tokens { text: b"ok".to_vec(), last: true }]);
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("ok"));
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert_eq!(results(&seen).len(), 1, "the EXEC ran (py_drv set)");
    run_program(&mut r, "def g():\n    breakpoint()\ng()\n");
    let p = pauses.lock().unwrap().clone();
    assert_eq!(p.last().unwrap().as_ref().map(|p| (p.trigger, p.frames)), Some((2, 2)), "{p:?}");
    r.press(3);
    run_until(&mut r, 200, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
}

/// Mailbox #17: a session cut short at a (b) pause lets it go and the
/// host hears it close (the card's pause is None at >>>): the user's
/// Ctrl-C while the driver still loads, and while the session runs (an
/// error in the driver's own code takes that path too).
#[test]
fn a_session_cut_short_at_a_debugger_pause_closes_it() {
    let (mut r, _seen, pauses) = debugging(vec![]);
    for live in [false, true] {
        r.sync();
        run_program(&mut r, FIN_ZDIV);
        assert!(pauses.lock().unwrap().last().unwrap().is_some());
        r.m.sys.slots[4].as_mut().unwrap().request_attach();
        if live {
            run_until(&mut r, 3000, |r| r.m.sys.read(0x00_C02D) & 0x10 != 0);
            r.frames(10);
        } else {
            r.frames(5);
        }
        r.press(3);
        run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
        let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
        assert!(tx.ends_with("fin\nZeroDivisionError: integer division or modulo by zero\n>>> "), "{live}: {tx:?}");
        assert_eq!(pauses.lock().unwrap().last(), Some(&None), "{live}");
    }
}

/// U4: serve() catches an EXEC's error itself (try/except around
/// <py>(EXEC)) and goes on, never restarted: each of 100 failing EXECs
/// (a raise caught by nothing in its code, a SyntaxError, a MemoryError's
/// cousin never pausing) is its error's line, and the lowest native S is
/// one failure's.
#[test]
fn serve_catches_each_execs_error_and_goes_on() {
    let lowest = |n: usize| {
        let mut ev = vec![catch("")];
        for i in 0..n {
            ev.push(match i % 2 { 0 => exec("[][0]"), _ => exec("1 +") });
        }
        ev.push(eval("6 * 7"));
        let (mut r, seen, _) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
        let mut low = 0xFFFFu16;
        for _ in 0..60000 {
            r.m.run_frame();
            if !r.m.cpu.e && r.m.cpu.s >= 0x0900 {
                low = low.min(r.m.cpu.s);
            }
            if results(&seen).len() >= n + 2 {
                break;
            }
        }
        let res = results(&seen);
        assert_eq!(ExecResult::decode(&res[n + 1].2).unwrap().repr, b"42");
        low
    };
    let (one, hundred) = (lowest(2), lowest(100));
    assert!(hundred + 16 >= one, "lowest S: {one:04X} after two, {hundred:04X} after a hundred");
}

// ---- P6c: steering (return, raise, retry) ------------------------------------

use honeycrisp::slot::pythia::{NOT_APPLIED, STEER_CANCELLED};

fn steer(act: SteerAct, frame: u16, src: &str) -> Action {
    Action::Steer { act, frame, source: src.as_bytes().to_vec() }
}

/// Run `ev` under serve(); (seq, verdict, value, data) of every RESULT.
fn steered(ev: Vec<Action>, n: usize) -> (Vec<(u16, u8, u8, Vec<u8>)>, Pauses, Repl) {
    let (mut r, seen, pauses) = pausing(ev.into_iter().map(Event::Propose).collect(), "pythia().serve()");
    run_until(&mut r, 12000, |_| results(&seen).len() >= n);
    let res = seen.lock().unwrap().iter().filter_map(|q| match q {
        Request::Result { seq, verdict, value, data } => Some((*seq, *verdict, *value, data.clone())),
        _ => None,
    }).collect();
    (res, pauses, r)
}

fn er(res: &[(u16, u8, u8, Vec<u8>)], seq: u16) -> ExecResult {
    let r = res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}"));
    ExecResult::decode(&r.3).unwrap_or_else(|| panic!("{seq}: {r:?}"))
}

fn value(res: &[(u16, u8, u8, Vec<u8>)], seq: u16) -> (u8, u8) {
    let r = res.iter().find(|r| r.0 == seq).unwrap_or_else(|| panic!("no result for {seq}: {res:?}"));
    (r.1, r.2)
}

const F_DIV: &str = "def f(x):\n    return 1 // x\n";

/// Verification 5, steering: `return 0 1` makes the call give 1;
/// `exec x = 5` in frame 0 then `retry 0` makes f give 1 // 5; `raise 1
/// ValueError('no')` is caught by the try around the call (frame 1, the
/// EXEC's code). Each STEER's RESULT is the resumed EXEC's end (value 0),
/// the pause closes, and the session goes on. (With an except clause
/// around the call, the ZeroDivisionError isn't uncaught in f, so it
/// pauses at its raise through a catch filter: Definitions 1. Uncaught, it
/// would pause at the except's re-raise, with f already gone.)
#[test]
fn p6c_return_retry_and_raise_land_in_their_frames() {
    let ev = vec![exec(F_DIV), exec("r = f(0)"), steer(SteerAct::Return, 0, "1"), eval("r"),
        exec("r = f(0)"), exec_at(0, "x = 5"), steer(SteerAct::Retry, 0, ""), eval("r"),
        catch("ZeroDivisionError"),
        exec("try:\n    r = f(0)\nexcept ValueError as e:\n    r = 'caught ' + str(e)"), steer(SteerAct::Raise, 1, "ValueError('no')"), eval("r"),
        catch(""), eval("6 * 7")];
    let (res, pauses, _) = steered(ev, 14);
    assert_eq!(value(&res, 3), (0, 0), "return 0 1: the EXEC's end");
    assert_eq!(er(&res, 4).repr, b"1");
    assert_eq!(value(&res, 7), (0, 0), "retry 0");
    assert_eq!(er(&res, 8).repr, b"0", "1 // 5");
    assert_eq!(value(&res, 10), (0, honeycrisp::slot::pythia::PAUSED), "paused at the raise in f (the filter)");
    assert_eq!(value(&res, 11), (0, 0), "raise 1");
    assert_eq!(er(&res, 12).repr, b"'caught no'");
    assert_eq!(er(&res, 14).repr, b"42");
    let p = pauses.lock().unwrap().clone();
    assert_eq!(p.iter().filter(|p| p.is_some()).count(), 3);
    assert_eq!(p.last(), Some(&None));
}

/// Verification 5 and #63: finallys in discarded frames run exactly once,
/// frame N's own finally runs before its return, and retry runs N's own
/// finally before it starts again (and again when the retried run
/// returns).
#[test]
fn p6c_finallys_run_once_and_ns_own_before_return_and_retry() {
    let ev = vec![exec("log = []\ndef f(x):\n    try:\n        return 1 // x\n    finally:\n        log.append('f')\ndef g(x):\n    try:\n        return f(x) + 100\n    finally:\n        log.append('g')\n"),
        exec("r = g(0)"), steer(SteerAct::Return, 1, "9"), eval("(r, log)"),
        exec("log = []\nr = f(0)"), exec_at(0, "x = 5"), steer(SteerAct::Retry, 0, ""), eval("(r, log)")];
    let (res, _, _) = steered(ev, 8);
    assert_eq!(er(&res, 4).repr, b"(9, ['f', 'g'])");
    assert_eq!(er(&res, 8).repr, b"(0, ['f', 'f'])");
}

/// Mailbox #56 (a): a bare raise in a discarded frame's finally continues
/// the steer: `return 1 9` still lands, and the finally ran once.
/// (b): a raise of a different exception there replaces it: ordinary
/// handlers apply, its context is the original, and the original's flags
/// are as they were (it can be raised and caught, and later, raised
/// bare, it pauses). (c): a StopIteration paused in a generator's body,
/// returned past from the frame above: no RuntimeError (PEP 479 lets the
/// token through).
#[test]
fn p6c_the_token_through_finallys_and_generators() {
    let ev = vec![exec("log = []\ndef f():\n    try:\n        1 // 0\n    finally:\n        log.append(1)\n        raise\ndef g():\n    return f() + 100\n"),
        exec("r = g()"), steer(SteerAct::Return, 1, "9"), eval("(r, log)"),
        exec("def f2():\n    try:\n        1 // 0\n    finally:\n        raise ValueError('v')\ndef g2():\n    global c\n    try:\n        f2()\n    except ValueError as v:\n        c = v.__context__\n        return 7\n"),
        catch("ZeroDivisionError"), exec("r = g2()"), steer(SteerAct::Return, 1, "9"),
        exec("try:\n    raise c\nexcept ZeroDivisionError:\n    ok = 1"), eval("(r, ok)"),
        catch(""), exec("raise c"), unwind(),
        exec("def gen():\n    raise StopIteration\n    yield 1\ndef h():\n    return next(gen())\n"), exec("r = h()"),
        steer(SteerAct::Return, 1, "5"), eval("r")];
    let (res, pauses, _) = steered(ev, 17);
    assert_eq!(er(&res, 4).repr, b"(9, [1])", "#56 (a)");
    assert_eq!(value(&res, 7), (0, honeycrisp::slot::pythia::PAUSED), "the filter's pause");
    assert_eq!(value(&res, 8), (0, 0), "#56 (b): replaced, the code went on");
    assert_eq!(er(&res, 10).repr, b"(7, 1)");
    assert_eq!(value(&res, 12), (0, honeycrisp::slot::pythia::PAUSED), "raise c pauses: no flag left on it");
    assert_eq!(er(&res, 13).error, b"ZeroDivisionError: integer division or modulo by zero");
    assert_eq!(value(&res, 15), (0, honeycrisp::slot::pythia::PAUSED), "a StopIteration in gen()");
    assert_eq!(value(&res, 16), (0, 0), "#56 (c)");
    assert_eq!(er(&res, 17).repr, b"5", "no RuntimeError");
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
}

/// Mailbox #70.1: an explicit `raise obj` is fresh, even of the paused
/// object: once a finally has replaced the steer, `raise v.__context__`
/// (the token itself) doesn't bring it back; h's own except catches it.
#[test]
fn p6c_an_explicit_raise_of_the_token_is_fresh() {
    let ev = vec![exec("def f():\n    try:\n        1 // 0\n    finally:\n        raise ValueError('v')\ndef g():\n    try:\n        f()\n    except ValueError as v:\n        raise v.__context__\ndef h():\n    try:\n        return g()\n    except ZeroDivisionError:\n        return 'fresh'\n"),
        catch("ZeroDivisionError"), exec("r = h()"), steer(SteerAct::Return, 2, "9"), eval("r")];
    let (res, _, _) = steered(ev, 5);
    assert_eq!(value(&res, 3), (0, honeycrisp::slot::pythia::PAUSED), "paused at the raise in f");
    assert_eq!(value(&res, 4), (0, 0));
    assert_eq!(er(&res, 5).repr, b"'fresh'", "not the steered 9");
}

/// Mailbox #74: an exception raised and caught inside a discarded frame's
/// finally (there, or in a callee of it) doesn't end the steer: the
/// finally's end carries the token on, and `return 1 9` lands.
#[test]
fn p6c_an_exception_handled_inside_a_finally_leaves_the_steer_going() {
    let ev = vec![exec("log = []\ndef f():\n    try:\n        1 // 0\n    finally:\n        try:\n            {}['k']\n        except KeyError:\n            log.append('k')\n        log.append('f')\ndef g():\n    return f() + 100\n"),
        exec("r = g()"), steer(SteerAct::Return, 1, "9"), eval("(r, log)"),
        exec("log = []\ndef k():\n    try:\n        {}['k']\n    except KeyError:\n        log.append('k')\ndef f():\n    try:\n        1 // 0\n    finally:\n        k()\n        log.append('f')\n"),
        exec("r = g()"), steer(SteerAct::Return, 1, "9"), eval("(r, log)")];
    let (res, _, _) = steered(ev, 8);
    assert_eq!(value(&res, 2), (0, honeycrisp::slot::pythia::PAUSED));
    assert_eq!(value(&res, 3), (0, 0));
    assert_eq!(er(&res, 4).repr, b"(9, ['k', 'f'])", "in the finally");
    assert_eq!(value(&res, 7), (0, 0));
    assert_eq!(er(&res, 8).repr, b"(9, ['k', 'f'])", "in a callee of it");
}

/// Reviewer on #70: retry of a frame paused inside an except body
/// restarts it with the exception state of its entry. The token passes
/// N's own cleanups first, which give back what the handler was handling,
/// so a bare raise at the retried entry has nothing to re-raise.
#[test]
fn p6c_retry_from_inside_an_except_body_restores_the_handled_exception() {
    let ev = vec![exec("def f(x):\n    if x:\n        raise\n    try:\n        1 // 0\n    except ZeroDivisionError:\n        return 1 // x\n"),
        exec("r = f(0)"), exec_at(0, "x = 1"), steer(SteerAct::Retry, 0, ""), unwind()];
    let (res, _, _) = steered(ev, 5);
    assert_eq!(value(&res, 2), (0, honeycrisp::slot::pythia::PAUSED), "paused in the except body");
    assert_eq!(value(&res, 4), (0, honeycrisp::slot::pythia::PAUSED), "the retried f raised again");
    assert_eq!(er(&res, 4).error, b"RuntimeError: No active exception to reraise");
    assert_eq!(er(&res, 5).error, b"RuntimeError: No active exception to reraise");
}

/// #70.2, reachable: landing tests the token's identity, not only that it
/// is armed. A generator resumed from a discarded finally runs with its
/// own handled exception (here a KeyError), so a fresh raise there isn't
/// raised while the token is the exception being handled: nothing
/// disarms it. With an except clause (of another class) around the call,
/// the ValueError isn't uncaught at its raise, so it unwinds: it escapes
/// the finally with the token still armed and reaches N, where it must
/// go past as itself (it pauses at the clause's re-raise), not land
/// `return 1 9`. (f pauses at its raise through a catch filter, as the
/// except clause would keep it from being uncaught.)
#[test]
fn p6c_an_exception_from_a_generator_in_a_finally_never_lands() {
    let ev = vec![exec("def gen():\n    try:\n        raise KeyError('g')\n    except KeyError:\n        yield 1\n        raise ValueError('v')\nit = gen()\nnext(it)\ndef f():\n    try:\n        1 // 0\n    finally:\n        next(it)\ndef g():\n    return f() + 100\n"),
        catch("ZeroDivisionError"), exec("try:\n    s = g()\nexcept KeyError:\n    pass"), steer(SteerAct::Return, 1, "9"), eval("s")];
    let (res, _, _) = steered(ev, 5);
    assert_eq!(value(&res, 3), (0, honeycrisp::slot::pythia::PAUSED), "the filter's pause in f");
    assert_eq!(value(&res, 4), (0, honeycrisp::slot::pythia::PAUSED), "the ValueError went past g and paused");
    assert_eq!(er(&res, 4).error, b"ValueError: v");
    assert_eq!(er(&res, 5).error, b"NameError: name 's' is not defined", "no landing: s never set");
}

/// Mailbox #62, #63: a steer whose expression raises is NOT_APPLIED (b0 and
/// b2: the pause stays open, nothing discarded, no finally run), its data
/// the expression's error; a finally that returns in a discarded frame
/// CANCELS the steer (b1), and the code goes on from there.
#[test]
fn p6c_not_applied_and_cancelled() {
    let ev = vec![exec("log = []\ndef f(x):\n    log.append(0)\n    try:\n        return 1 // x\n    finally:\n        log.append('f')\n"),
        exec("r = f(0)"), steer(SteerAct::Return, 0, "undefined_name"), eval("log"), unwind(),
        exec("def f3():\n    try:\n        1 // 0\n    finally:\n        return 42\ndef g3():\n    return f3() + 100\n"),
        exec("r = g3()"), steer(SteerAct::Return, 1, "9"), eval("r")];
    let (res, pauses, _) = steered(ev, 9);
    assert_eq!(value(&res, 3), (0, honeycrisp::slot::pythia::PAUSED | NOT_APPLIED));
    assert_eq!(er(&res, 3).error, b"NameError: name 'undefined_name' is not defined");
    assert_eq!(er(&res, 4).repr, b"[0]", "f's finally hasn't run");
    assert_eq!(er(&res, 5).error, ZDIV, "the pause was still open: unwind");
    assert_eq!(value(&res, 8), (0, STEER_CANCELLED));
    assert_eq!(er(&res, 9).repr, b"142");
    assert_eq!(pauses.lock().unwrap().iter().filter(|p| p.is_some()).count(), 2);
}

/// P6c refusals: at a breakpoint, return/raise/retry are NOT_OFFERED (6);
/// retry of the base frame or a generator's frame is NOT_OFFERED; a frame
/// past the last is NO_SUCH_FRAME (5); raise of something that isn't an
/// exception is NOT_APPLIED (its TypeError), the pause still open.
#[test]
fn p6c_refusals() {
    let ev = vec![exec("def b():\n    breakpoint()\n"), exec("b()"), steer(SteerAct::Return, 0, "1"), cont(),
        exec(F_DIV), exec("r = f(0)"), steer(SteerAct::Retry, 1, ""), steer(SteerAct::Return, 2, "1"),
        steer(SteerAct::Raise, 0, "5"), unwind(),
        exec("def gen():\n    yield 1 // 0\n"), exec("r = list(gen())"), steer(SteerAct::Retry, 0, ""), unwind()];
    let (res, _, _) = steered(ev, 14);
    assert_eq!(value(&res, 3), (1, 6), "return at a breakpoint");
    assert_eq!(value(&res, 7), (1, 6), "retry of the base frame");
    assert_eq!(value(&res, 8), (1, 5), "no frame 2");
    assert_eq!(value(&res, 9), (0, honeycrisp::slot::pythia::PAUSED | NOT_APPLIED));
    assert_eq!(er(&res, 9).error, b"TypeError: exceptions must derive from BaseException");
    assert_eq!(er(&res, 10).error, ZDIV, "still open");
    assert_eq!(value(&res, 13), (1, 6), "retry of a generator's frame");
}

/// U18b: `raise N C`, C a class whose __init__ is its own, is refused as
/// a generator's throw(C) is (NOT_APPLIED, the pause still open): only a
/// call from bytecode runs that __init__.
#[test]
fn p6c_raise_of_a_class_with_its_own_init_is_refused() {
    let ev = vec![exec("class Q(Exception):\n    def __init__(self):\n        pass\n"), exec(F_DIV), exec("r = f(0)"),
        steer(SteerAct::Raise, 0, "Q"), unwind()];
    let (res, _, _) = steered(ev, 5);
    assert_eq!(value(&res, 4), (0, honeycrisp::slot::pythia::PAUSED | NOT_APPLIED));
    assert_eq!(er(&res, 4).error, b"TypeError: Threadsnake takes C() here, not C, when C has an __init__ of its own");
    assert_eq!(er(&res, 5).error, ZDIV, "still open");
}

/// P6c outside a session: at a program's (b) pause, F6's `return 0 7`
/// makes f give 7 (its finally runs), the STEER is answered with empty
/// data, and the program goes on.
#[test]
fn p6c_a_steer_of_a_programs_pause() {
    let (mut r, seen, pauses) = debugging(vec![Event::Propose(steer(SteerAct::Return, 0, "7"))]);
    run_program(&mut r, "def f(x):\n    try:\n        return 1 // x\n    finally:\n        print('fin')\nprint(f(0))\n");
    r.m.sys.slots[4].as_mut().unwrap().request_attach();
    run_until(&mut r, 3000, |r| r.m.sys.scc.b.tx.ends_with(b">>> "));
    let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    assert!(tx.ends_with("let it go)\nfin\n7\n>>> "), "{tx:?}");
    assert_eq!((results(&seen)[0].1, results(&seen)[0].2.as_slice()), (0, &b""[..]));
    assert_eq!(pauses.lock().unwrap().last(), Some(&None));
}

/// T4 U3b, mailbox #14 and #16.9: steering around an __init__. Its caller
/// waits with a kind (FRK_INIT): `return 1 7` and `retry 1` on that
/// caller land as on any frame; `return 0 None` on __init__ itself gives
/// the instance, and `return 0 5` goes through the kind (dn_ret: the
/// TypeError, at the call, #17); an EXEC in the waiting caller, then an
/// unwind, leaves nothing behind (an ordinary call works after).
#[test]
fn p6c_steering_around_an_init() {
    let ev = vec![
        exec("class P:\n    def __init__(self, x):\n        self.v = 1 // x\ndef mk(n):\n    return P(n)\ndef three():\n    return 3\n"),
        catch("ZeroDivisionError"),
        exec("r = mk(0)"), steer(SteerAct::Return, 1, "7"), eval("r"),
        exec("r = mk(0)"), exec_at(1, "n = 2"), steer(SteerAct::Retry, 1, ""), eval("r.v"),
        exec("r = P(0)"), steer(SteerAct::Return, 0, "None"), eval("type(r).__name__"),
        exec("try:\n    r = P(0)\nexcept TypeError as e:\n    r = str(e)"), steer(SteerAct::Return, 0, "5"), eval("r"),
        exec("r = mk(0)"), exec_at(1, "q = n * 10"), unwind(), eval("three() + 1"),
        catch(""), eval("6 * 7"),
    ];
    let (res, _, _) = steered(ev, 21);
    let paused = (0, honeycrisp::slot::pythia::PAUSED);
    assert_eq!(value(&res, 3), paused, "paused in __init__ (the filter)");
    assert_eq!(value(&res, 4), (0, 0), "return 1 7");
    assert_eq!(er(&res, 5).repr, b"7");
    assert_eq!(value(&res, 6), paused);
    assert_eq!(value(&res, 8), (0, 0), "retry 1");
    assert_eq!(er(&res, 9).repr, b"0", "mk(2): 1 // 2");
    assert_eq!(value(&res, 10), paused);
    assert_eq!(value(&res, 11), (0, 0), "return 0 None");
    assert_eq!(er(&res, 12).repr, b"'P'", "the instance");
    assert_eq!(value(&res, 13), paused);
    assert_eq!(value(&res, 14), (0, 0), "return 0 5");
    assert_eq!(er(&res, 15).repr, b"\"__init__() should return None, not 'int'\"", "through the kind");
    assert_eq!(value(&res, 16), paused);
    assert_eq!(er(&res, 17), ExecResult::default(), "an EXEC in the waiting caller");
    assert_eq!(er(&res, 19).repr, b"4", "an ordinary call after the unwind");
    assert_eq!(er(&res, 21).repr, b"42");
}

/// T4 U11 (#46.1): the recursive-repr guard (<rset>) holds what a repr
/// in progress has open; frames discarded without its finally (an unwind
/// from a pause inside __repr__) must not leave L in it, or every later
/// repr(L) would print [...]. vm_discard drops it.
#[test]
fn a_repr_abandoned_mid_way_leaves_no_guard_behind() {
    let ev = vec![
        exec("class A:\n    def __repr__(self):\n        return 1 // 0\nL = [A()]\n"),
        catch("ZeroDivisionError"),
        exec("repr(L)"), unwind(), catch(""),
        exec("A.__repr__ = lambda s: 'a'"), eval("repr(L)"),
    ];
    let (res, _, _) = steered(ev, 7);
    assert_eq!(value(&res, 3), (0, honeycrisp::slot::pythia::PAUSED), "paused in __repr__");
    assert_eq!(er(&res, 7).repr, b"'[a]'", "no [...] left behind");
}

/// T4 U10 (#8 Root 1): a caller paused while its FOR_ITER waits on an
/// instance's __next__ reports the `for` line (its FR_IP is past the op,
/// as every caller's is), and __next__ its own.
#[test]
fn frames_on_a_caller_in_next_report_the_for_line() {
    let ev = vec![
        exec("class It:\n    def __iter__(self):\n        return self\n    def __next__(self):\n        return 1 // 0\ndef loop():\n    t = 0\n    for v in It():\n        t += v\n    return t\n"),
        catch("ZeroDivisionError"),
        exec("loop()"), Action::Frames, unwind(), catch(""), eval("6 * 7"),
    ];
    let (res, _, _) = steered(ev, 7);
    assert_eq!(value(&res, 3), (0, honeycrisp::slot::pythia::PAUSED), "paused in __next__");
    let r = res.iter().find(|r| r.0 == 4).unwrap();
    let fr = FramesResult::decode(&r.3).unwrap_or_else(|| panic!("FRAMES: {r:?}"));
    assert_eq!((fr.frames[0].function.as_slice(), fr.frames[0].line), (&b"__next__"[..], 5));
    assert_eq!((fr.frames[1].function.as_slice(), fr.frames[1].line), (&b"loop"[..], 8), "the for line");
    assert_eq!(er(&res, 7).repr, b"42");
}

/// T4 U7, mailbox #14's pins for a BINOP dunder: paused inside __add__,
/// `return 1 v` and `retry 1` on its caller land as on any frame; `return
/// 0 v` on __add__ itself delivers v through the kind, and `return 0
/// NotImplemented` goes on as __add__'s own would (here to the TypeError,
/// at the op, #10); an EXEC in the waiting caller, then an unwind, leaves
/// nothing behind.
#[test]
fn p6c_steering_around_an_add() {
    let ev = vec![
        exec("class P:\n    def __init__(self, v):\n        self.v = v\n    def __add__(self, o):\n        return P(self.v + 1 // o)\ndef add(p, n):\n    return p + n\ndef three():\n    return 3\n"),
        catch("ZeroDivisionError"),
        exec("r = add(P(1), 0)"), steer(SteerAct::Return, 1, "7"), eval("r"),
        exec("r = add(P(1), 0)"), exec_at(1, "n = 2"), steer(SteerAct::Retry, 1, ""), eval("r.v"),
        exec("r = P(1) + 0"), steer(SteerAct::Return, 0, "5"), eval("r"),
        exec("try:\n    r = P(1) + 0\nexcept TypeError as e:\n    r = str(e)"), steer(SteerAct::Return, 0, "NotImplemented"), eval("r"),
        exec("r = add(P(1), 0)"), exec_at(1, "q = n * 10"), unwind(), eval("three() + 1"),
        catch(""), eval("6 * 7"),
    ];
    let (res, _, _) = steered(ev, 21);
    let paused = (0, honeycrisp::slot::pythia::PAUSED);
    assert_eq!(value(&res, 3), paused, "paused in __add__ (the filter)");
    assert_eq!(value(&res, 4), (0, 0), "return 1 7");
    assert_eq!(er(&res, 5).repr, b"7");
    assert_eq!(value(&res, 6), paused);
    assert_eq!(value(&res, 8), (0, 0), "retry 1");
    assert_eq!(er(&res, 9).repr, b"1", "add(P(1), 2): 1 + 1 // 2");
    assert_eq!(value(&res, 10), paused);
    assert_eq!(value(&res, 11), (0, 0), "return 0 5");
    assert_eq!(er(&res, 12).repr, b"5", "through the kind");
    assert_eq!(value(&res, 13), paused);
    assert_eq!(value(&res, 14), (0, 0), "return 0 NotImplemented");
    assert_eq!(er(&res, 15).repr, b"\"unsupported operand type(s) for +: 'P' and 'int'\"", "the TypeError, at the op");
    assert_eq!(value(&res, 16), paused);
    assert_eq!(er(&res, 17), ExecResult::default(), "an EXEC in the waiting caller");
    assert_eq!(er(&res, 19).repr, b"4", "an ordinary call after the unwind");
    assert_eq!(er(&res, 21).repr, b"42");
}

/// T7b U8 (#26, #60): KILL abandons an open writer, as os._exit: it
/// finishes the block in flight and writes nothing after it; the file on
/// the disk is as it was before it was opened (copy-on-write), the
/// writer's blocks leaked.
#[test]
fn kill_mid_write_abandons_the_writer() {
    use honeycrisp::prodos::{build, check, Node, Volume, BLOCKS_140K};
    let old = b"the old text\n".repeat(100);
    let img = build(&[Node::File("old.txt".into(), old.clone())], "OLD", BLOCKS_140K).unwrap();
    let (mut r, audit) = rig(vec![Action::Exec { frame: GLOBALS, source: b"x".to_vec() }]);
    r.insert_disk(&img).unwrap();
    r.type_line("f = open('old.txt', 'w')");
    r.frames(400);
    r.type_line("while True: f.write('the new file, written and written\\n')");
    let w0 = r.m.sys.iwm.write_sessions;
    for _ in 0..3000 {
        if r.m.sys.iwm.write_sessions >= w0 + 6 { break; }
        r.m.run_frame();
    }
    assert!(r.m.sys.iwm.write_sessions >= w0 + 6, "writing");
    r.m.sys.write(SENTINEL, b'Q' | 0x80);
    kill_resets(&mut r, &audit, 30);
    let now = r.m.sys.iwm.disks[0].as_ref().unwrap().to_image();
    let rep = check(&now);
    assert!(rep.ok(), "{:?}", rep.errors);
    let v = Volume::new(&now);
    assert_eq!(v.read(&v.lookup("old.txt").unwrap()), old, "the old file, whole");
}

/// The agent's helpers, in its execs: dir(), __builtins__, help(), and a
/// program it composed in Python saved with save(name, source), which
/// import then runs (an agent can't fill the program buffer).
#[test]
fn an_agent_looks_around_and_saves_a_program_it_wrote() {
    use honeycrisp::prodos::{build, check, Node, Volume, BLOCKS_140K};
    let img = build(&[Node::File("a.txt".into(), b"a\n".to_vec())], "LIBS", BLOCKS_140K).unwrap();
    let mut r = Repl::boot().unwrap();
    r.insert_disk(&img).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [exec("print('len' in dir(__builtins__), 'k' in dir())"), exec("k = 1\nprint('k' in dir(), len(dir(__builtins__)) > 90)"),
        exec("import iigs\nhelp(iigs.note)"), exec("src = 'def twice(n):\\n    return n * 2\\n'\nsave('mine', src)"), exec("import mine\nprint(mine.twice(21))")]
        .into_iter().map(Event::Propose).collect(), answer: b"".to_vec(), seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 20000, |_| results(&seen).len() >= 5);
    let res = results(&seen);
    let er = |seq: u16| ExecResult::decode(&res.iter().find(|x| x.0 == seq).unwrap().2).unwrap();
    let out = |seq: u16| { let e = er(seq); assert_eq!(e.error, b"", "{seq}: {e:?}"); String::from_utf8(e.output).unwrap() };
    assert_eq!(out(1), "True False\n");
    assert_eq!(out(2), "True True\n");
    assert_eq!(out(3), "Help on built-in function note in module iigs:\nnote(v, pitch, frames=60) -- sound voice v at pitch (centi-Hz) for frames\n");
    assert_eq!(out(4), "");
    assert_eq!(out(5), "42\n");
    let now = r.m.sys.iwm.disks[0].as_ref().unwrap().to_image();
    assert!(check(&now).ok());
    let v = Volume::new(&now);
    assert_eq!(v.read(&v.lookup("mine.py").unwrap()), b"def twice(n):\r    return n * 2\r");
}

/// hd-writer U4: with only a hard disk attached (the card in slot 7, no
/// floppy), the agent saves a program it wrote to /HD1, the root, and
/// imports it; the partition holds it, check() clean.
#[test]
fn an_agent_saves_and_imports_a_program_on_the_hard_disk() {
    use honeycrisp::prodos::{build, check, Node, Volume};
    let Ok(card_rom) = std::fs::read("roms/341-0437-A.bin") else {
        honeycrisp::machine::gate_missing("roms/341-0437-A.bin");
        return;
    };
    let hd1 = build(&[Node::File("a.txt".into(), b"a\n".to_vec())], "HD1", 8192).unwrap();
    let mut r = Repl::boot().unwrap();
    r.m.fit_scsi(7, card_rom, vec![(0, honeycrisp::scsi::apm::from_volumes(&[hd1]).unwrap())]).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [exec("import os\nprint(os.listdir('/'))"), exec("src = 'def twice(n):\\n    return n * 2\\n'\nsave('mine', src)"),
        exec("import mine\nprint(mine.twice(21))")].into_iter().map(Event::Propose).collect(), answer: b"".to_vec(), seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 20000, |_| results(&seen).len() >= 3);
    let res = results(&seen);
    let er = |seq: u16| ExecResult::decode(&res.iter().find(|x| x.0 == seq).unwrap().2).unwrap();
    let out = |seq: u16| { let e = er(seq); assert_eq!(e.error, b"", "{seq}: {e:?}"); String::from_utf8(e.output).unwrap() };
    assert_eq!(out(1), "['a.txt']\n", "/HD1 is the root");
    assert_eq!(out(2), "");
    assert_eq!(out(3), "42\n");
    let img = r.m.scsi_mut().unwrap().save(0).unwrap().unwrap();
    let p = honeycrisp::scsi::apm::partitions(&img).into_iter().find(|p| p.name == "HD1").unwrap();
    let vol = &img[p.start as usize * 512..(p.start + p.size) as usize * 512];
    assert!(check(vol).ok());
    let v = Volume::new(vol);
    assert_eq!(v.read(&v.lookup("mine.py").unwrap()), b"def twice(n):\r    return n * 2\r");
}

/// Maddy, 2026-10-18: a session that ended in super hi-res left her
/// looking at graphics, not the prompt or how to run what the agent made.
/// Whatever mode the agent left, its hand-back is on the text screen: the
/// final words, then >>>.
#[test]
fn an_agent_hands_back_on_the_text_screen() {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [Event::Propose(exec("import iigs\niigs.shr(320)\niigs.fill(0, 0, 319, 199, 3)")),
        Event::Tokens { text: b"Made it. Run it: import art".to_vec(), last: true }].into_iter().collect(),
        answer: b"".to_vec(), seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.type_line("pythia().agent('draw')");
    run_until(&mut r, 20000, |r| screen(&r.m).iter().any(|l| l.contains("Run it: import art")));
    r.frames(30);
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "super hi-res is off");
    assert!(r.m.sys.video.text, "the text screen is showing");
    let s = screen(&r.m);
    let at = s.iter().position(|l| l.contains("Run it: import art")).unwrap();
    assert!(s[at + 1..].iter().any(|l| l.starts_with(">>>")), "{}", s.join("\n"));
}

/// The same through serve(), the driver the desktop's and the page's
/// Palimpsest sessions run.
#[test]
fn a_served_session_hands_back_on_the_text_screen() {
    let mut r = Repl::boot().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Script { out: [Event::Propose(exec("import iigs\niigs.shr(320)")),
        Event::Tokens { text: b"Run it: import art".to_vec(), last: true }].into_iter().collect(),
        answer: b"".to_vec(), seen: seen.clone() };
    r.m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(script)))).unwrap();
    r.type_line("pythia().serve()");
    run_until(&mut r, 20000, |r| screen(&r.m).iter().any(|l| l.contains("Run it: import art")));
    r.frames(30);
    assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "super hi-res is off");
    assert!(r.m.sys.video.text, "the text screen is showing");
}

/// Track reads (trackread, lead's RAM ruling): bank $00 $7000-$910A, the
/// disk reader's track buffer and its state, is nobody else's. Filled with a pattern
/// after boot, it survives an agent's session (compiles, a collection-
/// heavy loop, super hi-res drawing), the sprite demo and the show3200
/// demo (bank $01's scratch, SHR shadowing) and hi-res: nothing but the
/// disk reader writes there.
#[test]
fn bank_00_7000_to_910a_is_written_by_nothing_but_the_disk_reader() {
    const LO: usize = 0x7000;
    const HI: usize = 0x910B;
    let pattern = |i: usize| (i * 7 + 3) as u8;
    let (mut r, seen, _audit) = driving(vec![
        exec("l = [str(i) * 3 for i in range(3000)]\nd = {s: len(s) for s in l}\nl = None"),
        exec("def f(n):\n    return [f(n - 1), n] if n else []\nx = [f(40) for i in range(30)]"),
        exec("import iigs\niigs.shr(320)\nfor i in range(16):\n    iigs.fill(i * 10, i * 6, i * 10 + 9, i * 6 + 5, i)\niigs.text()"),
    ], "k = 1");
    for i in LO..HI {
        r.m.sys.mem.fast[i] = pattern(i);
    }
    r.type_line("pythia().serve()");
    run_until(&mut r, 6000, |_| results(&seen).len() >= 3);
    assert!(results(&seen).iter().all(|x| x.1 == 0), "{:?}", results(&seen));
    let src = include_str!("../examples/sprites.py").replace("UPDATES = 600 ", "UPDATES = 60 ");
    let mut r2 = Repl::boot().unwrap();
    for i in LO..HI {
        r2.m.sys.mem.fast[i] = pattern(i);
    }
    r2.load_program(&src).unwrap();
    r2.exec("run()", 3000).unwrap();
    r2.load_program(include_str!("../examples/show3200.py")).unwrap();
    r2.type_line("run()");
    run_until(&mut r2, 6000, |r| String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("any key ends it"));
    r2.frames(120); // (show3200 running: its pushes through bank $01)
    r2.press(b' ');
    r2.exec("", 600).unwrap();
    r2.exec("import iigs; iigs.hgr() if hasattr(iigs, 'hgr') else None; iigs.text()", 600).unwrap();
    for (m, who) in [(&r.m, "the agent's session"), (&r2.m, "the demos")] {
        let bad: Vec<usize> = (LO..HI).filter(|&i| m.sys.mem.fast[i] != pattern(i)).collect();
        assert!(bad.is_empty(), "{who} wrote {} bytes of $00:7000-910A, first ${:04X}", bad.len(), bad[0]);
    }
}

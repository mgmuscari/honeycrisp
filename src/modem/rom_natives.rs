//! Threadsnake's serial native (U7: rom/threadsnake/serial.s), driven
//! from the REPL against the modem on channel A with a loopback line.

use crate::modem::{Loopback, Modem};
use crate::threadsnake::Repl;

fn repl() -> Repl {
    let mut r = Repl::boot().unwrap();
    r.m.sys.modem = Some(Modem::new(Box::new(Loopback::default())));
    r.exec("import iigs", 200).unwrap();
    r
}

/// Run `code` and return what it printed.
fn run(r: &mut Repl, code: &str) -> String {
    r.exec(code, 2000).unwrap().text
}

#[test]
fn serial_talks_to_the_modem() {
    let mut r = repl();
    assert_eq!(run(&mut r, "print(repr(iigs.serial('AT\\r', 0, 0)))"), "''\n", "n = 0: send only");
    assert_eq!(run(&mut r, "print(repr(iigs.serial('', 100, 60)))"), "'AT\\r\\r\\nOK\\r\\n'\n", "echo, then the result");
    let c = run(&mut r, "print(repr(iigs.serial(bytearray('ATE0DT127.0.0.1:7\\r'), 100, 60)))");
    assert!(c.starts_with("'ATE0DT127.0.0.1:7\\r\\r\\nCONNECT "), "send, then read: {c}");
    assert_eq!(run(&mut r, "print(repr(iigs.serial('hello, world', 5, 60)), repr(iigs.serial('', 100, 60)))"), "'hello' ', world'\n", "at most n; the rest next time");
}

#[test]
fn serial_waits_ticks_for_the_first_byte() {
    let mut r = repl();
    let o = run(&mut r, "t = iigs.ticks(); s = iigs.serial('', 10, 30); print(repr(s), iigs.ticks() - t)");
    let (s, t) = o.trim().split_once(' ').unwrap();
    assert_eq!(s, "''", "nothing came");
    let t: u32 = t.parse().unwrap();
    assert!((30..=32).contains(&t), "waited {t} ticks");
    assert_eq!(run(&mut r, "print(repr(iigs.serial('', 10, 0)))"), "''\n", "0: just a look");
}

#[test]
fn serial_returns_at_most_256() {
    let mut r = repl();
    run(&mut r, "iigs.serial('ATE0DT127.0.0.1:7\\r', 100, 60)");
    run(&mut r, "iigs.serial('x' * 300, 0, 0)");
    assert_eq!(run(&mut r, "a = iigs.serial('', 1000, 120); b = iigs.serial('', 1000, 120); print(len(a), len(b))"), "256 44\n");
}

#[test]
fn serial_refuses_bad_arguments() {
    let mut r = repl();
    for (code, want) in [
        ("iigs.serial(5, 0, 0)", "TypeError"),
        ("iigs.serial(None, 0, 0)", "TypeError"),
        ("iigs.serial()", "TypeError"),
        ("iigs.serial('', -1, 1)", "ValueError"),
        ("iigs.serial('', 1, -1)", "ValueError"),
        ("iigs.serial('', 1, 32768)", "ValueError"),
        ("iigs.serial('', 1)", "TypeError"),
        ("iigs.serial('', 'a', 1)", "TypeError"),
    ] {
        let o = run(&mut r, code);
        assert!(o.contains(want), "{code}: {o:?}");
    }
}

#[test]
fn ctrl_c_stops_a_waiting_read() {
    let mut r = repl();
    r.sync();
    r.type_line("iigs.serial('', 10, 30000)");
    r.frames(20);
    let waiting = crate::threadsnake::screen(&r.m);
    assert!(!waiting.iter().any(|l| l.trim_end() == ">>>"), "still reading after 20 frames: {waiting:#?}");
    r.press(3);
    r.frames(5);
    let o = r.exec("print('next')", 100).unwrap();
    assert!(o.text.contains("KeyboardInterrupt"), "{:?}", o.text);
    assert!(o.text.ends_with("next\n"), "{:?}", o.text);
}

/// No modem on the machine: the port is silent, a read times out, a
/// write goes nowhere (the SCC still shifts it out).
#[test]
fn without_a_modem_a_read_times_out() {
    let mut r = Repl::boot().unwrap();
    r.exec("import iigs", 200).unwrap();
    assert_eq!(r.exec("print(repr(iigs.serial('AT\\r', 10, 10)))", 600).unwrap().text, "''\n");
}

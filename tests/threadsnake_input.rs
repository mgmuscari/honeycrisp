//! input(): a line from the keyboard or the type-ahead queue, as CPython's,
//! with its prompt written first. It never attaches (docs/design/
//! pythia-palimpsest.md, mailbox #65); the agent's exec gets EOFError (in
//! tests/threadsnake_pythia.rs, with the other exec rules).

use honeycrisp::threadsnake::{screen, Repl};

/// Run `src`, which is waiting for input once it has had some frames.
fn running(src: &str) -> Repl {
    let mut r = Repl::boot().unwrap();
    r.load_program(src).unwrap();
    r.type_line("run()");
    r.frames(60);
    r
}

fn show(r: &mut Repl, expr: &str) -> String {
    r.frames(60);
    let out = r.exec(&format!("print(repr({expr}))"), 2000).unwrap().text;
    let last = out.lines().last().unwrap_or("");
    last.rsplit(">>> ").next().unwrap().to_string()
}

/// The screen's lines, without trailing blanks or the cursor.
fn shown(r: &Repl) -> Vec<String> {
    screen(&r.m).iter().map(|l| l.trim_end().trim_end_matches('`').trim_end().to_string()).collect()
}

#[test]
fn input_returns_the_line_without_its_return() {
    let mut r = running("x = input()\n");
    r.type_line("hello there");
    assert_eq!(show(&mut r, "x"), "'hello there'");
}

#[test]
fn an_empty_line_is_an_empty_str() {
    let mut r = running("x = input()\n");
    r.type_line("");
    assert_eq!(show(&mut r, "x"), "''");
}

#[test]
fn the_prompt_is_written_first_with_no_newline_and_the_answer_follows_it() {
    let mut r = running("x = input('Name? ')\n");
    assert!(shown(&r).iter().any(|l| l == "Name?"), "{:?}", shown(&r));
    r.type_line("Ada");
    r.frames(10);
    assert!(shown(&r).iter().any(|l| l == "Name? Ada"), "{:?}", shown(&r));
    assert_eq!(show(&mut r, "x"), "'Ada'");
}

#[test]
fn a_prompt_is_strd_as_print_does_even_an_instances() {
    let mut r = running("class P:\n    def __str__(self):\n        return 'obj> '\na = input(42)\nb = input(P())\n");
    r.type_line("1");
    r.frames(30);
    r.type_line("2");
    r.frames(10);
    let s = shown(&r);
    assert!(s.iter().any(|l| l == "421"), "{s:?}");
    assert!(s.iter().any(|l| l == "obj> 2"), "{s:?}");
    assert_eq!(show(&mut r, "(a, b)"), "('1', '2')");
}

#[test]
fn a_second_argument_is_cpythons_type_error() {
    let mut r = Repl::boot().unwrap();
    let out = r.exec("input('a', 'b')", 2000).unwrap().text;
    assert!(out.ends_with("TypeError: input expected at most 1 argument, got 2\n"), "{out}");
}

#[test]
fn the_real_keyboard_answers_and_delete_edits() {
    let mut r = running("x = input()\n");
    for c in "abx\x08c\r".bytes() {
        r.m.sys.adb.key_down(c);
        r.frames(3);
        r.m.sys.adb.key_up();
        r.frames(3);
    }
    assert_eq!(show(&mut r, "x"), "'abc'");
}

#[test]
fn ctrl_c_is_a_keyboard_interrupt_a_program_can_catch() {
    let mut r = running("try:\n    x = input()\nexcept KeyboardInterrupt:\n    x = 'caught'\n");
    r.m.sys.adb.key_down(3);
    r.frames(3);
    r.m.sys.adb.key_up();
    assert_eq!(show(&mut r, "x"), "'caught'");
}

/// An answer is the program's, and may be private: >>>'s history keeps
/// statements only.
#[test]
fn an_answer_stays_out_of_the_history() {
    let mut r = running("x = input()\n");
    r.type_line("swordfish");
    r.frames(60);
    r.press(11); // up, at >>>: the newest line kept
    r.frames(10);
    let s = shown(&r);
    let last = s.iter().rev().find(|l| !l.is_empty()).unwrap();
    assert_eq!(last, ">>> run()", "{s:?}");
}

/// As at >>>: past the line buffer the rest is drained through its Return,
/// so no tail is read by the next input(), and the error says why.
#[test]
fn an_overlong_line_is_an_error_and_leaves_no_tail() {
    let mut r = running("try:\n    x = input()\nexcept ValueError as e:\n    x = str(e)\ny = input()\n");
    r.type_line(&"z".repeat(300));
    r.frames(30);
    r.type_line("next");
    assert_eq!(show(&mut r, "x"), "'input line too long (more than 253 characters)'");
    assert_eq!(show(&mut r, "y"), "'next'");
}

#[test]
fn the_longest_line_fits() {
    let mut r = running("x = input()\n");
    r.type_line(&"z".repeat(253));
    assert_eq!(show(&mut r, "len(x)"), "253");
}

/// The line's keys are the line's; the capture goes on after it.
#[test]
fn input_takes_its_keys_from_events_capture_and_the_capture_goes_on() {
    let mut r = running("import iigs\niigs.events(True)\nx = input()\nwhile not iigs.wait(60):\n    pass\ne = iigs.events()\n");
    r.type_line("typed");
    r.frames(30);
    r.press(b'Q');
    assert_eq!(show(&mut r, "x"), "'typed'");
    assert_eq!(show(&mut r, "e"), "[('key', 81, 0)]");
}

/// Capture on, keys landing at every point in a frame: none is taken by the
/// frame routine's capture. (Leaving capture on through the read loses about
/// 0.7% of them, only at some phases: hence the sweep.)
#[test]
fn no_key_of_a_line_goes_to_the_capture_at_any_phase() {
    let mut r = running("import iigs\niigs.events(True)\nn = 0\ne = []\ntry:\n    while True:\n        n += len(input())\n        e += iigs.events()\nexcept KeyboardInterrupt:\n    pass\n");
    r.frames(200);
    let key = |r: &mut Repl, k: u8, after: u64| {
        r.m.sys.adb.key_down(k);
        r.frames(2);
        r.m.sys.adb.key_up();
        r.frames(after);
    };
    for i in 0..3000 {
        for _ in 0..(i * 37) % 20000 {
            r.m.cpu.step(&mut r.m.sys);
        }
        key(&mut r, b'a', 1);
        if i % 100 == 99 {
            key(&mut r, 13, 3);
        }
    }
    key(&mut r, 3, 60);
    assert_eq!(show(&mut r, "(n, len(e))"), "(3000, 0)");
}

/// As the manual says: up recalls >>>'s lines, into the answer.
#[test]
fn up_recalls_a_statement_into_the_answer() {
    let mut r = running("x = input()\n");
    r.press(11);
    r.type_line("");
    assert_eq!(show(&mut r, "x"), "'run()'");
}

// ---- iigs.key (docs/design/agent-live-keys.md 7) ---------------------------

fn tap(r: &mut Repl, k: u8) {
    r.m.sys.adb.key_down(k);
    r.frames(3);
    r.m.sys.adb.key_up();
    r.frames(3);
}

#[test]
fn key_is_none_with_no_key_waiting() {
    let mut r = running("import iigs\nx = iigs.key()\n");
    assert_eq!(show(&mut r, "x"), "None");
}

#[test]
fn key_reads_the_keyboard_and_the_queue() {
    let mut r = running("import iigs\na = iigs.key(True)\nb = iigs.key(True)\n");
    tap(&mut r, b'A');
    r.press(b'B');
    assert_eq!(show(&mut r, "(a, b)"), "(65, 66)");
}

#[test]
fn key_takes_one_key_and_clears_its_strobe() {
    let mut r = running("import iigs\nk = iigs.key(True)\nafter = peek(0xC000) < 128\nnone = iigs.key()\n");
    tap(&mut r, b'A');
    assert_eq!(show(&mut r, "(k, after, none)"), "(65, True, None)");
}

#[test]
fn key_gives_codes_as_the_manual_says() {
    let mut r = running("import iigs\ns = [iigs.key(True) for i in range(3)]\n");
    r.frames(200); // (its import takes a while)
    for k in [13, 27, 8] {
        tap(&mut r, k);
    }
    assert_eq!(show(&mut r, "s"), "[13, 27, 8]");
}

#[test]
fn ctrl_c_in_a_waiting_key_is_a_keyboard_interrupt() {
    let mut r = running("import iigs\ntry:\n    x = iigs.key(True)\nexcept KeyboardInterrupt:\n    x = 'caught'\n");
    r.frames(200); // (its import takes a while)
    tap(&mut r, 3);
    assert_eq!(show(&mut r, "x"), "'caught'");
}

/// Ctrl-C is vm_poll's even at a queue's head, and a key() that isn't waiting
/// doesn't eat it.
#[test]
fn key_leaves_a_ctrl_c_in_the_queue_for_the_poll() {
    let mut r = running("import iigs\ntry:\n    while True:\n        iigs.key()\nexcept KeyboardInterrupt:\n    x = 'caught'\n");
    r.frames(200); // (its import takes a while)
    r.press(3);
    assert_eq!(show(&mut r, "x"), "'caught'");
}

#[test]
fn key_is_none_while_events_capture_and_key_true_says_why() {
    let mut r = running("import iigs\niigs.events(True)\nx = iigs.key()\ntry:\n    iigs.key(True)\nexcept RuntimeError as e:\n    y = str(e)\n");
    assert_eq!(show(&mut r, "x"), "None");
    assert_eq!(show(&mut r, "y"), "'iigs.events has the keys: key(True) would never return'");
}

#[test]
fn key_takes_at_most_one_argument() {
    let mut r = Repl::boot().unwrap();
    let out = r.exec("import iigs; iigs.key(True, 1)", 2000).unwrap().text;
    assert!(out.ends_with("TypeError: key expected at most 1 argument, got 2\n") || out.contains("TypeError"), "{out}");
}

#[test]
fn key_has_a_help_line() {
    let mut r = Repl::boot().unwrap();
    let out = r.exec("import iigs; help(iigs.key)", 2000).unwrap().text;
    assert!(out.contains("key(wait=False, /)"), "{out}");
}

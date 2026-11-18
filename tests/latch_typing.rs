//! Typing at >>> through the keyboard latch, as the web page's KeyFeeder
//! does (the manual's Type It, a phone's burst): a key goes in only once
//! the guest has read the last, then the frame runs. Every key must arrive,
//! doubled letters included (Maddy, 2026-11-18: `iigs.text()` came out as
//! `igs.text()`).
use honeycrisp::threadsnake::Repl;

/// Type `text` the page's way and return what Threadsnake echoed on serial.
fn latch_type(r: &mut Repl, text: &str, settle: u64) -> String {
    r.sync();
    let start = r.m.sys.scc.b.tx.len();
    let mut q: std::collections::VecDeque<u8> = text.bytes().collect();
    let mut frames = 0;
    while !q.is_empty() && frames < 2000 {
        if r.m.sys.adb.kbd & 0x80 == 0 {
            let b = q.pop_front().unwrap();
            r.m.sys.adb.key_down(b);
            r.m.sys.adb.key_up();
        }
        r.m.run_frame();
        frames += 1;
    }
    assert!(q.is_empty(), "keys left unread after {frames} frames");
    r.frames(settle);
    String::from_utf8_lossy(&r.m.sys.scc.b.tx[start..]).replace('\r', "\n")
}

#[test]
fn doubled_letters_all_arrive() {
    let mut r = Repl::boot().unwrap();
    let out = latch_type(&mut r, "print('iigs' + 'oo' + 'zzz')\r", 60);
    assert!(out.contains("iigsoozzz"), "echo/output: {out:?}");
}

#[test]
fn a_typed_block_arrives_whole() {
    let mut r = Repl::boot().unwrap();
    let out = latch_type(&mut r, "for i in range(3):\r    print('aa', i)\r\r", 120);
    for want in ["aa 0", "aa 1", "aa 2"] {
        assert!(out.contains(want), "{want} missing: {out:?}");
    }
}

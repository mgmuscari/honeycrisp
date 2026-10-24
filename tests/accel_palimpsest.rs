//! Accelerators U8/U9 (mailbox #35, #36): a ZipGS accelerates Palimpsest.
//! Threadsnake times its own loop with iigs.ticks() (VBL frames), so
//! typing doesn't count. Built-in ROM: no files needed.

use honeycrisp::machine::Machine;

fn typ(m: &mut Machine, s: &str) {
    for &b in s.as_bytes() {
        for _ in 0..600 { if m.sys.adb.kbd & 0x80 == 0 { break; } m.run_frame(); }
        m.sys.adb.key_down(b);
        m.sys.adb.key_up();
        for _ in 0..3 { m.run_frame(); }
    }
}

fn rows(m: &Machine) -> Vec<String> {
    (0..24).map(|r| {
        let b = honeycrisp::video::text_addr(false, r);
        m.sys.mem.slow[b..b + 40].iter().map(|&c| { let c = c & 0x7F; (if c < 0x20 { c + 0x40 } else { c }) as char }).collect::<String>().trim().to_string()
    }).collect()
}

/// VBL ticks a 4000-iteration loop takes on Palimpsest with `accel`.
fn loop_ticks(accel: &str) -> u32 {
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.set_accel(honeycrisp::accel::from_spec(accel).unwrap());
    for _ in 0..300 { m.run_frame(); }
    typ(&mut m, "import iigs\r");
    for _ in 0..120 { m.run_frame(); }
    typ(&mut m, "def f():\r    t=iigs.ticks()\r    for i in range(4000): n=i*3\r    return iigs.ticks()-t\r\r");
    for _ in 0..120 { m.run_frame(); }
    typ(&mut m, "f()\r");
    for _ in 0..900 { m.run_frame(); }
    let r = rows(&m);
    let i = r.iter().rposition(|l| l == ">>> f()").expect("f() typed");
    r[i + 1].parse().unwrap_or_else(|_| panic!("f()'s result: {:?}", &r[i..]))
}

/// U8: with the counter delay off, nothing in Palimpsest's loop holds the
/// card at bus speed. 16 MHz 64K: 252 ticks stock, 75 with the Zip
/// (3.4x; the VM's $C000/$C02E polls are still 1 MHz cycles).
#[test]
fn a_zip_without_the_counter_delay_accelerates_palimpsest() {
    let stock = loop_ticks("none");
    let zip = loop_ticks("zip:16:64:nocounter");
    eprintln!("Palimpsest loop: stock {stock} ticks, ZipGS 16:64 nocounter {zip} ({:.2}x)", stock as f64 / zip as f64);
    assert!(stock as f64 / zip as f64 >= 3.0);
}

/// U9: Palimpsest's frame clock no longer reads the beam counter ($C02E, a
/// counter-delay trigger), so a Zip at its default switches accelerates it.
#[test]
fn a_zip_at_its_default_switches_accelerates_palimpsest() {
    let stock = loop_ticks("none");
    let zip = loop_ticks("zip:16:64");
    eprintln!("Palimpsest loop: stock {stock} ticks, ZipGS 16:64 {zip} ({:.2}x)", stock as f64 / zip as f64);
    assert!(stock as f64 / zip as f64 >= 3.0);
}

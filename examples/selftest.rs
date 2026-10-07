//! Run the ROM's built-in self-test (Control-Command-Option-Reset), optionally
//! on a broken board, and print what it says.
//! usage: selftest ROM [BOARD.json] [SECONDS] [OUT.png]
use honeycrisp::adb::modkey::*;
use honeycrisp::machine::{normalize_rom, Machine};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    if let Some(p) = a.get(2).filter(|p| !p.is_empty() && *p != "-") {
        let prof = honeycrisp::board::Profile::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
        m.sys.set_board(&prof);
    }
    let secs: u64 = a.get(3).map_or(60, |s| s.parse().unwrap());
    for _ in 0..120 { m.run_frame(); }
    m.sys.adb.modifiers = CONTROL | COMMAND | OPTION;
    m.reset();
    for _ in 0..30 { m.run_frame(); }
    m.sys.adb.modifiers = 0;
    let mut last = String::new();
    for f in 0..secs * 60 {
        m.run_frame();
        if f % 60 == 59 {
            let rows: Vec<String> = (0..24).map(|r| {
                let b = honeycrisp::video::text_addr(false, r);
                m.sys.mem.slow[b..b + 40].iter().map(|&c| { let c = c & 0x7F; (if c < 0x20 { c + 0x40 } else { c }) as char }).collect::<String>().trim_end().to_string()
            }).filter(|l| !l.is_empty()).collect();
            let text = rows.join(" | ");
            if text != last { println!("t={:>3}s: {text}", (f + 1) / 60); last = text; }
        }
    }
    if let Some(out) = a.get(4) {
        let fb = &m.sys.fb;
        let f = std::fs::File::create(out).unwrap();
        let mut e = png::Encoder::new(f, honeycrisp::video::FB_W as u32, honeycrisp::video::FB_H as u32);
        e.set_color(png::ColorType::Rgb);
        let data: Vec<u8> = fb.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        e.write_header().unwrap().write_image_data(&data).unwrap();
    }
}

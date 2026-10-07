//! Debug aid: boot GS/OS, move the mouse, click, and save before/after PNGs.
//! cargo run --release --example mouse -- ROM DISK OUTDIR
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::video::{FB_H, FB_W};

fn save(path: &str, fb: &[u32]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), FB_W as u32, FB_H as u32);
    e.set_color(png::ColorType::Rgb);
    let mut w = e.write_header().unwrap();
    let d: Vec<u8> = fb.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    w.write_image_data(&d).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    for _ in 0..8000 { m.run_frame(); }
    save(&format!("{}/m0.png", a[3]), &m.sys.fb);
    for _ in 0..60 { m.sys.adb.mouse_move(4, 2, false); m.run_frame(); }
    for _ in 0..30 { m.run_frame(); }
    save(&format!("{}/m1.png", a[3]), &m.sys.fb);
    // Click on the menu bar: move up-left to "File", press and hold.
    for _ in 0..60 { m.sys.adb.mouse_move(-3, -3, false); m.run_frame(); }
    for _ in 0..20 { m.sys.adb.mouse_move(0, 0, true); m.run_frame(); }
    save(&format!("{}/m2.png", a[3]), &m.sys.fb);
    for _ in 0..5 { m.sys.adb.mouse_move(0, 0, false); m.run_frame(); }
}

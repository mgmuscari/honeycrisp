//! Scripted session: boot a disk, then drive the mouse and keyboard from a
//! script and save screenshots (the active area, scanlines doubled).
//! cargo run --release --example tour -- ROM DISK [DISK2] OUTDIR 'SCRIPT'
//!
//! SCRIPT is `;`-separated commands; coordinates are super hi-res pixels
//! (640 mode: 0-639 x 0-199):
//!   wait N           run N frames
//!   move X Y         steer the pointer there (button up)
//!   down / up        press / release the button where the pointer is
//!   click X Y        move, press, release
//!   dclick X Y       double click
//!   drag X Y         with the button down, move there
//!   key TEXT         type TEXT (\n = Return)
//!   cmd C            Open-Apple + C
//!   shot NAME        save OUTDIR/NAME.png
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::video::{ACTIVE_H, ACTIVE_W, BORDER_X, BORDER_Y, FB_W};

fn save(path: &str, fb: &[u32]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), ACTIVE_W as u32, 2 * ACTIVE_H as u32);
    e.set_color(png::ColorType::Rgb);
    let mut w = e.write_header().unwrap();
    let mut d = Vec::with_capacity(ACTIVE_W * ACTIVE_H * 6);
    for y in 0..ACTIVE_H {
        let row = &fb[(BORDER_Y + y) * FB_W + BORDER_X..][..ACTIVE_W];
        for _ in 0..2 {
            d.extend(row.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        }
    }
    w.write_image_data(&d).unwrap();
}

/// Steer the pointer to SHR (x, y) with the button as given, then let it settle.
fn steer(m: &mut Machine, x: i32, y: i32, button: bool) {
    for _ in 0..40 {
        m.mouse_to(BORDER_X as i32 + x, BORDER_Y as i32 + y, button);
        m.run_frame();
        if m.guest_pointer() == Some((x as u16, y as u16)) && m.sys.adb.mouse_idle() { break; }
    }
    for _ in 0..4 { m.mouse_to(BORDER_X as i32 + x, BORDER_Y as i32 + y, button); m.run_frame(); }
}

fn press(m: &mut Machine, button: bool) {
    let (x, y) = m.guest_pointer().map_or((0, 0), |(x, y)| (x as i32, y as i32));
    steer(m, x, y, button);
}

fn key(m: &mut Machine, c: u8) {
    m.sys.adb.key_down(c);
    m.sys.adb.key_up();
    for _ in 0..4 { m.run_frame(); }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rom, disks, out, script) = match a.len() {
        4 => (&a[0], vec![&a[1]], &a[2], &a[3]),
        5 => (&a[0], vec![&a[1], &a[2]], &a[3], &a[4]),
        _ => panic!("usage: tour ROM DISK [DISK2] OUTDIR 'SCRIPT'"),
    };
    let mut m = Machine::new(normalize_rom(std::fs::read(rom).unwrap()), 18);
    for (i, d) in disks.iter().enumerate() {
        m.insert_disk(i, &std::fs::read(d).unwrap(), d).unwrap();
    }
    std::fs::create_dir_all(out).unwrap();
    for cmd in script.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        let (op, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        let n: Vec<i32> = rest.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        match op {
            "wait" => for _ in 0..n[0] { m.run_frame(); },
            "move" => steer(&mut m, n[0], n[1], false),
            "down" => press(&mut m, true),
            "up" => press(&mut m, false),
            "click" => { steer(&mut m, n[0], n[1], false); press(&mut m, true); press(&mut m, false); }
            "dclick" => {
                steer(&mut m, n[0], n[1], false);
                for _ in 0..2 { m.sys.adb.mouse_move(0, 0, true); for _ in 0..3 { m.run_frame(); } m.sys.adb.mouse_move(0, 0, false); for _ in 0..3 { m.run_frame(); } }
            }
            "drag" => steer(&mut m, n[0], n[1], true),
            "key" => for c in rest.replace("\\n", "\r").bytes() { key(&mut m, c) },
            "cmd" => {
                m.sys.adb.modifiers = honeycrisp::adb::modkey::COMMAND;
                key(&mut m, rest.as_bytes()[0]);
                for _ in 0..10 { m.run_frame(); }
                m.sys.adb.modifiers = 0;
            }
            "shot" => { save(&format!("{out}/{rest}.png"), &m.sys.fb); eprintln!("shot {rest}"); }
            _ => panic!("unknown command {cmd:?}"),
        }
    }
}

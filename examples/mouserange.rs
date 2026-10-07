//! Debug aid: drive the GS/OS pointer to the corners and read its position.
use honeycrisp::machine::{normalize_rom, Machine};

fn pos(m: &Machine) -> (u16, u16) {
    let f = &m.sys.mem.fast;
    (u16::from_le_bytes([f[0x047C], f[0x057C]]), u16::from_le_bytes([f[0x04FC], f[0x05FC]]))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    for _ in 0..8000 { m.run_frame(); }
    println!("start {:?}", pos(&m));
    for (dx, dy, label) in [(40, 40, "far +x +y"), (-40, -40, "far -x -y"), (5, 0, "fast +x x60")] {
        for _ in 0..60 { m.sys.adb.mouse_move(dx, dy, false); m.run_frame(); }
        for _ in 0..5 { m.run_frame(); }
        println!("{label}: {:?}", pos(&m));
    }
    // Acceleration probe: from the corner, 10 frames of +k counts each.
    for k in [1, 2, 4, 8, 16] {
        for _ in 0..80 { m.sys.adb.mouse_move(-40, 0, false); m.run_frame(); }
        let x0 = pos(&m).0;
        for _ in 0..10 { m.sys.adb.mouse_move(k, 0, false); m.run_frame(); }
        for _ in 0..5 { m.run_frame(); }
        println!("10 x +{k}: moved {}", pos(&m).0 as i32 - x0 as i32);
    }
}

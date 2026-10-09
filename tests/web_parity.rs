//! The native half of the web parity check (scripts/web-parity.mjs): run
//! Palimpsest for 600 frames with the clock at 0, as the wasm build does,
//! and leave the frame's hash every 60 frames, and a hash of every audio
//! sample's bits, for the script to compare.

use honeycrisp::machine::{normalize_rom, Machine};

#[test]
fn palimpsest_600_frames_hash() {
    let rom = honeycrisp::rom::image().unwrap();
    // As the web Emulator builds it: 1152 KB of RAM, clock at 0.
    let mut m = Machine::new(normalize_rom(rom), 1152 / 64);
    m.sys.rtc.set_unix_time(0);
    let (mut frames, mut audio) = (Vec::new(), 0x811C_9DC5u32);
    for i in 1..=600 {
        m.run_frame();
        for s in m.sys.sound.samples.drain(..) {
            audio = s.to_bits().to_le_bytes().iter().fold(audio, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193));
        }
        if i % 60 == 0 { frames.push(format!("{:08x}", honeycrisp::frontend::fb_hash(&m.sys.fb))); }
    }
    let distinct: std::collections::HashSet<_> = frames.iter().collect();
    assert!(distinct.len() > 1, "the screen never changes: the check would prove nothing");
    let out = format!("{} audio {audio:08x}\n", frames.join(" "));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("parity-hash.txt"), &out).unwrap();
    eprint!("native {out}");
}

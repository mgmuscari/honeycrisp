//! Debug aid: boot headless and write the audio output to a WAV file,
//! plus a per-second log of which DOC oscillators were running.
//! cargo run --release --example wav -- ROM DISK FRAMES OUT.wav
use honeycrisp::machine::{normalize_rom, Machine};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    let frames: u64 = a[3].parse().unwrap();
    let mut all: Vec<f32> = vec![];
    // KEYS typed from KEYS_AT frames on, one every 30 frames; \n = Return.
    let mut keys: Vec<u8> = std::env::var("KEYS").unwrap_or_default().replace("\\n", "\r").bytes().rev().collect();
    let keys_at: u64 = std::env::var("KEYS_AT").ok().map_or(6000, |v| v.parse().unwrap());
    let mut spk = 0u64;
    m.sys.io_log = Some(Vec::new());
    for f in 0..frames {
        if f >= keys_at && f % 30 == 0 {
            if let Some(k) = keys.pop() { m.sys.adb.key_down(k); m.sys.adb.key_up(); }
        }
        m.run_frame();
        all.extend(m.sys.sound.samples.drain(..));
        spk += m.sys.io_log.as_mut().unwrap().drain(..).filter(|e| e.0 == 0xC030).count() as u64;
        if f % 120 == 119 {
            let running: Vec<String> = m.sys.sound.osc.iter().enumerate()
                .filter(|(_, o)| o.ctrl & 1 == 0)
                .map(|(i, o)| format!("{i}:f{:04X}v{:02X}p{:02X}", o.freq, o.vol, o.ptr)).collect();
            if running.is_empty() && spk == 0 { spk = 0; continue; }
            eprintln!("t={:>5.1}s spk_toggles={spk} doc_enabled={} running=[{}]", (f + 1) as f32 / 60.0, m.sys.sound.enabled, running.join(" "));
            spk = 0;
        }
    }
    let mut w = std::fs::File::create(&a[4]).unwrap();
    let n = all.len() as u32;
    let rate = honeycrisp::sound::OUT_RATE;
    w.write_all(b"RIFF").unwrap(); w.write_all(&(36 + n * 2).to_le_bytes()).unwrap();
    w.write_all(b"WAVEfmt ").unwrap(); w.write_all(&16u32.to_le_bytes()).unwrap();
    w.write_all(&1u16.to_le_bytes()).unwrap(); w.write_all(&1u16.to_le_bytes()).unwrap();
    w.write_all(&rate.to_le_bytes()).unwrap(); w.write_all(&(rate * 2).to_le_bytes()).unwrap();
    w.write_all(&2u16.to_le_bytes()).unwrap(); w.write_all(&16u16.to_le_bytes()).unwrap();
    w.write_all(b"data").unwrap(); w.write_all(&(n * 2).to_le_bytes()).unwrap();
    for s in all { w.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).unwrap(); }
}

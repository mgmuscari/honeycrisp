//! The parity check: one driver, run natively (web/tests/parity.rs) and as
//! wasm under node (scripts/web-parity.mjs). The two reports must match
//! byte for byte; a difference is a target-dependent core, a bug.

use crate::Emulator;

const FRAMES: u32 = 7200;
/// A thermal joint on a VGC output bit, at full strength: it opens as the
/// board warms, through `exp`, against a hard threshold.
const BOARD: &str = r#"{ "version": 1, "name": "parity", "faults": [
    { "part": "vgc_rgb", "channel": "blue", "bit": 3, "strength": 2.0, "contact": "thermal" } ] }"#;

fn fnv(h: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(h, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Palimpsest for two minutes (the joint first opens near one) with every float path busy: a non-default
/// monitor, a failing tube, all CRT and audio faults, a warming thermal
/// joint. Hashes the framebuffer and the monitor's picture every 60 frames,
/// every audio sample's bits, and the core's float functions over a sweep.
/// Palimpsest beeps at boot (its prompt ignores Control-G), and the report
/// refuses to pass unless that beep stands above the hiss.
pub fn report() -> Result<String, String> {
    let mut e = Emulator::new(None, 1152, 0.0)?;
    e.set_monitor("composite")?;
    e.set_age("failing")?;
    e.set_crt_faults("psu=1,smear=1,ghost=1,pin=1,rf=1,tracking=1")?;
    e.set_audio_faults("bass=1,buzz=0.5,muffle=1,hiss=0.2,crackle=0.2,distort=1")?;
    e.set_board(BOARD)?;
    let (mut fb, mut crt, mut audio) = (Vec::new(), Vec::new(), 0x811C_9DC5u32);
    // Sum of squares and count, in the beep's frames and after them.
    let (mut beep, mut floor) = ((0f64, 0usize), (0f64, 0usize));
    for i in 1..=FRAMES {
        e.run(1);
        let s = e.samples();
        let w = if i <= 120 { &mut beep } else if i > 600 { &mut floor } else { &mut (0.0, 0) };
        w.0 += s.iter().map(|&v| v as f64 * v as f64).sum::<f64>();
        w.1 += s.len();
        audio = s.iter().fold(audio, |h, v| fnv(h, &v.to_bits().to_le_bytes()));
        if i % 60 == 0 {
            fb.push(e.fb_hash());
            e.render();
            crt.push(fnv(0x811C_9DC5, &e.rgba));
        }
    }
    let rms = |(sq, n): (f64, usize)| (sq / n.max(1) as f64).sqrt();
    if rms(beep) < 2.0 * rms(floor) {
        return Err(format!("the boot beep (rms {:.4}) doesn't stand above the hiss ({:.4}): the audio hash would prove little", rms(beep), rms(floor)));
    }
    let fold = |v: &[u32]| v.iter().fold(0x811C_9DC5, |h, x| fnv(h, &x.to_le_bytes()));
    let marks = |v: &[u32]| v.iter().step_by(10).map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(",");
    Ok(format!("fb {:08x} [{}]\ncrt {:08x} [{}]\naudio {audio:08x}\nfmath {:08x}\n", fold(&fb), marks(&fb), fold(&crt), marks(&crt), sweep()))
}

/// The core's transcendentals over the inputs that matter: the board's
/// warmth at every scanline for ten minutes, and a spread for the rest.
/// A threshold may never happen to sit on a differing bit; this sees it.
fn sweep() -> u32 {
    use honeycrisp::fmath;
    use honeycrisp::timing::{LINES, TICKS_LINE, TICKS_PER_SECOND};
    let mut h = 0x811C_9DC5;
    for line in 0..600 * 60 * LINES as u64 {
        let t = (line * TICKS_LINE) as f32 / TICKS_PER_SECOND as f32;
        h = fnv(h, &fmath::exp(-t / 180.0).to_bits().to_le_bytes());
    }
    for i in 0..100_000 {
        let x = (i as f32 - 50_000.0) / 977.0;
        for v in [fmath::tanh(x), fmath::sin(x), fmath::cos(x), fmath::powf(x.abs(), 1.5), fmath::exp(-x.abs()), fmath::ln(x.abs() + 1.0)] {
            h = fnv(h, &v.to_bits().to_le_bytes());
        }
    }
    h
}

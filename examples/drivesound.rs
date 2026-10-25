//! A/B material for the hard disk's sound: boots the seek demo's disk
//! (examples/scsi_demo) headless, types `import seekdemo`, logs every
//! mechanism event the drive makes, then renders the drive's sound alone
//! (no IIgs audio) from the first seek after the typing, once per
//! listening place, each normalised to the same loudness. Then a busy
//! drive (a copy, a boot: rapid seeks from a seeded draw, paced by the
//! mechanics) for each place: 5-busy-<place>.wav.
//!
//!   cargo run --release --example scsi_demo -- DIR
//!   cargo run --release --example drivesound -- DIR/SEEKDEMO.hda OUT_DIR [SECONDS]
//!
//! Writes OUT_DIR/<name>.wav (16-bit mono at the host rate).
use honeycrisp::machine::Machine;
use honeycrisp::scsi::acoustic::Acoustic;
use honeycrisp::scsi::mech::{seek_event, Event, Seek};
use honeycrisp::scsi::room::Place;
use honeycrisp::sound::OUT_RATE;
use honeycrisp::timing::TICKS_PER_SECOND;
use std::io::Write;

/// The loudness every file is brought to: the RMS above ~150 Hz (so the
/// hum doesn't set it), in dBFS.
const TARGET_DBFS: f64 = -42.0;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: drivesound SEEKDEMO.hda OUT_DIR [SECONDS]");
        std::process::exit(2);
    }
    let secs: f64 = a.get(3).map_or(15.0, |s| s.parse().unwrap());
    let img = std::fs::read(&a[1]).unwrap();
    let mut m = Machine::new(honeycrisp::frontend::rom_from_bytes(None).unwrap(), 18);
    m.fit_scsi(7, std::fs::read("roms/341-0437-A.bin").unwrap(), vec![(0, img)]).unwrap();
    m.scsi_mut().unwrap().log_events(true);
    let mut keys: Vec<u8> = b"import seekdemo\r".iter().rev().copied().collect();
    let mut typed_at = None;
    let frames = 60 * (secs as u64 + 25);
    for f in 0..frames {
        if f >= 30 && f % 4 == 0 && m.sys.adb.kbd & 0x80 == 0 {
            if let Some(k) = keys.pop() {
                m.sys.adb.key_down(k);
                m.sys.adb.key_up();
                if keys.is_empty() { typed_at = Some(m.sys.sound.last_sample_tick()); }
            }
        }
        m.run_frame();
        m.sys.sound.samples.clear();
    }
    let events = m.scsi_mut().unwrap().event_log().to_vec();
    let typed = typed_at.expect("never typed");
    let first = events.iter().filter_map(|e| match e {
        Event::Seek(s) if s.start as f64 > typed => Some(s.start),
        _ => None,
    }).min().expect("no seek after the typing");
    let t0 = first as f64 - 0.5 * TICKS_PER_SECOND as f64;
    eprintln!("{} events; rendering {secs} s from the first seek after the typing", events.len());
    std::fs::create_dir_all(&a[2]).unwrap();
    for (name, acoustic) in places() {
        render(&a[2], &name, acoustic, &events, t0, secs);
    }
    // The busy drive, from the same start.
    let busy = busy(first, secs);
    for p in Place::ALL {
        render(&a[2], &format!("5-busy-{}", p.name()), Acoustic::with_place(p), &busy, t0, secs);
    }
}

/// A busy drive from `t` for `secs`: seeks mostly short (1-8 cylinders),
/// some medium, a few long, each starting after the last is on track plus
/// a rotational latency and a few blocks' transfer, now and then a pause
/// (the host thinking). A seeded xorshift: the same file every time.
fn busy(t: u64, secs: f64) -> Vec<Event> {
    let mut x: u32 = 0x5EED_0001;
    let mut u = || { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x >> 8) as f64 / (1u32 << 24) as f64 };
    let ms = |m: f64| (m * TICKS_PER_SECOND as f64 / 1000.0) as u64;
    let end = t + ms(secs * 1000.0);
    let (mut t, mut cyl) = (t, 400i64);
    let mut out = Vec::new();
    while t < end {
        let p = u();
        let d = if p < 0.6 { 1 + (u() * 8.0) as i64 } else if p < 0.9 { 9 + (u() * 110.0) as i64 } else { 120 + (u() * 600.0) as i64 };
        let to = if (cyl + d < 834 && u() < 0.5) || cyl - d < 0 { cyl + d } else { cyl - d };
        let s = Seek { inward: to > cyl, ..seek_event(t, d as u32) };
        out.push(Event::Seek(s));
        cyl = to;
        t = s.done + ms(u() * 16.4 + (1.0 + u() * 7.0) * 0.47);
        if u() < 0.03 { t += ms(50.0 + u() * 250.0); }
    }
    out
}

fn render(dir: &str, name: &str, mut acoustic: Acoustic, events: &[Event], t0: f64, secs: f64) {
    {
        for &e in events { acoustic.push(e); }
        let n = (secs * OUT_RATE as f64) as usize;
        let mut out = vec![0.0f32; n];
        // In blocks, as the machine's frame end does.
        let per = OUT_RATE as usize / 60;
        let tps = TICKS_PER_SECOND as f64 / OUT_RATE as f64;
        for (b, chunk) in out.chunks_mut(per).enumerate() {
            acoustic.render(chunk, t0 + (b * per) as f64 * tps);
        }
        let loud = loudness(&out);
        let g = 10f64.powf(TARGET_DBFS / 20.0) / loud;
        let peak = out.iter().fold(0f32, |p, v| p.max(v.abs())) as f64 * g;
        let path = std::path::Path::new(dir).join(format!("{name}.wav"));
        write_wav(&path, &out, g);
        eprintln!("{}: gain {:+.1} dB, peak {:.1} dBFS", path.display(), 20.0 * g.log10(), 20.0 * peak.log10());
    }
}

/// The places to render, numbered in Place::ALL's order from 1 (0 was
/// the sound before the texture and the places, rendered at 82a51bc).
fn places() -> Vec<(String, Acoustic)> {
    Place::ALL.iter().enumerate().map(|(i, &p)| (format!("{}-{}", i + 1, p.name()), Acoustic::with_place(p))).collect()
}

/// RMS after a second-order high-pass at 150 Hz (a loudness proxy that
/// the 61 Hz hum doesn't dominate).
fn loudness(x: &[f32]) -> f64 {
    let fs = OUT_RATE as f64;
    let w = std::f64::consts::TAU * 150.0 / fs;
    let (c, s) = (w.cos(), w.sin());
    let al = s / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let (b0, b1, b2) = ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0);
    let (a0, a1, a2) = (1.0 + al, -2.0 * c, 1.0 - al);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    let mut sum = 0.0;
    for &v in x {
        let v = v as f64;
        let y = (b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2) / a0;
        x2 = x1; x1 = v; y2 = y1; y1 = y;
        sum += y * y;
    }
    (sum / x.len() as f64).sqrt()
}

fn write_wav(path: &std::path::Path, x: &[f32], g: f64) {
    let mut w = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let n = x.len() as u32;
    w.write_all(b"RIFF").unwrap(); w.write_all(&(36 + n * 2).to_le_bytes()).unwrap();
    w.write_all(b"WAVEfmt ").unwrap(); w.write_all(&16u32.to_le_bytes()).unwrap();
    w.write_all(&1u16.to_le_bytes()).unwrap(); w.write_all(&1u16.to_le_bytes()).unwrap();
    w.write_all(&OUT_RATE.to_le_bytes()).unwrap(); w.write_all(&(OUT_RATE * 2).to_le_bytes()).unwrap();
    w.write_all(&2u16.to_le_bytes()).unwrap(); w.write_all(&16u16.to_le_bytes()).unwrap();
    w.write_all(b"data").unwrap(); w.write_all(&(n * 2).to_le_bytes()).unwrap();
    for &s in x { w.write_all(&(((s as f64 * g).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).unwrap(); }
}

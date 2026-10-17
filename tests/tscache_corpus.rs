//! T7b U10b: the compiled cache over the oracle corpus. Every program's
//! own compiles (not the prelude's or the driver's: ROM code, never
//! cached) are caught where TSF_VERIFY hands them to the verifier, and
//! saved there, as save() will.

use honeycrisp::cpu::Bus;
use honeycrisp::machine::Machine;
use honeycrisp::threadsnake::Repl;
use std::path::Path;

const DEFAULT_FRAMES: u64 = 3000; // (tests/threadsnake_oracle.rs's)

fn op_len() -> honeycrisp::tsverify::OpLen {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
    let at = (img.symbols["op_len"] - 0xFC_0000) as usize;
    let mut t = [0u8; honeycrisp::tsverify::op::COUNT as usize];
    let n = t.len();
    t.copy_from_slice(&img.bytes[at..at + n]);
    t
}

fn files(torture: bool) -> Vec<std::path::PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/threadsnake");
    let mut f: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py"))
        .filter(|p| !torture || !std::fs::read_to_string(p).unwrap().contains("# torture: skip"))
        .collect();
    f.sort();
    let only = std::env::var("TS_ORACLE_ONLY").ok();
    f.retain(|p| only.as_deref().map_or(true, |o| p.to_string_lossy().contains(o)));
    f
}

/// One program, plain and through the round trip (TSF_ROUNDTRIP): the
/// outputs, and at each compile's load, what's wrong (the ROM's image
/// against the host's save of the compiled root; the image read back; the
/// loaded root saved again against the image).
fn round_trip(src: &str, torture: bool, lens: &honeycrisp::tsverify::OpLen, id: u32, loaded: u32, tmp: (u32, u32)) -> (String, String, Vec<String>, usize) {
    // (the oracle's budget: the program's `# frames: N`, x20 under torture)
    let frames = src.lines().find_map(|l| l.trim().strip_prefix("# frames:")).map_or(DEFAULT_FRAMES, |n| n.trim().parse().unwrap());
    let frames = if torture { frames * 20 } else { frames };
    let mut q = Repl::boot().unwrap();
    if torture {
        q.torture();
    }
    q.load_program(src).unwrap();
    let plain = q.exec("run()", frames).map(|o| o.text).unwrap_or_else(|e| e);
    let mut r = Repl::boot().unwrap();
    if torture {
        r.torture();
    }
    r.load_program(src).unwrap();
    r.roundtrip_compiles();
    let mut bad = Vec::new();
    let mut n = 0;
    let mut hook = |m: &mut Machine| {
        let rd32 = |m: &mut Machine, a: u32| (0..4).map(|i| (m.sys.read(a + i) as u32) << (8 * i)).sum::<u32>() & 0xFF_FFFF;
        // (cp_roundtrip's two holds: the compiled root, then the image)
        let held = m.sys.read(tmp.1) as u32 | (m.sys.read(tmp.1 + 1) as u32) << 8;
        let image_obj = rd32(m, tmp.0 + held - 4);
        let root = rd32(m, tmp.0 + held - 8);
        let got = rd32(m, 0x8BC);
        let mut rd = |a: u32| m.sys.read(a);
        let len = (rd(image_obj + 4) as u32) | (rd(image_obj + 5) as u32) << 8;
        let image: Vec<u8> = (0..len).map(|i| rd(image_obj + 6 + i)).collect();
        n += 1;
        match honeycrisp::tscache::save(&mut rd, root, lens, id, 0, 0) {
            Ok(h) if h == image => {}
            Ok(h) => {
                let diffs: Vec<usize> = h.iter().zip(&image).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
                let at = diffs.iter().copied().find(|&i| i >= 18).unwrap_or(0);
                bad.push(format!("differing offsets {:?}\n tail host {:02x?}\n tail rom  {:02x?}", &diffs[..diffs.len().min(20)], &h[h.len().saturating_sub(24)..], &image[image.len().saturating_sub(24)..]));
                let p = honeycrisp::tscache::parse(&h).ok();
                let names: Vec<String> = p.as_ref().map(|p| p.names.iter().map(|n| String::from_utf8_lossy(&n.0).to_string()).collect()).unwrap_or_default();
                let recs = p.map(|p| p.codes.clone()).unwrap_or_default();
                bad.push(format!("the ROM's image ({} bytes) isn't the host's ({}): first at {at}\n  host {:02x?}\n  rom  {:02x?}\n  names {names:?}\n  records {recs:?}", image.len(), h.len(), &h[at.saturating_sub(6)..(at + 10).min(h.len())], &image[at.saturating_sub(6)..(at + 10).min(image.len())]))
            }
            Err(e) => bad.push(format!("the host can't save it: {e}")),
        }
        if let Err(e) = honeycrisp::tscache::parse(&image) {
            bad.push(format!("the image doesn't read back: {e}"));
        }
        match honeycrisp::tscache::save(&mut rd, got, lens, id, 0, 0) {
            Ok(h) if h == image => {}
            Ok(h) => {
                let diffs: Vec<usize> = h.iter().zip(&image).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
                let at = diffs.iter().copied().find(|&i| i >= 18).unwrap_or(0);
                let p = honeycrisp::tscache::parse(&image).ok().map(|p| p.codes).unwrap_or_default();
                bad.push(format!("what was loaded saves differently ({} vs {} bytes) at {:?}\n  again {:02x?}\n  image {:02x?}\n  records {p:?}", h.len(), image.len(), &diffs[..diffs.len().min(12)], &h[at.saturating_sub(8)..(at + 12).min(h.len())], &image[at.saturating_sub(8)..(at + 12).min(image.len())]));
            }
            Err(e) => bad.push(format!("what was loaded doesn't save: {e}")),
        }
    };
    // (twice the frames: each compile's save and load is extra work, a
    // lot under torture's collection at every allocation)
    let through = r.exec_hook("run()", 2 * frames, loaded, &mut hook).map(|o| o.text).unwrap_or_else(|e| e);
    (plain, through, bad, n)
}

fn corpus(torture: bool) {
    let lens = op_len();
    let id = honeycrisp::rom::build_id();
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
    let loaded = img.symbols["cp_rt_loaded"];
    let tmp = (img.symbols["gc_tmp"], img.symbols["gc_tmpn"]);
    let files = files(torture);
    let jobs = std::env::var("TS_ORACLE_JOBS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<(Vec<String>, usize)> = std::sync::Mutex::new((Vec::new(), 0));
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                let name = f.file_name().unwrap().to_string_lossy().to_string();
                let src = std::fs::read_to_string(f).unwrap();
                let (plain, through, bad, n) = round_trip(&src, torture, &lens, id, loaded, tmp);
                let mut o = out.lock().unwrap();
                o.1 += n;
                if plain != through {
                    o.0.push(format!("{name}: output differs\n  plain:   {:?}\n  through: {:?}", &plain[..plain.len().min(300)], &through[..through.len().min(300)]));
                }
                o.0.extend(bad.into_iter().map(|b| format!("{name}: {b}")));
            });
        }
    });
    let (bad, n) = out.into_inner().unwrap();
    eprintln!("{} programs, {n} compiles through the round trip (torture {torture})", files.len());
    assert!(files.is_empty() || n > files.len(), "the round trip ran: {n}");
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}

/// U10b (#89): every corpus program runs the same through the cache's
/// round trip, and every image is the host's and stable.
#[test]
fn every_program_runs_the_same_through_the_round_trip() {
    corpus(false);
}

#[test]
fn every_program_runs_the_same_through_the_round_trip_under_torture() {
    corpus(true);
}

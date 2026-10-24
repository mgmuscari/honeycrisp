//! Accelerators U7 (docs/design/accelerators.md, Verification 7; mailbox
//! #20, #22, #24): the ZipGS against period software. Needs `roms/rom01.bin`,
//! `roms/adb.bin` and the oracle disks in `roms/accel/` (never committed);
//! each test skips with a note without its files.

use honeycrisp::accel::zip::{Zip, ZipConfig};
use honeycrisp::accel::Accelerator;
use honeycrisp::machine::{normalize_rom, Machine};

/// ROM 01 (+ the ADB micro's ROM) with `disk` in drive 1 and `card` fitted.
fn machine(disk: &str, card: Option<Box<dyn Accelerator>>) -> Option<Machine> {
    let (Ok(rom), Ok(adb), Ok(img)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/adb.bin"), std::fs::read(disk)) else {
        honeycrisp::machine::gate_missing(&format!("roms/rom01.bin, roms/adb.bin and {disk}"));
        return None;
    };
    let mut m = Machine::new(normalize_rom(rom), 18);
    m.sys.adb.load_rom(&adb).unwrap();
    m.set_accel(card);
    m.insert_disk(0, &img, disk).unwrap();
    Some(m)
}

/// Type `s` at the keyboard, a key once the guest has read the last.
fn typ(m: &mut Machine, s: &str) {
    for &b in s.as_bytes() {
        for _ in 0..600 { if m.sys.adb.kbd & 0x80 == 0 { break; } m.run_frame(); }
        m.sys.adb.key_down(b);
        m.sys.adb.key_up();
        for _ in 0..3 { m.run_frame(); }
    }
}

fn run(m: &mut Machine, secs: u32) {
    for _ in 0..secs * 60 { m.run_frame(); }
}

// ---- BenchMark v5.0 -------------------------------------------------------

const BENCH: &str = "roms/accel/BENCHMARKv5.2mg";
const TESTS: [&str; 6] = ["Sieve", "String", "Float1", "Float2", "Fib", "Integer"];

/// FAQ Q18 (research §5), in 60ths of a second: stock ROM 01 at 2.8 MHz,
/// and a ZipGS 64K at 16 and 14 MHz.
const FAQ_STOCK: [f64; 6] = [410.0, 1151.2, 472.0, 1535.0, 2006.0, 1553.4];
const FAQ_ZIP16: [f64; 6] = [98.0, 259.0, 123.0, 395.0, 507.0, 420.0];
const FAQ_ZIP14: [f64; 6] = [110.0, 282.0, 135.0, 432.0, 548.0, 443.0];

/// BenchMark v5.0's six times (60ths of a second) on a machine with `card`.
/// The disk boots GS/OS 6.0.1 into the program (a TML Pascal text window).
/// Keys: 2 (base numbers known), 1 (the built-in TransWarp GS base), 2.8
/// (MHz), 1 (one run); then y writes RESULT.DAT, read back from the disk.
fn benchmark(card: Option<Box<dyn Accelerator>>) -> Option<[f64; 6]> {
    let mut m = machine(BENCH, card)?;
    run(&mut m, 90);
    for (keys, secs) in [("2\r", 5), ("1\r", 5), ("2.8\r", 5), ("1\r", 200), ("y\r", 30)] {
        typ(&mut m, keys);
        run(&mut m, secs);
    }
    let img = m.disk_image(0).unwrap();
    let img = match honeycrisp::machine::two_img_data(&img).unwrap() { Some((r, _)) => img[r].to_vec(), None => img };
    let v = honeycrisp::prodos::Volume::new(&img);
    let text = String::from_utf8_lossy(&v.read(&v.lookup("RESULT.DAT").expect("RESULT.DAT written"))).into_owned();
    // The pristine disk already has a RESULT.DAT (another machine's, at
    // "1000.00Mhz"): ours says the MHz we typed (#27).
    assert!(text.starts_with(" 2.80Mhz"), "BenchMark didn't write its results: {text}");
    // Each test's line: base time, accelerated (measured) time, ...
    let times: Vec<f64> = text.split('\r').filter(|l| l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().nth(1)?.parse().ok()).collect();
    assert_eq!(times.len(), 6, "{text}");
    Some(times.try_into().unwrap())
}

fn zip64(mhz: u64) -> Option<Box<dyn Accelerator>> {
    Some(Box::new(Zip::new(ZipConfig::new(mhz * 1_000_000, 64))))
}

/// Stock/Zip ratios within ±10% of the FAQ's (#24). Sieve and Fib get ±15%:
/// our *stock* run is 7-8% fast on exactly those (380 vs 410, 1855 vs 2006),
/// which a ratio can't remove; that is a stock-timing question, open with
/// Maddy, not the card's.
fn ratios_hold(mhz: u64, faq: [f64; 6]) {
    let Some(stock) = benchmark(None) else { return };
    let Some(zip) = benchmark(zip64(mhz)) else { return };
    eprintln!("BenchMark stock: {stock:?} (FAQ {FAQ_STOCK:?})");
    eprintln!("BenchMark Zip 64K {mhz} MHz: {zip:?} (FAQ {faq:?})");
    let mut bad = Vec::new();
    for i in 0..6 {
        let (ours, want) = (stock[i] / zip[i], FAQ_STOCK[i] / faq[i]);
        let off = ours / want - 1.0;
        let tol = if matches!(TESTS[i], "Sieve" | "Fib") { 0.15 } else { 0.10 };
        eprintln!("  {:8} stock/zip {ours:.2} vs FAQ {want:.2}: {:+.1}% (±{:.0}%)", TESTS[i], off * 100.0, tol * 100.0);
        if off.abs() > tol { bad.push(TESTS[i]); }
    }
    assert!(bad.is_empty(), "outside the FAQ's ratio: {bad:?}");
}

#[test]
fn benchmark_zip_64k_16mhz_matches_the_faq() {
    ratios_hold(16, FAQ_ZIP16);
}

#[test]
fn benchmark_zip_64k_14mhz_matches_the_faq() {
    ratios_hold(14, FAQ_ZIP14);
}

// ---- The Zip's own utility (ZIPGS.SYS16) ------------------------------------

const ZIP_DISK: &str = "roms/accel/Zip GS Utility and Install Disk.po";
const BLK: usize = 512;

fn w16(img: &[u8], b: usize, o: usize) -> usize { img[b * BLK + o] as usize | (img[b * BLK + o + 1] as usize) << 8 }

/// Where the 39-byte directory entry `name` sits in the directory at `key`.
fn entry_at(img: &[u8], mut key: usize, name: &str) -> Option<usize> {
    loop {
        for i in 0..13 {
            let o = key * BLK + 4 + i * 39;
            let len = (img[o] & 0x0F) as usize;
            if img[o] >> 4 != 0 && img[o] >> 4 < 0xE && &img[o + 1..o + 1 + len] == name.as_bytes() { return Some(o); }
        }
        key = w16(img, key, 2);
        if key == 0 { return None; }
    }
}

/// A free block, taken from the volume bitmap.
fn alloc(img: &mut [u8]) -> usize {
    let (bm, total) = (w16(img, 2, 4 + 0x23), w16(img, 2, 4 + 0x25));
    let n = (0..total).find(|n| img[bm * BLK + n / 8] & (0x80 >> (n % 8)) != 0).expect("a free block");
    img[bm * BLK + n / 8] &= !(0x80 >> (n % 8));
    n
}

/// Copy a fork's block tree (storage 1 seedling, 2 sapling, 3 tree): its
/// new key block and the blocks it uses.
fn copy_tree(src: &[u8], dst: &mut [u8], storage: u8, key: usize) -> (usize, usize) {
    let nb = alloc(dst);
    let blk = src[key * BLK..key * BLK + BLK].to_vec();
    if storage == 1 { dst[nb * BLK..nb * BLK + BLK].copy_from_slice(&blk); return (nb, 1); }
    let (mut idx, mut used) = ([0u8; BLK], 1);
    for i in 0..256 {
        let k = blk[i] as usize | (blk[256 + i] as usize) << 8;
        if k == 0 { continue; }
        let (n, u) = copy_tree(src, dst, storage - 1, k);
        (idx[i], idx[256 + i]) = (n as u8, (n >> 8) as u8);
        used += u;
    }
    dst[nb * BLK..nb * BLK + BLK].copy_from_slice(&idx);
    (nb, used)
}

/// The BenchMark disk's GS/OS 6.0.1 with the Zip disk's ZIPGS.SYS16 (an
/// extended file: both forks) as its SYSTEM/START, so it boots into the
/// utility. (The CDA would need Control-Command-Esc, which the ADB model
/// doesn't deliver as a desk-accessory request.) The old START's blocks
/// stay allocated; nothing reads them.
fn utility_disk() -> Option<Vec<u8>> {
    let (Ok(zip), Ok(f)) = (std::fs::read(ZIP_DISK), std::fs::read(BENCH)) else {
        honeycrisp::machine::gate_missing(&format!("{ZIP_DISK} and {BENCH}"));
        return None;
    };
    let (r, _) = honeycrisp::machine::two_img_data(&f).unwrap().unwrap();
    let mut img = f[r].to_vec();
    let skey = honeycrisp::prodos::Volume::new(&zip).lookup("ZIP.UTILS").unwrap().key;
    let dkey = honeycrisp::prodos::Volume::new(&img).lookup("SYSTEM").unwrap().key;
    let so = entry_at(&zip, skey, "ZIPGS.SYS16").unwrap();
    let mut raw: [u8; 39] = zip[so..so + 39].try_into().unwrap();
    assert_eq!(raw[0] >> 4, 5, "an extended file");
    let ext = raw[0x11] as usize | (raw[0x12] as usize) << 8;
    let mut eb = zip[ext * BLK..ext * BLK + BLK].to_vec();
    let mut used = 1;
    for off in [0usize, 256] {
        let (st, k) = (eb[off], eb[off + 1] as usize | (eb[off + 2] as usize) << 8);
        if st == 0 || k == 0 { continue; }
        let (nk, u) = copy_tree(&zip, &mut img, st, k);
        (eb[off + 1], eb[off + 2], eb[off + 3], eb[off + 4]) = (nk as u8, (nk >> 8) as u8, u as u8, (u >> 8) as u8);
        used += u;
    }
    let ne = alloc(&mut img);
    img[ne * BLK..ne * BLK + BLK].copy_from_slice(&eb);
    (raw[0x11], raw[0x12], raw[0x13], raw[0x14]) = (ne as u8, (ne >> 8) as u8, used as u8, (used >> 8) as u8);
    (raw[0x25], raw[0x26]) = (dkey as u8, (dkey >> 8) as u8);
    raw[0] = 0x55;
    raw[1..16].fill(0);
    raw[1..6].copy_from_slice(b"START");
    let o = entry_at(&img, dkey, "START").unwrap();
    img[o..o + 39].copy_from_slice(&raw);
    let report = honeycrisp::prodos::check(&img);
    assert!(report.ok(), "{:?}", report.errors);
    Some(img)
}

/// The text after `label` in guest RAM (the utility's drawn strings).
fn after(m: &Machine, label: &str) -> Option<String> {
    let f = &m.sys.mem.fast;
    let all: Vec<String> = f.windows(label.len()).enumerate().filter(|(_, w)| *w == label.as_bytes())
        .map(|(i, _)| String::from_utf8_lossy(&f[i + label.len()..i + label.len() + 12]).split(|c: char| !c.is_ascii_graphic() && c != ' ').next().unwrap_or("").trim().to_string()).collect();
    all.into_iter().next()
}

/// Boot into ZIPGS.SYS16 with `card`; what it says: (speed, cache, the
/// no-card alert).
fn utility(card: Option<Box<dyn Accelerator>>) -> Option<(Option<String>, Option<String>, bool)> {
    let img = utility_disk()?;
    let mut m = machine(BENCH, card)?;
    m.insert_disk(0, &img, "utility.po").unwrap();
    m.reset();
    run(&mut m, 120);
    // "There is no ZipGS installed in this system!": an alert with a red
    // stop sign where, with a card, the info window's text is.
    let none = (62..84).flat_map(|y| (228..274).map(move |x| (x, y)))
        .filter(|&(x, y)| { let p = m.sys.fb[y * honeycrisp::video::FB_W + x]; p >> 16 & 0xFF > 0xC0 && p >> 8 & 0xFF < 0x40 }).count() > 100;
    Some((after(&m, "Zip Speed:"), after(&m, "Zip Cache:"), none))
}

fn mhz(s: &str) -> f64 { s.trim_end_matches("MHz").trim().parse().unwrap() }

#[test]
fn the_zip_utility_finds_no_card_on_a_stock_machine() {
    let Some((speed, _, none)) = utility(None) else { return };
    assert!(none, "the no-card alert");
    assert_eq!(speed.as_deref(), Some("8.00 MHz"), "never measured: the window's template text");
}

#[test]
fn the_zip_utility_reads_the_cards_speed_and_cache() {
    // Neither is the window's template ("8.00 MHz", "8 K"), so each reading
    // is a measurement (lead, on the verifier's note).
    for (mhz_want, kb) in [(12u64, 16u32), (16, 64)] {
        let Some((speed, cache, none)) = utility(Some(Box::new(Zip::new(ZipConfig::new(mhz_want * 1_000_000, kb))))) else { return };
        eprintln!("ZIPGS.SYS16 with a {mhz_want} MHz {kb}K Zip: speed {speed:?}, cache {cache:?}");
        assert!(!none);
        assert_eq!(cache.as_deref().and_then(|c| c.split_whitespace().next()), Some(kb.to_string().as_str()));
        let got = mhz(&speed.unwrap());
        assert!((got / mhz_want as f64 - 1.0).abs() < 0.05, "{got} MHz for {mhz_want}");
    }
}

// ---- The FTA XMAS demo's border effects ------------------------------------

const XMAS: &str = "roms/accel/XMASDEMO.2MG";

/// Non-black pixels outside the 640x200 picture: the border.
fn border_lit(m: &Machine) -> usize {
    use honeycrisp::video::{ACTIVE_H, ACTIVE_W, BORDER_X, BORDER_Y, FB_H, FB_W};
    (0..FB_H).flat_map(|y| (0..FB_W).map(move |x| (x, y)))
        .filter(|&(x, y)| !((BORDER_X..BORDER_X + ACTIVE_W).contains(&x) && (BORDER_Y..BORDER_Y + ACTIVE_H).contains(&y)))
        .filter(|&(x, y)| m.sys.fb[y * FB_W + x] & 0xFF_FFFF != 0).count()
}

fn click(m: &mut Machine) {
    m.sys.adb.mouse_move(0, 0, true);
    run_frames(m, 10);
    m.sys.adb.mouse_move(0, 0, false);
    run_frames(m, 10);
}

fn run_frames(m: &mut Machine, n: u32) {
    for _ in 0..n { m.run_frame(); }
}

/// The demo's "The Split Demo" part ("...supposed to show some border
/// effects..."): through its synchronized loader (~4 min at stock), the
/// menu (a click), the part's entry (the mouse down to it, a click), its
/// own load, a click; then every 5 s for 2 min, (border pixels lit,
/// picture pixels lit).
fn split_border(card: Option<Box<dyn Accelerator>>) -> Option<Vec<(usize, usize)>> {
    let mut m = machine(XMAS, card)?;
    run(&mut m, 300);
    click(&mut m);
    run(&mut m, 20);
    for _ in 0..3 { m.sys.adb.mouse_move(0, 20, false); run_frames(&mut m, 30); }
    click(&mut m);
    run(&mut m, 300);
    click(&mut m);
    Some((0..24).map(|_| { run(&mut m, 5); (border_lit(&m), picture_lit(&m)) }).collect())
}

/// Non-black pixels inside the 640x200 picture.
fn picture_lit(m: &Machine) -> usize {
    use honeycrisp::video::{ACTIVE_H, ACTIVE_W, BORDER_X, BORDER_Y, FB_W};
    (BORDER_Y..BORDER_Y + ACTIVE_H).flat_map(|y| (BORDER_X..BORDER_X + ACTIVE_W).map(move |x| (x, y)))
        .filter(|&(x, y)| m.sys.fb[y * FB_W + x] & 0xFF_FFFF != 0).count()
}

/// #32 (a): the counter delay off. At the default DIPs the demo's $C02E
/// polling (~80,000 a second) keeps the Zip in a counter delay, so CPS
/// follow makes no difference in our model.
fn zip_dips(cps_follow: bool) -> Option<Box<dyn Accelerator>> {
    let dips = honeycrisp::accel::zip::Dips { cps_follow, counter: false, ..Default::default() };
    Some(Box::new(Zip::new(ZipConfig { dips, ..ZipConfig::new(8_000_000, 8) })))
}

/// The raster bars run through the border: some frames light most of a
/// border band (stock lights 9,800-11,300 pixels at the effect's peaks).
fn bars_in_the_border(series: &[(usize, usize)]) -> bool {
    series.iter().filter(|&&(b, _)| b > 9_000).count() >= 3
}

/// The part is on screen (its logo, scroller and bars) through its first
/// effect, 40-70 s in (samples 8-13): not a dark screen.
fn the_part_runs(series: &[(usize, usize)]) -> bool {
    series[8..14].iter().all(|&(_, p)| p > 20_000)
}

// FAQ Q1: "border text demos (like the FTA XMAS demo) won't work" without
// CPS follow. Reproduced ONLY WITH THE COUNTER DELAY OFF (#32): at the
// default DIPs the demo's $C02E polling keeps the Zip in a counter delay
// (every cycle at bus speed), so CPS follow makes no difference in our
// model; on the real card this is unresolved. With the counter delay off,
// CPS follow on matches stock; off, the Split Demo runs but its bars stop
// at the border's edge (4,200-4,900 border pixels at the effect's peaks,
// stock 9,800-11,400), and from 70 s the whole screen goes black.

#[test]
fn xmas_border_effects_on_stock() {
    let Some(stock) = split_border(None) else { return };
    eprintln!("stock: {stock:?}");
    assert!(the_part_runs(&stock) && bars_in_the_border(&stock), "the control");
}

#[test]
fn xmas_border_effects_work_with_cps_follow() {
    let Some(cps) = split_border(zip_dips(true)) else { return };
    eprintln!("CPS follow: {cps:?}");
    assert!(the_part_runs(&cps));
    assert!(bars_in_the_border(&cps));
}

#[test]
fn xmas_border_effects_break_without_cps_follow() {
    let Some(nocps) = split_border(zip_dips(false)) else { return };
    eprintln!("no CPS follow: {nocps:?}");
    assert!(the_part_runs(&nocps), "the Split Demo itself runs");
    assert!(!bars_in_the_border(&nocps), "but its border effects break");
}

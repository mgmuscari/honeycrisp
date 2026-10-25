//! The seek demo (examples/scsi_demo): its disk puts files where the plan
//! says, and run headless its program moves the ProDrive's heads from one
//! cylinder to the full stroke for about half a minute, saying so. The
//! card's ROM from roms/341-0437-A.bin (skips without it).

#[path = "../examples/scsi_demo/image.rs"]
#[allow(dead_code)]
mod image;

use honeycrisp::threadsnake::Repl;

const CARD_ROM: &str = "roms/341-0437-A.bin";

#[test]
fn the_demo_disk_spreads_its_files_from_the_first_cylinder_to_the_last() {
    let img = image::image().unwrap();
    assert_eq!(img.len(), image::BLOCKS as usize * 512, "a 40SC");
    let plan = image::plan(&img);
    assert_eq!(plan.len(), 18);
    let cyl: Vec<u32> = plan.iter().map(|p| p.1).collect();
    assert!(cyl[0] <= 2, "HD1's start: {cyl:?}");
    assert!(cyl[17] >= 825, "HD2's end, the last cylinders: {cyl:?}");
    assert!((180..=210).contains(&cyl[3]) && (380..=395).contains(&cyl[8]) && (385..=400).contains(&cyl[9]), "{cyl:?}");
    assert!(cyl.windows(2).all(|w| w[0] <= w[1]), "in order: {cyl:?}");
}

#[test]
fn the_demo_runs_for_half_a_minute_and_its_seeks_span_one_cylinder_to_the_full_stroke() {
    let Ok(rom) = std::fs::read(CARD_ROM) else {
        honeycrisp::machine::gate_missing(CARD_ROM);
        return;
    };
    let mut r = Repl::boot().unwrap();
    r.m.fit_scsi(7, rom, vec![(0, image::image().unwrap())]).unwrap();
    r.m.scsi_mut().unwrap().set_drive_volume(0);
    // The first import mounts both volumes (reads HD2's directory): the
    // demo's seeks are the ones after.
    r.exec("import seekplan", 3000).unwrap();
    r.m.scsi_mut().unwrap().mix_sound(&mut [], 0.0);
    r.m.scsi_mut().unwrap().log_seeks(true);
    let out = r.exec("import seekdemo", 6000).unwrap();
    // The machine makes no samples here, so its frame end mixes nothing:
    // take the mechanism's events as the frame end would.
    r.m.scsi_mut().unwrap().mix_sound(&mut [], 0.0);
    let seeks = r.m.scsi_mut().unwrap().seek_log().to_vec();
    let secs = out.frames as f64 / 60.0;
    let said = |k: &str| out.text.matches(&format!("seek: {k}")).count();
    eprintln!("{:.1} s; said short {} medium {} long {}; drive seeks {} (max {:?})", secs, said("short"), said("medium"), said("long"), seeks.len(), seeks.iter().max());
    let mut hist = std::collections::BTreeMap::new();
    for &d in &seeks { *hist.entry(match d { 0..=1 => "1", 2..=10 => "2-10", 11..=99 => "11-99", 100..=499 => "100-499", 500..=699 => "500-699", _ => "700+" }).or_insert(0) += 1; }
    eprintln!("{hist:?}");
    let drive = |r: std::ops::RangeInclusive<u32>| seeks.iter().filter(|d| r.contains(d)).count();
    eprintln!("drive: short {} medium {} long {}", drive(1..=10), drive(11..=699), drive(700..=9999));
    assert!(out.text.contains("seek demo done"), "{}", out.text);
    assert!((20.0..=45.0).contains(&secs), "about half a minute: {secs:.1} s");
    assert!(said("short") > 0 && said("medium") > 0 && said("long") > 0, "{}", out.text);
    // Each seek said is the seek made: past the short ones (the drive's
    // read-ahead and directory steps add some of its own), the two lists
    // are the same, in order, to within the cylinder a file spans.
    let told: Vec<u32> = out.text.lines().filter_map(|l| l.strip_prefix("seek: ")?.split(['(', ' ']).find_map(|w| w.parse().ok())).collect();
    let big = |v: &[u32]| v.iter().copied().filter(|&d| d > 10).collect::<Vec<u32>>();
    let (t, s) = (big(&told), big(&seeks));
    assert!(t.len() == s.len() && t.iter().zip(&s).all(|(a, b)| a.abs_diff(*b) <= 3), "said {t:?}\nmade {s:?}");
    assert!(seeks.iter().any(|&d| d <= 1), "track to track: {seeks:?}");
    assert!(seeks.iter().any(|&d| (100..700).contains(&d)), "medium: {seeks:?}");
    assert!(seeks.iter().any(|&d| d >= 800), "the full stroke: {seeks:?}");
}

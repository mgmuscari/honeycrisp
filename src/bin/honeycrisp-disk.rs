//! honeycrisp-disk: a ProDOS disk image (.po) from a folder, for
//! Threadsnake's `import` and `open()` (Tier 1 T6a U4).
//!
//!     honeycrisp-disk FOLDER OUT.po [--800k] [--name VOLUME]
//!     honeycrisp-disk --check IMG     (prodos::check: exit 1 on an error)
//!     honeycrisp-disk --deck OUT.po   (the app's deck disk: 800K, /DECK,
//!                                      its sources stripped; for pack-disk.sh)
//!
//! Every directory on the disk gets a name map, PYNAMES, from each file's
//! Python name to the ProDOS name it was given (docs/threadsnake-disks.md).
//! A 140K (5.25") disk by default; --800k for a 3.5" one.

use honeycrisp::prodos::{build_at, prodos_stamp, read_folder, valid_prodos, BLOCKS_140K, BLOCKS_800K};

fn main() {
    if let Err(e) = run() {
        eprintln!("honeycrisp-disk: {e}");
        std::process::exit(1);
    }
}

/// `--check IMG`: prodos::check's report (the publish script's gate).
/// Errors fail it; leaked blocks and tolerated states are said, not fatal.
fn check(path: &str) -> Result<(), String> {
    let img = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let r = honeycrisp::prodos::check(&img);
    for e in &r.errors {
        println!("error: {e}");
    }
    if !r.leaks.is_empty() {
        println!("leaked: {} block(s) marked used that nothing reaches: {:?}", r.leaks.len(), r.leaks);
    }
    for t in &r.tolerated {
        println!("tolerated: {t}");
    }
    if r.ok() {
        println!("{path}: ok, {} blocks", img.len() / 512);
        Ok(())
    } else {
        Err(format!("{path}: {} error(s)", r.errors.len()))
    }
}

fn run() -> Result<(), String> {
    let first: Vec<String> = std::env::args().skip(1).collect();
    if first.first().map(String::as_str) == Some("--check") {
        let [_, img] = &first[..] else { return Err("usage: honeycrisp-disk --check IMG".into()) };
        return check(img);
    }
    if first.first().map(String::as_str) == Some("--deck") {
        let [_, out] = &first[..] else { return Err("usage: honeycrisp-disk --deck OUT.po".into()) };
        let img = honeycrisp::deck::image()?;
        std::fs::write(out, &img).map_err(|e| format!("{out}: {e}"))?;
        println!("{out}: /DECK, the deck library (its sources stripped), {} blocks", img.len() / 512);
        return Ok(());
    }
    let mut args = std::env::args().skip(1);
    let mut pos = Vec::new();
    let mut blocks = BLOCKS_140K;
    let mut volume: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--800k" => blocks = BLOCKS_800K,
            "--name" => volume = Some(args.next().ok_or("--name needs a volume name")?.to_ascii_uppercase()),
            _ if a.starts_with("--") => return Err(format!("unknown option {a}")),
            _ => pos.push(a),
        }
    }
    let [folder, out] = &pos[..] else {
        return Err("usage: honeycrisp-disk FOLDER OUT.po [--800k] [--name VOLUME]".into());
    };
    let folder = std::path::Path::new(folder);
    let volume = volume.unwrap_or_else(|| {
        let n: String = folder.file_name().map(|n| n.to_string_lossy().to_ascii_uppercase()).unwrap_or_default()
            .chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').take(15).collect();
        if valid_prodos(&n) { n } else { "THREADSNAKE".into() }
    });
    // The host's clock dates the volume and its files (T7b, mailbox #10:
    // two disks of one name then differ by their creation stamp).
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let img = build_at(&read_folder(folder)?, &volume, blocks, prodos_stamp(now))?;
    std::fs::write(out, &img).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: /{volume}, {} blocks", blocks);
    Ok(())
}

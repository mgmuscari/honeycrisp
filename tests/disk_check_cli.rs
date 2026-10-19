//! `honeycrisp-disk --check IMG` (disk library D3, lead #L1.3): prodos::check
//! from the shell, for the publish script. Exit 0 and "ok" for a sound
//! disk; exit 1 and each error for one ProDOS could be hurt by.

use std::process::Command;

fn tool() -> Command {
    Command::new(env!("CARGO_BIN_EXE_honeycrisp-disk"))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("honeycrisp-disk-check-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A disk built by the tool itself from a small folder.
fn built(dir: &std::path::Path) -> std::path::PathBuf {
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("pkg")).unwrap();
    std::fs::write(src.join("hello_lib.py"), "print('hi')\n").unwrap();
    std::fs::write(src.join("pkg/__init__.py"), "").unwrap();
    let img = dir.join("demo.po");
    let out = tool().arg(&src).arg(&img).args(["--name", "DEMO"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    img
}

#[test]
fn check_passes_a_sound_disk() {
    let dir = scratch("sound");
    let img = built(&dir);
    let out = tool().arg("--check").arg(&img).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("ok"), "{text}");
}

#[test]
fn check_fails_a_broken_disk_and_names_what_is_wrong() {
    let dir = scratch("broken");
    let img = built(&dir);
    let mut bytes = std::fs::read(&img).unwrap();
    bytes[2 * 512 + 4] = 0; // the volume directory header's storage type
    std::fs::write(&img, &bytes).unwrap();
    let out = tool().arg("--check").arg(&img).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("no volume directory header"), "{text}");
}

#[test]
fn check_of_a_missing_file_says_so() {
    let out = tool().args(["--check", "/nonexistent/x.po"]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("x.po"));
}

/// `honeycrisp-disk --deck OUT.po` (deck, mailbox #26): the app's own
/// deck disk (honeycrisp::deck::image: 800K, volume DECK, the sources
/// stripped), for scripts/pack-disk.sh to pack for the web library.
#[test]
fn deck_writes_the_apps_deck_disk() {
    let dir = scratch("deck");
    let img = dir.join("deck.po");
    let out = tool().arg("--deck").arg(&img).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read(&img).unwrap(), honeycrisp::deck::image().unwrap());
    let out = tool().arg("--check").arg(&img).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}

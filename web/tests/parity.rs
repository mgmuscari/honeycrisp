//! The native half of the parity check (scripts/web-parity.mjs runs the
//! wasm half): the shared driver's report, left for the script to compare.

#[test]
fn parity_report() {
    let r = honeycrisp_web::parity_report().unwrap();
    // Cargo's target directory: CARGO_TARGET_DIR if set (web-parity.mjs agrees).
    let dir = std::env::var_os("CARGO_TARGET_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("parity-report.txt"), &r).unwrap();
    eprint!("native\n{r}");
}

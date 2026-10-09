//! The native half of the parity check (scripts/web-parity.mjs runs the
//! wasm half): the shared driver's report, left for the script to compare.

#[test]
fn parity_report() {
    let r = honeycrisp_web::parity_report().unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/parity-report.txt");
    std::fs::write(&path, &r).unwrap();
    eprint!("native\n{r}");
}

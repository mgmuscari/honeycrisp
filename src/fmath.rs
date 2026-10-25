//! The core's transcendental functions, from one pure-Rust implementation
//! (`libm`), so every target computes the same bits: the platform's own
//! (`f32::exp` and friends) differ between macOS and wasm in the last bit,
//! enough to flip a threshold and diverge a frame. sqrt, floor, abs and
//! powi are exact or computed in Rust and may stay as they are.

pub fn exp(x: f32) -> f32 { libm::expf(x) }
pub fn tanh(x: f32) -> f32 { libm::tanhf(x) }
pub fn sin(x: f32) -> f32 { libm::sinf(x) }
pub fn cos(x: f32) -> f32 { libm::cosf(x) }
pub fn powf(x: f32, y: f32) -> f32 { libm::powf(x, y) }
pub fn ln(x: f32) -> f32 { libm::logf(x) }
/// The same, in f64 (the drives' sound, scsi::acoustic).
pub fn exp64(x: f64) -> f64 { libm::exp(x) }
pub fn sin64(x: f64) -> f64 { libm::sin(x) }
pub fn cos64(x: f64) -> f64 { libm::cos(x) }

#[cfg(test)]
mod tests {
    /// Library files the core runs (the binary's own modules are host-only).
    fn core_sources() -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if p.is_dir() { if name != "bin" { dirs.push(p) } continue; }
                if p.extension().is_some_and(|x| x == "rs") && !["main.rs", "fullscreen.rs", "capture.rs", "fmath.rs"].contains(&name.as_str()) {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn the_core_uses_no_platform_transcendentals() {
        let banned = [".exp(", ".exp2(", ".exp_m1(", ".ln(", ".ln_1p(", ".log(", ".log2(", ".log10(", ".sin(", ".cos(", ".tan(",
            ".tanh(", ".sinh(", ".cosh(", ".asin(", ".acos(", ".atan(", ".atan2(", ".powf(", ".cbrt(", ".hypot(", ".sin_cos("];
        let mut hits = Vec::new();
        for p in core_sources() {
            let text = std::fs::read_to_string(&p).unwrap();
            // Unit tests sit at the end of each file and run natively only.
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
            for (n, line) in code.lines().enumerate() {
                if line.trim_start().starts_with("//") { continue; }
                // Method form (x.exp()) and path form (f32::exp(x)).
                let path = |b: &str| ["f32::", "f64::"].iter().any(|t| line.contains(&format!("{t}{}", &b[1..])));
                if let Some(b) = banned.iter().find(|b| line.contains(*b) || path(b)) {
                    hits.push(format!("{}:{}: {b} (use crate::fmath)", p.display(), n + 1));
                }
            }
        }
        assert!(hits.is_empty(), "platform float functions differ by target:\n{}", hits.join("\n"));
    }
}

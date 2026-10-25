//! Host-neutral front-end policy, shared by the desktop window and the web
//! page so the two can't drift: the self-test chord, pointer mapping, and
//! how many emulated frames to run per display tick.

use crate::machine::Machine;

/// Control-Command-Option-Reset, held for the ROM: its built-in self-test.
/// (Control-Command is the mouse-capture chord here, and macOS keeps some
/// F-key combinations, so the chord can't be typed.)
pub struct SelfTest {
    /// Frames until the reset (0 = nothing pending).
    pub wait: u32,
    /// Frames left to keep the three keys down after it.
    pub hold: u32,
}

impl SelfTest {
    pub fn new(at_start: bool) -> Self {
        // At start, let the machine come up first.
        SelfTest { wait: if at_start { 120 } else { 0 }, hold: 0 }
    }

    pub fn trigger(&mut self) {
        self.wait = 1;
    }

    /// Once a frame, after the host's modifiers are set: overrides them while
    /// the keys must be held.
    pub fn tick(&mut self, m: &mut Machine) {
        use crate::adb::modkey::*;
        if self.wait > 0 {
            self.wait -= 1;
            if self.wait == 0 {
                m.sys.adb.modifiers = CONTROL | COMMAND | OPTION;
                m.reset();
                self.hold = 30;
                eprintln!("self-test: Control-Command-Option-Reset");
            }
        }
        if self.hold > 0 {
            self.hold -= 1;
            m.sys.adb.modifiers = CONTROL | COMMAND | OPTION;
        }
    }
}

/// The ROM a machine is built with: a 128 or 256 KB dump put in bank
/// order, or None for the built-in Palimpsest.
pub fn rom_from_bytes(rom: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let rom = match rom {
        Some(r) => r,
        None => crate::rom::image().map_err(|e| format!("built-in ROM: {e}"))?,
    };
    if rom.len() != 0x2_0000 && rom.len() != 0x4_0000 {
        return Err(format!("ROM must be 128 KB or 256 KB, got {} bytes", rom.len()));
    }
    Ok(crate::machine::normalize_rom(rom))
}

/// Map a pointer at (`x`, `y`) in a `ww` x `wh` window to the `bw` x `bh`
/// buffer drawn centered in it at the largest scale that fits. Points in the
/// bars clamp to the nearest edge.
pub fn to_buffer(x: f32, y: f32, ww: usize, wh: usize, bw: usize, bh: usize) -> (usize, usize) {
    let s = (ww as f32 / bw as f32).min(wh as f32 / bh as f32).max(f32::MIN_POSITIVE);
    let (ox, oy) = ((ww as f32 - bw as f32 * s) / 2.0, (wh as f32 - bh as f32 * s) / 2.0);
    let bx = ((x - ox) / s).clamp(0.0, bw as f32 - 1.0);
    let by = ((y - oy) / s).clamp(0.0, bh as f32 - 1.0);
    (bx as usize, by as usize)
}

/// FNV-1a over the pixels' little-endian bytes: a frame's fingerprint, the
/// same on every target (the web build's parity check).
pub fn fb_hash(fb: &[u32]) -> u32 {
    fb.iter().flat_map(|p| p.to_le_bytes()).fold(0x811C_9DC5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Audio queued before playback starts (and restarts after an underrun).
pub const PREFILL: usize = crate::sound::OUT_RATE as usize / 20; // 50 ms
/// Samples one emulated frame makes.
pub const PER_FRAME: usize = crate::sound::OUT_RATE as usize / 60;
/// The most frames one display tick may run off the wall clock.
pub const MAX_FRAMES: u32 = 4;

/// How many emulated frames to run this display tick.
#[derive(Default)]
pub struct Pacer {
    /// Frames owed by the wall clock, fractional.
    owed: f64,
}

impl Pacer {
    /// With audio, the queue is the clock: run 0, 1 or 2 frames to keep it
    /// near two frames' worth of samples past the prefill.
    pub fn by_audio(queued: usize) -> u32 {
        if queued < PREFILL { 2 } else if queued > PREFILL + 3 * PER_FRAME { 0 } else { 1 }
    }

    /// Without audio, wall time: 60 frames a second whatever the display's
    /// rate. A long gap (a background tab) runs `MAX_FRAMES` and forgets
    /// the rest rather than catching up.
    pub fn by_clock(&mut self, elapsed_ms: f64) -> u32 {
        self.owed += elapsed_ms.max(0.0) * 60.0 / 1000.0;
        let n = (self.owed + 1e-6).floor();
        if n > MAX_FRAMES as f64 {
            self.owed = 0.0;
            return MAX_FRAMES;
        }
        self.owed -= n;
        n as u32
    }
}

/// An AppKit pointer (`px`, `py`, y up from the bottom of the content view)
/// as a top-down point, or None outside the `w` x `h` content. The size is
/// the view's real one: minifb's only follows a live resize by hand, so a
/// window macOS shrank to fit, or full screen, leaves it stale.
pub fn pointer_in(px: f64, py: f64, w: f64, h: f64) -> Option<(f64, f64)> {
    let y = h - py;
    (px >= 0.0 && px < w && y >= 0.0 && y < h).then_some((px, y))
}

/// The host cursor's last-sent visibility. macOS counts NSCursor hides, and
/// minifb forwards every call, so a hide sent every frame needs as many
/// shows to undo: send only the changes.
#[derive(Default)]
pub struct CursorLatch {
    hidden: bool,
}

impl CursorLatch {
    /// Some(visible) when the window must be told, None when it already is.
    pub fn want(&mut self, visible: bool) -> Option<bool> {
        if self.hidden == !visible { return None; }
        self.hidden = !visible;
        Some(visible)
    }
}

/// Save `bytes` over `path` without ever leaving it half-written (scsi
/// reviewer #40.3): the bytes go to a temporary file beside it, are synced
/// to the disk, and only then renamed over the original. If anything fails
/// (a full disk, a kill, sleep), the original is as it was.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    // Through a symlink, the real file is the one saved (verifier #50: a
    // rename over the link would fork the image), with its permissions.
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = real.file_name().ok_or_else(|| format!("{}: not a file", path.display()))?;
    let tmp = real.with_file_name(format!(".{}.saving-{}", name.to_string_lossy(), std::process::id()));
    let keep = std::fs::metadata(&real).ok().map(|m| m.permissions());
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Some(p) = keep { std::fs::set_permissions(&tmp, p)?; }
        std::fs::rename(&tmp, &real)
    })();
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r.map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_save_is_whole_or_not_at_all() {
        let dir = std::env::temp_dir().join(format!("hc-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("disk.hdv");
        std::fs::write(&p, b"the user's only copy").unwrap();
        write_atomic(&p, b"the new bytes").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"the new bytes");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary left behind");
        // A save that can't finish (the folder won't take the temporary)
        // leaves the original whole.
        let mut perm = std::fs::metadata(&dir).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&dir, perm.clone()).unwrap();
        let r = write_atomic(&p, b"half a disk");
        perm.set_readonly(false);
        std::fs::set_permissions(&dir, perm).unwrap();
        assert!(r.is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"the new bytes", "untouched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_save_through_a_symlink_lands_in_the_real_file_with_its_permissions() {
        // Verifier #50: renaming over the link forked the image.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("hc-atomic-link-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("real")).unwrap();
        let target = dir.join("real/disk.hdv");
        std::fs::write(&target, b"ORIGINAL").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.join("link.hdv");
        std::os::unix::fs::symlink("real/disk.hdv", &link).unwrap();
        write_atomic(&link, b"SAVED").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link is still a link");
        assert_eq!(std::fs::read(&target).unwrap(), b"SAVED", "the user's real image changed");
        assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640, "with its permissions");
        assert_eq!(std::fs::read_dir(dir.join("real")).unwrap().count(), 1, "no temporary left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn a_pointer_in_the_content_flips_to_top_down() {
        // AppKit counts y up from the bottom of the content view.
        assert_eq!(pointer_in(10.0, 900.0, 704.0, 928.0), Some((10.0, 28.0)));
    }

    #[test]
    fn a_pointer_past_any_real_edge_is_outside() {
        // 704x700: the window macOS shrank to fit, whatever minifb thinks.
        assert_eq!(pointer_in(704.0, 300.0, 704.0, 700.0), None);
        assert_eq!(pointer_in(-1.0, 300.0, 704.0, 700.0), None);
        assert_eq!(pointer_in(10.0, 0.0, 704.0, 700.0), None);
        assert_eq!(pointer_in(10.0, 701.0, 704.0, 700.0), None);
        assert_eq!(pointer_in(0.0, 700.0, 704.0, 700.0), Some((0.0, 0.0)));
    }

    #[test]
    fn the_cursor_is_told_only_when_its_wanted_state_changes() {
        // macOS counts NSCursor hides: a hide every frame needs as many
        // shows, so one show at the window's edge leaves it hidden.
        let mut c = CursorLatch::default();
        assert_eq!(c.want(false), Some(false));
        assert_eq!(c.want(false), None);
        assert_eq!(c.want(false), None);
        assert_eq!(c.want(true), Some(true));
        assert_eq!(c.want(true), None);
        assert_eq!(c.want(false), Some(false));
    }

    #[test]
    fn the_cursor_starts_shown_so_the_first_show_is_not_sent() {
        assert_eq!(CursorLatch::default().want(true), None);
    }

    #[test]
    fn a_window_the_buffer_size_maps_one_to_one() {
        assert_eq!(to_buffer(10.0, 20.0, 704, 464, 704, 464), (10, 20));
    }

    #[test]
    fn a_wide_screen_puts_bars_left_and_right() {
        // 704x464 shown at 2x on a 1728x928 screen: 160-point bars each side.
        assert_eq!(to_buffer(160.0, 0.0, 1728, 928, 704, 464), (0, 0));
        assert_eq!(to_buffer(160.0 + 2.0 * 100.0, 2.0 * 50.0, 1728, 928, 704, 464), (100, 50));
        assert_eq!(to_buffer(5.0, 5.0, 1728, 928, 704, 464), (0, 2), "the bar clamps to the edge");
        assert_eq!(to_buffer(1727.0, 927.0, 1728, 928, 704, 464), (703, 463));
    }

    #[test]
    fn a_tall_screen_puts_bars_top_and_bottom() {
        // 704x464 at 1x in 704x664: 100-point bars above and below.
        assert_eq!(to_buffer(30.0, 100.0 + 40.0, 704, 664, 704, 464), (30, 40));
    }

    #[test]
    fn audio_pacing_keeps_the_queue_near_prefill() {
        assert_eq!(Pacer::by_audio(0), 2, "starved: catch up");
        assert_eq!(Pacer::by_audio(PREFILL - 1), 2);
        assert_eq!(Pacer::by_audio(PREFILL), 1);
        assert_eq!(Pacer::by_audio(PREFILL + 3 * PER_FRAME), 1);
        assert_eq!(Pacer::by_audio(PREFILL + 3 * PER_FRAME + 1), 0, "too far ahead: wait");
    }

    #[test]
    fn clock_pacing_at_60_hz_runs_one_frame_a_tick() {
        let mut p = Pacer::default();
        let n: u32 = (0..600).map(|_| p.by_clock(1000.0 / 60.0)).sum();
        assert_eq!(n, 600);
        // Real rAF intervals jitter around 16.7 ms; the total still holds.
        let mut p = Pacer::default();
        let n: u32 = (0..300).map(|i| p.by_clock(if i % 2 == 0 { 16.0 } else { 1000.0 / 30.0 - 16.0 })).sum();
        assert_eq!(n, 300);
    }

    #[test]
    fn a_120_hz_display_runs_no_frame_on_half_its_ticks() {
        let mut p = Pacer::default();
        let ticks: Vec<u32> = (0..120).map(|_| p.by_clock(1000.0 / 120.0)).collect();
        assert_eq!(ticks.iter().sum::<u32>(), 60);
        assert_eq!(ticks.iter().filter(|&&n| n == 0).count(), 60);
        assert!(ticks.iter().all(|&n| n <= 1));
    }

    #[test]
    fn a_background_tab_returning_is_capped_with_no_catch_up() {
        let mut p = Pacer::default();
        assert_eq!(p.by_clock(10_000.0), MAX_FRAMES, "10 s away: capped");
        assert_eq!(p.by_clock(1000.0 / 60.0), 1, "and the rest is forgotten");
        assert_eq!(p.by_clock(-5.0), 0, "a clock that steps back runs nothing");
    }

    #[test]
    fn a_rom_must_be_128_or_256_kb_and_comes_out_in_bank_order() {
        let e = rom_from_bytes(Some(vec![0; 1000])).unwrap_err();
        assert!(e.contains("128 KB or 256 KB"), "{e}");
        assert_eq!(rom_from_bytes(None).unwrap(), crate::rom::image().unwrap(), "None is Palimpsest");
        // Chip order (bank $FF first) is put right, as normalize_rom does.
        let mut swapped = vec![0u8; 0x2_0000];
        swapped[0xFFFC] = 0x62;
        swapped[0xFFFD] = 0xFA;
        let r = rom_from_bytes(Some(swapped)).unwrap();
        assert_eq!((r[0x1_FFFC], r[0x1_FFFD]), (0x62, 0xFA));
    }

    #[test]
    fn fb_hash_is_fnv1a_over_little_endian_pixels() {
        assert_eq!(fb_hash(&[]), 0x811C_9DC5);
        assert_eq!(fb_hash(&[0x0012_3456, 0x00FF_FFFF]), 0xECF5_4C04);
    }

    #[test]
    fn self_test_holds_the_chord_through_a_reset() {
        let rom = crate::rom::image().unwrap();
        let mut m = crate::machine::Machine::new(rom, 2);
        let mut t = SelfTest::new(false);
        t.tick(&mut m);
        assert_eq!(m.sys.adb.modifiers, 0, "nothing pending");
        t.trigger();
        t.tick(&mut m);
        use crate::adb::modkey::*;
        assert_eq!(m.sys.adb.modifiers, CONTROL | COMMAND | OPTION);
        assert!(t.hold > 0);
        for _ in 0..t.hold { m.sys.adb.modifiers = 0; t.tick(&mut m); }
        assert_eq!(m.sys.adb.modifiers, CONTROL | COMMAND | OPTION, "held to the last frame");
        assert_eq!((t.wait, t.hold), (0, 0));
    }
}

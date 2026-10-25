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

/// The host's global cursor, as mouse capture sees it: where it is, and
/// putting it back. On macOS that is CoreGraphics (src/capture.rs).
pub trait HostCursor {
    fn cursor(&mut self) -> (f64, f64);
    fn warp(&mut self, p: (f64, f64));
}

/// Captured (relative) mouse: the host cursor is pinned at an anchor and
/// each frame's movement away from it goes to the guest as ADB reports.
#[derive(Default)]
pub struct RelMouse {
    anchor: Option<(f64, f64)>,
    /// Movement not yet sent, in guest units: the sub-pixel part, and
    /// whatever didn't fit in the reports so far.
    owed: (f64, f64),
}

impl RelMouse {
    pub fn active(&self) -> bool { self.anchor.is_some() }

    /// Pin the cursor where it is. The anchor is where a warp really puts
    /// it: macOS reads the cursor back fractional but warps to whole
    /// points (truncating), and an anchor between the two read as the same
    /// movement every frame: a drift with the mouse still.
    pub fn begin(&mut self, host: &mut impl HostCursor) {
        let p = host.cursor();
        host.warp((p.0.round(), p.1.round()));
        self.anchor = Some(host.cursor());
        self.owed = (0.0, 0.0);
    }

    pub fn end(&mut self) { self.anchor = None; }

    /// One frame: movement since the last, in host points scaled by `sx`,
    /// `sy`, owed to the guest's mouse and sent with the button. Like a
    /// real ADB mouse it reports once the last report has been read, at
    /// most -64..63 a report, and keeps the rest for the next.
    pub fn frame(&mut self, host: &mut impl HostCursor, sx: f64, sy: f64, adb: &mut crate::adb::Adb, button: bool) {
        let Some(a) = self.anchor else { return };
        let p = host.cursor();
        // A warp holds the hand's movement off for a while on macOS (local
        // events suppression): warp only what moved.
        if p != a { host.warp(a); }
        self.owed.0 += (p.0 - a.0) * sx;
        self.owed.1 += (p.1 - a.1) * sy;
        if !adb.mouse_idle() { return; }
        let dx = self.owed.0.trunc().clamp(-64.0, 63.0);
        let dy = self.owed.1.trunc().clamp(-64.0, 63.0);
        self.owed = (self.owed.0 - dx, self.owed.1 - dy);
        if dx != 0.0 || dy != 0.0 || button != adb.mouse_button() {
            adb.mouse_move(dx as i32, dy as i32, button);
        }
    }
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

    /// The host cursor as CoreGraphics behaves, measured on macOS
    /// 2026-10-24: positions read back fractional (-1709.207), but a warp
    /// lands on whole points, truncated toward zero (300.6 -> 300,
    /// -1708.75 -> -1708).
    struct CgLike { at: (f64, f64) }
    impl HostCursor for CgLike {
        fn cursor(&mut self) -> (f64, f64) { self.at }
        fn warp(&mut self, p: (f64, f64)) { self.at = (p.0.trunc(), p.1.trunc()); }
    }

    /// The guest reading up to `n` reports: the summed deltas, decoded
    /// from the 7-bit two's-complement bytes it sees at $C024.
    fn guest_reads(adb: &mut crate::adb::Adb, n: usize) -> (i32, i32) {
        let s7 = |b: u8| ((b << 1) as i8 >> 1) as i32;
        let mut t = (0, 0);
        for _ in 0..n {
            if adb.mouse_idle() { break; }
            t.0 += s7(adb.read_mouse());
            t.1 += s7(adb.read_mouse());
        }
        t
    }

    /// Captured mouse fed `moves` (host points per frame), the guest
    /// reading one report a frame, then idle frames to drain: where the
    /// guest pointer ends relative to its start, and its path.
    fn captured(start: (f64, f64), moves: &[(f64, f64)]) -> ((i32, i32), Vec<(i32, i32)>) {
        let mut host = CgLike { at: start };
        let mut adb = crate::adb::Adb::new();
        let mut rel = RelMouse::default();
        rel.begin(&mut host);
        let (mut g, mut path) = ((0, 0), vec![]);
        for &(dx, dy) in moves.iter().chain(std::iter::repeat_n(&(0.0, 0.0), 300)) {
            host.at = (host.at.0 + dx, host.at.1 + dy);
            rel.frame(&mut host, 1.0, 0.5, &mut adb, false);
            let d = guest_reads(&mut adb, 1);
            g = (g.0 + d.0, g.1 + d.1);
            path.push(g);
        }
        (g, path)
    }

    const STARTS: [(f64, f64); 4] = [(-1709.207, -909.398), (300.6, 300.6), (512.5, 384.25), (400.0, 300.0)];

    #[test]
    fn a_still_captured_mouse_leaves_the_guest_pointer_still() {
        // Maddy, 2026-10-25: captured, the pointer drifted right on its own.
        for start in STARTS {
            let (g, path) = captured(start, &vec![(0.0, 0.0); 600]);
            assert_eq!(g, (0, 0), "from {start:?}: drifted, path {:?}", &path[..10]);
        }
    }

    #[test]
    fn captured_motion_arrives_whole_in_small_steps_and_bursts() {
        for start in STARTS {
            for dir in [1.0, -1.0] {
                // 1000 points across in 5/16-point steps; in four bursts.
                let fine = vec![(dir * 0.3125, 0.0); 3200];
                assert_eq!(captured(start, &fine).0, (dir as i32 * 1000, 0), "fine, from {start:?}");
                let bursts = vec![(dir * 250.0, 0.0); 4];
                assert_eq!(captured(start, &bursts).0, (dir as i32 * 1000, 0), "bursts, from {start:?}");
                // Down 400 points = 200 lines.
                let down = vec![(0.0, dir * 100.0); 4];
                assert_eq!(captured(start, &down).0, (0, dir as i32 * 200), "down, from {start:?}");
            }
        }
    }

    #[test]
    fn a_still_captured_mouse_is_not_warped() {
        // Each warp holds the hand's movement off for a while (macOS's
        // local events suppression): warp only what moved.
        struct Count { at: (f64, f64), warps: usize }
        impl HostCursor for Count {
            fn cursor(&mut self) -> (f64, f64) { self.at }
            fn warp(&mut self, p: (f64, f64)) { self.at = (p.0.trunc(), p.1.trunc()); self.warps += 1; }
        }
        let mut host = Count { at: (300.6, 300.6), warps: 0 };
        let mut adb = crate::adb::Adb::new();
        let mut rel = RelMouse::default();
        rel.begin(&mut host);
        let begun = host.warps;
        for _ in 0..60 { rel.frame(&mut host, 1.0, 0.5, &mut adb, false); }
        assert_eq!(host.warps, begun, "still: no warps");
        host.at.0 += 3.0;
        rel.frame(&mut host, 1.0, 0.5, &mut adb, false);
        assert_eq!(host.warps, begun + 1, "moved: warped back");
    }

    #[test]
    fn a_captured_circle_comes_back_to_where_it_began() {
        // Radius 200 points in 360 one-degree steps (about 3.5 points each),
        // on a 1/64-point grid as a mouse reports so the sums are exact.
        let r = 200.0;
        let q = |v: f64| (v * 64.0).round() / 64.0;
        let pt = |i: usize| { let a = i as f64 * std::f64::consts::TAU / 360.0; (q(r * a.cos()), q(r * a.sin())) };
        let moves: Vec<_> = (0..360).map(|i| { let (a, b) = (pt(i), pt(i + 1)); (b.0 - a.0, b.1 - a.1) }).collect();
        for start in STARTS {
            let (g, path) = captured(start, &moves);
            assert_eq!(g, (0, 0), "from {start:?}");
            // Halfway round: the far side of the circle, 400 across.
            let far = path[180];
            assert!((far.0 + 400).abs() <= 2 && far.1.abs() <= 2, "from {start:?}: halfway at {far:?}");
        }
    }
}

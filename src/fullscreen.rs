//! Native macOS full screen. minifb has no full-screen call, but on macOS its
//! window handle is the NSWindow itself, so this asks AppKit directly through
//! the Objective-C runtime. The picture keeps its aspect ratio (minifb
//! letterboxes it), so pointer positions go through `to_buffer`.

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

#[cfg(target_os = "macos")]
mod objc {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    /// `[obj sel:arg]` for an object or integer argument, returning nothing.
    pub unsafe fn send(obj: *mut c_void, sel: &[u8], arg: usize) {
        // objc_msgSend must be called through its real signature (arm64).
        let f: unsafe extern "C" fn(*mut c_void, *const c_void, usize) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(obj, sel_registerName(sel.as_ptr() as *const c_char), arg) }
    }
}

/// Enter or leave full screen (the green button does the same).
pub fn toggle(window: &minifb::Window) {
    #[cfg(target_os = "macos")]
    unsafe {
        let w = window.get_window_handle();
        if w.is_null() { return; }
        // NSWindowCollectionBehaviorFullScreenPrimary: allowed a space of its own.
        objc::send(w, b"setCollectionBehavior:\0", 1 << 7);
        objc::send(w, b"toggleFullScreen:\0", 0);
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = window; eprintln!("full screen is only available on macOS"); }
}

#[cfg(test)]
mod tests {
    use super::to_buffer;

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
}

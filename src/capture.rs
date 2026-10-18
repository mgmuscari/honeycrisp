//! Host mouse capture on macOS: hide the cursor, pin it at an anchor point,
//! and report raw movement. minifb has no pointer lock, so this talks to
//! CoreGraphics directly: read the global cursor position, warp it back to
//! the anchor every frame, and hand out the difference.

#[cfg(target_os = "macos")]
mod cg {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGPoint { pub x: f64, pub y: f64 }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        pub fn CGEventCreate(source: *const std::ffi::c_void) -> *mut std::ffi::c_void;
        pub fn CGEventGetLocation(event: *const std::ffi::c_void) -> CGPoint;
        pub fn CGWarpMouseCursorPosition(p: CGPoint) -> i32;
        pub fn CGDisplayHideCursor(display: u32) -> i32;
        pub fn CGDisplayShowCursor(display: u32) -> i32;
        pub fn CGMainDisplayID() -> u32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub fn CFRelease(cf: *const std::ffi::c_void);
    }

    pub fn cursor() -> CGPoint {
        unsafe {
            let e = CGEventCreate(std::ptr::null());
            if e.is_null() { return CGPoint::default(); }
            let p = CGEventGetLocation(e);
            CFRelease(e);
            p
        }
    }
}

/// The pointer over `ns_window`'s content area (below the title bar), in
/// AppKit points (y up from its bottom), and the area's size: (px, py, w, h). None where it can't be asked.
pub fn content_pointer(ns_window: *mut std::ffi::c_void) -> Option<(f64, f64, f64, f64)> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    unsafe {
        use std::ffi::{c_void, CStr};
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct P { x: f64, y: f64 }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct R { o: P, s: P }
        #[link(name = "objc")]
        unsafe extern "C" {
            fn sel_registerName(name: *const i8) -> *const c_void;
            fn objc_msgSend();
        }
        let sel = |n: &CStr| sel_registerName(n.as_ptr());
        // arm64 returns these structs in registers, so plain objc_msgSend
        // serves each signature.
        let pt: unsafe extern "C" fn(*mut c_void, *const c_void) -> P =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let rect: unsafe extern "C" fn(*mut c_void, *const c_void) -> R =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        if ns_window.is_null() { return None; }
        // The layout rect, not the content view: minifb's content view
        // spans the title bar too (measured: 496 points tall over a
        // 464-point picture), and the picture fills the layout rect.
        let r = rect(ns_window, sel(c"contentLayoutRect"));
        let p = pt(ns_window, sel(c"mouseLocationOutsideOfEventStream"));
        return Some((p.x - r.o.x, p.y - r.o.y, r.s.x, r.s.y));
    }
    #[allow(unreachable_code)]
    { let _ = ns_window; None }
}

#[derive(Default)]
pub struct Capture {
    #[cfg(target_os = "macos")]
    anchor: Option<cg::CGPoint>,
    /// Sub-pixel remainders carried between frames.
    frac: (f64, f64),
}

impl Capture {
    pub fn active(&self) -> bool {
        #[cfg(target_os = "macos")]
        { self.anchor.is_some() }
        #[cfg(not(target_os = "macos"))]
        { false }
    }

    /// Toggle capture. Returns false where it isn't supported.
    pub fn toggle(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        unsafe {
            match self.anchor.take() {
                Some(_) => { cg::CGDisplayShowCursor(cg::CGMainDisplayID()); }
                None => {
                    self.anchor = Some(cg::cursor());
                    self.frac = (0.0, 0.0);
                    cg::CGDisplayHideCursor(cg::CGMainDisplayID());
                }
            }
            true
        }
        #[cfg(not(target_os = "macos"))]
        { false }
    }

    /// Movement since the last call, in host points, scaled by `sx`, `sy`.
    pub fn take_delta(&mut self, sx: f64, sy: f64) -> (i32, i32) {
        #[cfg(target_os = "macos")]
        if let Some(a) = self.anchor {
            let p = cg::cursor();
            unsafe { cg::CGWarpMouseCursorPosition(a); }
            let fx = (p.x - a.x) * sx + self.frac.0;
            let fy = (p.y - a.y) * sy + self.frac.1;
            let (dx, dy) = (fx.trunc(), fy.trunc());
            self.frac = (fx - dx, fy - dy);
            return (dx as i32, dy as i32);
        }
        let _ = (sx, sy);
        (0, 0)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.active() { self.toggle(); }
    }
}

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
        pub fn CGSetLocalEventsSuppressionInterval(seconds: f64) -> i32;
        pub fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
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

/// The global cursor through CoreGraphics. Where there is none, it never
/// moves, and capture never starts.
struct Host;

impl honeycrisp::frontend::HostCursor for Host {
    fn cursor(&mut self) -> (f64, f64) {
        #[cfg(target_os = "macos")]
        { let p = cg::cursor(); (p.x, p.y) }
        #[cfg(not(target_os = "macos"))]
        { (0.0, 0.0) }
    }
    fn warp(&mut self, p: (f64, f64)) {
        #[cfg(target_os = "macos")]
        unsafe {
            cg::CGWarpMouseCursorPosition(cg::CGPoint { x: p.0, y: p.1 });
            // A warp disconnects the mouse from the cursor for the local
            // events suppression interval (0.25 s by default): the hand's
            // movement is dropped. Reconnect at once.
            cg::CGAssociateMouseAndMouseCursorPosition(1);
        }
        let _ = p;
    }
}

/// macOS's default local events suppression interval, put back on release.
#[cfg(target_os = "macos")]
const SUPPRESSION_DEFAULT: f64 = 0.25;

#[derive(Default)]
pub struct Capture {
    rel: honeycrisp::frontend::RelMouse,
}

impl Capture {
    pub fn active(&self) -> bool {
        self.rel.active()
    }

    /// Toggle capture. Returns false where it isn't supported.
    pub fn toggle(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        unsafe {
            if self.rel.active() {
                self.rel.end();
                cg::CGSetLocalEventsSuppressionInterval(SUPPRESSION_DEFAULT);
                cg::CGDisplayShowCursor(cg::CGMainDisplayID());
            } else {
                // Captured, the cursor is warped back every frame it moves;
                // with the default interval each warp would swallow the
                // next quarter second of the hand's movement, so the
                // pointer never moved (2026-10-25). No suppression.
                cg::CGSetLocalEventsSuppressionInterval(0.0);
                self.rel.begin(&mut Host);
                cg::CGDisplayHideCursor(cg::CGMainDisplayID());
            }
            true
        }
        #[cfg(not(target_os = "macos"))]
        { false }
    }

    /// One frame of captured movement, in host points scaled by `sx`, `sy`,
    /// to the guest's mouse with the button (RelMouse::frame).
    pub fn frame(&mut self, sx: f64, sy: f64, adb: &mut honeycrisp::adb::Adb, button: bool) {
        self.rel.frame(&mut Host, sx, sy, adb, button);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.active() { self.toggle(); }
    }
}


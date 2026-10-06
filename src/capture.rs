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

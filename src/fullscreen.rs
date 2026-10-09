//! Native macOS full screen. minifb has no full-screen call, but on macOS its
//! window handle is the NSWindow itself, so this asks AppKit directly through
//! the Objective-C runtime. The picture keeps its aspect ratio (minifb
//! letterboxes it), so pointer positions go through `frontend::to_buffer`.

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

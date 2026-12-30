//! Showing only a part of a window: the rest is neither drawn nor clicked, and what is behind it
//! can be used. The window itself does not change, so nothing in its page moves.

use tauri::WebviewWindow;
use toktach::place::Rect;

/// `part` is in the pixels of the window.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn show_only(window: &WebviewWindow, part: Rect) -> tauri::Result<()> {
    use std::ffi::c_void;
    use std::io::Error;

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(window: *mut c_void, region: *mut c_void, redraw: i32) -> i32;
    }

    let window = window.hwnd()?.0;
    // SAFETY: the first call takes numbers only. The window is alive, as `window` was asked for it
    // just now. The region belongs to the system once it is accepted, and is freed here otherwise.
    unsafe {
        let (right, bottom) = (part.x + part.width, part.y + part.height);
        let region = CreateRectRgn(part.x, part.y, right, bottom);
        if region.is_null() {
            return Err(Error::last_os_error().into());
        }
        if SetWindowRgn(window, region, 1) == 0 {
            let error = Error::last_os_error();
            DeleteObject(region);
            return Err(error.into());
        }
    }
    Ok(())
}

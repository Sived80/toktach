//! The two functions that the bindings of the window ask of a loader. Being here they are taken
//! before those of the library that comes with the bindings, which so stays out of the program:
//! tests/engine.rs looks into it.
#![allow(unsafe_code)]

use std::ffi::c_void;
use toktach::engine::{installed, starter, version};

const DONE: i32 = 0;
const BAD_ARGUMENT: i32 = 0x8007_0057_u32 as i32;
const NO_MEMORY: i32 = 0x8007_000E_u32 as i32;
/// The code for a missing file, which is how a missing engine is told.
const NOT_INSTALLED: i32 = 0x8007_0002_u32 as i32;
/// The engine that all programs share, kept up to date by the system.
const SHARED: i32 = 0;

#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemAlloc(size: usize) -> *mut c_void;
}

/// Only the engine of the system: this program never asks for one in a folder of its choice.
///
/// # Safety
/// The caller gives what the interface of the engine asks: it is passed on as it is.
#[no_mangle]
unsafe extern "system" fn CreateCoreWebView2EnvironmentWithOptions(
    folder: *const u16,
    data: *const u16,
    options: *mut c_void,
    when_ready: *mut c_void,
) -> i32 {
    if !folder.is_null() {
        return BAD_ARGUMENT;
    }
    let Some(start) = installed().and_then(|folder| starter(&folder).ok()) else {
        return NOT_INSTALLED;
    };
    start(true, SHARED, data, options, when_ready)
}

/// The caller frees the text, so it stands in the memory of the system.
///
/// # Safety
/// `text` is a place where an address can be written.
#[no_mangle]
unsafe extern "system" fn GetAvailableCoreWebView2BrowserVersionString(
    folder: *const u16,
    text: *mut *mut u16,
) -> i32 {
    if !folder.is_null() || text.is_null() {
        return BAD_ARGUMENT;
    }
    let Some(folder) = installed() else {
        return NOT_INSTALLED;
    };
    let version: Vec<u16> = version(&folder).encode_utf16().chain([0]).collect();
    let place = CoTaskMemAlloc(size_of_val(version.as_slice())).cast::<u16>();
    if place.is_null() {
        return NO_MEMORY;
    }
    std::ptr::copy_nonoverlapping(version.as_ptr(), place, version.len());
    *text = place;
    DONE
}

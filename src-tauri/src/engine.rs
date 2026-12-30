//! Finding the web engine of Windows. The bindings of the window come with a loader that does it,
//! given by its maker without the source; `loader.rs` puts this in its place.

use crate::registry;
use std::ffi::c_void;
use std::io::{Error, ErrorKind, Result};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Where the engine says its folder, for the whole computer or for one user.
const PRODUCT: &str =
    r"Software\Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// The folder of the library made for this kind of processor.
pub const KIND: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else if cfg!(target_arch = "x86") {
    "x86"
} else {
    "x64"
};

/// Only what the library needs is looked for, in its own folder and in those of the system.
const FROM_ITS_FOLDER: u32 = 0x1100;

/// What starts the engine: whether one already running can be used, the kind of engine, the folder
/// of the data, the options, and who is told when it is ready.
pub type Start = unsafe extern "system" fn(bool, i32, *const u16, *mut c_void, *mut c_void) -> i32;

#[link(name = "kernel32")]
#[allow(unsafe_code)]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const i8) -> Option<Start>;
}

fn library(folder: &Path) -> PathBuf {
    let folder = folder.join("EBWebView").join(KIND);
    folder.join("EmbeddedBrowserWebView.dll")
}

pub fn usable(written: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(written);
    (folder.is_absolute() && library(&folder).is_file()).then_some(folder)
}

pub fn installed() -> Option<PathBuf> {
    let written = registry::program_texts(PRODUCT, "EBWebView");
    written.iter().find_map(|written| usable(written))
}

/// The folder has the name of the version.
pub fn version(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The library stays loaded: the window uses it until the program ends.
pub fn starter(folder: &Path) -> Result<Start> {
    let name: Vec<u16> = library(folder)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let start = c"CreateWebViewEnvironmentWithOptionsInternal";
    // SAFETY: both names end with a zero, and a library is asked only after it was loaded. The
    // form of `Start` is the one its maker documents for this name.
    #[allow(unsafe_code)]
    unsafe {
        let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), FROM_ITS_FOLDER);
        if library.is_null() {
            return Err(Error::last_os_error());
        }
        GetProcAddress(library, start.as_ptr().cast()).ok_or(ErrorKind::NotFound.into())
    }
}

//! The few things needed of the registry of Windows. Only what belongs to the present user is
//! written.

use std::ffi::c_void;
use std::io::{Error, Result};

type Key = *mut c_void;

const TEXT: u32 = 1;
const BYTES: u32 = 3;
/// What a reading accepts: only the kind that is asked.
const ONLY_TEXT: u32 = 2;
const ONLY_BYTES: u32 = 8;
/// Where programs of 32 bits write, as the one that installs the web engine.
const OF_32_BITS: u32 = 0x0002_0000;
const NOT_FOUND: i32 = 2;
/// Longer than any path a program can be started from.
const LONGEST: usize = 65_536;

#[link(name = "advapi32")]
#[allow(unsafe_code)]
extern "system" {
    fn RegGetValueW(
        key: Key,
        path: *const u16,
        name: *const u16,
        accepted: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: Key,
        path: *const u16,
        name: *const u16,
        kind: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: Key, path: *const u16, name: *const u16) -> i32;
    fn RegDeleteTreeW(key: Key, path: *const u16) -> i32;
}

/// `HKEY_CURRENT_USER`, a fixed number that needs no opening and no closing.
fn user() -> Key {
    0x8000_0001_u32 as i32 as isize as Key
}

/// `HKEY_LOCAL_MACHINE`, a fixed number too.
fn computer() -> Key {
    0x8000_0002_u32 as i32 as isize as Key
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// None when there is nothing to find.
fn found(code: i32) -> Result<Option<()>> {
    match code {
        0 => Ok(Some(())),
        NOT_FOUND => Ok(None),
        code => Err(Error::from_raw_os_error(code)),
    }
}

fn read(key: Key, path: &str, name: &str, accepted: u32) -> Result<Option<Vec<u8>>> {
    let (path, name) = (wide(path), wide(name));
    let mut data = vec![0_u8; LONGEST];
    let mut size = LONGEST as u32;
    // SAFETY: both names end with a zero, and `size` is the true size of `data`.
    #[allow(unsafe_code)]
    let code = unsafe {
        RegGetValueW(
            key,
            path.as_ptr(),
            name.as_ptr(),
            accepted,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    data.truncate(size as usize);
    Ok(found(code)?.map(|()| data))
}

fn write(path: &str, name: &str, kind: u32, data: &[u8]) -> Result<()> {
    let (path, name) = (wide(path), wide(name));
    let size = u32::try_from(data.len()).map_err(Error::other)?;
    // SAFETY: both names end with a zero, and `size` is the true size of `data`.
    #[allow(unsafe_code)]
    let code = unsafe {
        RegSetKeyValueW(
            user(),
            path.as_ptr(),
            name.as_ptr(),
            kind,
            data.as_ptr().cast(),
            size,
        )
    };
    found(code)?.ok_or_else(|| Error::from_raw_os_error(NOT_FOUND))
}

pub fn text(path: &str, name: &str) -> Result<Option<String>> {
    Ok(read(user(), path, name, ONLY_TEXT)?.map(|data| text_of(&data)))
}

fn text_of(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .as_chunks()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// What a program of 32 bits wrote for the whole computer, then for the present user. What cannot
/// be read is left out.
pub fn program_texts(path: &str, name: &str) -> Vec<String> {
    let read = |key| read(key, path, name, ONLY_TEXT | OF_32_BITS);
    let found = [computer(), user()]
        .into_iter()
        .filter_map(|key| read(key).ok()?);
    found.map(|data| text_of(&data)).collect()
}

pub fn set_text(path: &str, name: &str, text: &str) -> Result<()> {
    let data: Vec<u8> = wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
    write(path, name, TEXT, &data)
}

pub fn bytes(path: &str, name: &str) -> Result<Option<Vec<u8>>> {
    read(user(), path, name, ONLY_BYTES)
}

pub fn set_bytes(path: &str, name: &str, data: &[u8]) -> Result<()> {
    write(path, name, BYTES, data)
}

/// What is not there is removed already.
pub fn remove(path: &str, name: &str) -> Result<()> {
    let (path, name) = (wide(path), wide(name));
    // SAFETY: both names end with a zero.
    #[allow(unsafe_code)]
    let code = unsafe { RegDeleteKeyValueW(user(), path.as_ptr(), name.as_ptr()) };
    found(code).map(|_| ())
}

/// A key with all that it holds: the tests take back their own.
pub fn remove_tree(path: &str) -> Result<()> {
    assert!(path.contains('\\'), "a whole branch of the user");
    let path = wide(path);
    // SAFETY: the name ends with a zero.
    #[allow(unsafe_code)]
    let code = unsafe { RegDeleteTreeW(user(), path.as_ptr()) };
    found(code).map(|_| ())
}

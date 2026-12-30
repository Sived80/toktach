//! Putting a newer version in its place. The file was already found to be ours, by release.rs.

use std::fs::{self, File};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

/// How a program of this system begins.
pub const MARK: &[u8] = if cfg!(windows) { b"MZ" } else { b"\x7fELF" };

fn write_new(path: &Path, file: &[u8]) -> Result<()> {
    let mut written = File::create_new(path)?;
    written.write_all(file)?;
    written.sync_all()
}

fn is_program(file: &[u8]) -> Result<()> {
    let refused = || Error::new(ErrorKind::InvalidData, "not a program of this system");
    file.starts_with(MARK).then_some(()).ok_or_else(refused)
}

/// Leaves the installer in a new folder of its own, so that nothing stands beside it when it is
/// opened. The names are those that update.rs looks for when it removes them.
#[cfg(windows)]
pub fn put(temporary: &Path, version: &str, file: &[u8]) -> Result<PathBuf> {
    use std::time::{SystemTime, UNIX_EPOCH};
    is_program(file)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_nanos();
    let folder = temporary.join(format!("TokTach-{version}-updater-{now:x}"));
    fs::create_dir(&folder)?;
    let installer = folder.join(format!("TokTach-{version}-installer.exe"));
    write_new(&installer, file)?;
    Ok(installer)
}

/// The installer shows only how far it is, replaces the program and opens it again.
#[cfg(windows)]
pub fn start(installer: &Path) -> Result<()> {
    let mut command = monitor_reader::quiet::quiet(installer);
    command.args(["/P", "/UPDATE", "/R"]).spawn().map(drop)
}

/// On Linux the program is one file. The new one is written beside it and takes its name in one
/// step: whatever goes wrong before, the old one is still there.
#[cfg(not(windows))]
pub fn put(program: &Path, _version: &str, file: &[u8]) -> Result<PathBuf> {
    is_program(file)?;
    let mut beside = program.as_os_str().to_owned();
    beside.push(".new");
    let beside = PathBuf::from(beside);
    let _ = fs::remove_file(&beside);
    let placed = write_new(&beside, file)
        .and_then(|()| fs::metadata(program))
        .and_then(|old| fs::set_permissions(&beside, old.permissions()))
        .and_then(|()| fs::rename(&beside, program));
    if placed.is_err() {
        let _ = fs::remove_file(&beside);
    }
    placed.map(|()| program.to_owned())
}

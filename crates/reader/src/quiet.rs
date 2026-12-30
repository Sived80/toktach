//! Starting another program without a window: from a program with no console, Windows would open
//! one and close it again each time.

use std::ffi::OsStr;
use std::process::Command;

/// `CREATE_NO_WINDOW`.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// The only way a program is started from here.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    command
}

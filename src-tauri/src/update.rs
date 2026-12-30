//! What is known of a newer version: which rules an update must follow, and how far it is. The
//! network and the windows are in updating.rs.

use crate::release::key;
use minisign_verify::PublicKey;
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Far more than the program needs, so that a wrong answer cannot fill the memory.
pub const MOST_BYTES: u64 = 200 * 1024 * 1024;
const MOST_NOTES: usize = 6;
const LONGEST_NOTE: usize = 120;
/// Any other option would be the hope of something that this program does not do.
const KNOWN: [&str; 3] = ["pubkey", "address", "hosts"];

pub struct Rules {
    pub key: PublicKey,
    /// Of the description of the last version.
    pub address: String,
    /// Who may answer: the place of the versions, and where it sends for the files.
    pub hosts: Vec<String>,
}

/// This machine, for a trial: digits after the colon, so that no other name can follow.
fn is_this_machine(address: &str) -> bool {
    address
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(port, _)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
}

/// None when the build has no updates, or when its settings are not whole: the program then never
/// looks for one.
pub fn rules(plugins: &Value) -> Option<Rules> {
    let updater = plugins.get("updater")?.as_object()?;
    if !updater.keys().all(|name| KNOWN.contains(&name.as_str())) {
        return None;
    }
    let address = updater.get("address")?.as_str()?;
    let hosts = updater.get("hosts")?.as_array()?.iter();
    let hosts: Vec<String> = hosts
        .map(|host| Some(host.as_str()?.to_owned()))
        .collect::<Option<_>>()?;
    let safe = address.starts_with("https://") || is_this_machine(address);
    (safe && !hosts.is_empty()).then_some(Rules {
        key: key(updater.get("pubkey")?.as_str()?)?,
        address: address.into(),
        hosts,
    })
}

/// Marks that change how the text around them is read, or that are not text.
fn is_text(letter: &char) -> bool {
    !letter.is_control()
        && !matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}')
}

/// The news of a version. The signature does not cover them, so they are only a few plain lines.
pub fn notes(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim().trim_start_matches(['-', '*']).trim())
        .filter(|line| !line.is_empty())
        .take(MOST_NOTES)
        .map(|line| line.chars().filter(is_text).take(LONGEST_NOTE).collect())
        .collect()
}

/// install.rs leaves the installer in a folder of its own among the temporary files, because the
/// installer is still at work when the program ends.
fn is_left(folder: &Path) -> io::Result<bool> {
    let ours = |name: &str, part: &str| name.starts_with("TokTach-") && name.contains(part);
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    if !ours(&name, "-updater-") || !fs::symlink_metadata(folder)?.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        if !entry.file_type()?.is_file() || !ours(&name.to_string_lossy(), "-installer") {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Removes what past updates left. What cannot be removed now is tried again another time.
pub fn remove_left(temporary: &Path) {
    let folders = fs::read_dir(temporary).into_iter().flatten().flatten();
    for folder in folders.map(|entry| entry.path()) {
        if is_left(&folder).unwrap_or(false) {
            let _ = fs::remove_dir_all(&folder);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// The service did not answer, or not as it should.
    Network,
    /// The file is not ours, or not of the version that was offered.
    Signature,
    /// The file is good but could not be started.
    Install,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    /// Never looked since the start.
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    /// Bytes received, and how many they will be when it is known.
    Downloading(u64, Option<u64>),
    Installing,
    Failed(Fault),
}

impl Stage {
    fn is_work(self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading(..) | Self::Installing
        )
    }

    pub fn fits(self) -> bool {
        !matches!(self, Self::Downloading(got, total) if got.max(total.unwrap_or(0)) > MOST_BYTES)
    }

    fn told(self) -> Value {
        match self {
            Self::Idle => json!({ "state": "idle" }),
            Self::Checking => json!({ "state": "checking" }),
            Self::Current => json!({ "state": "current" }),
            Self::Available => json!({ "state": "available" }),
            Self::Downloading(got, total) => {
                json!({ "state": "downloading", "got": got, "total": total })
            }
            Self::Installing => json!({ "state": "installing" }),
            Self::Failed(fault) => {
                let fault = match fault {
                    Fault::Network => "network",
                    Fault::Signature => "signature",
                    Fault::Install => "install",
                };
                json!({ "state": "failed", "fault": fault })
            }
        }
    }
}

type Offer = (String, Vec<String>);

#[derive(Default)]
struct Known {
    stage: Stage,
    offer: Option<Offer>,
    work: u64,
}

/// One piece of work at a time. Each has a number: once cancelled, what it still says is ignored.
#[derive(Default)]
pub struct Progress(Mutex<Known>);

impl Progress {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// None while other work goes on, or when there is no version to download.
    pub fn begin(&self, stage: Stage) -> Option<u64> {
        let mut known = self.known();
        let missing = matches!(stage, Stage::Downloading(..)) && known.offer.is_none();
        if known.stage.is_work() || missing {
            return None;
        }
        known.stage = stage;
        known.work += 1;
        Some(known.work)
    }

    /// False when this work was cancelled: it must stop.
    pub fn step(&self, work: u64, stage: Stage) -> bool {
        let mut known = self.known();
        let goes_on = known.work == work;
        if goes_on {
            known.stage = stage;
        }
        goes_on
    }

    /// The end of a look: the newer version, if there is one.
    pub fn offer(&self, work: u64, offer: Option<Offer>) -> bool {
        let stage = match offer {
            Some(_) => Stage::Available,
            None => Stage::Current,
        };
        let mut known = self.known();
        let goes_on = known.work == work;
        if goes_on {
            (known.stage, known.offer) = (stage, offer);
        }
        goes_on
    }

    /// Only a download can be cancelled. True when there was one.
    pub fn cancel(&self) -> bool {
        let mut known = self.known();
        let loading = matches!(known.stage, Stage::Downloading(..));
        if loading {
            known.stage = Stage::Available;
            known.work += 1;
        }
        loading
    }

    /// For the page.
    pub fn told(&self) -> Value {
        let known = self.known();
        let mut told = known.stage.told();
        if let Some((version, notes)) = &known.offer {
            told["version"] = json!(version);
            told["notes"] = json!(notes);
        }
        told
    }
}

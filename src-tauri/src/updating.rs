//! The updates at work: it looks for a newer version, downloads it and starts its installer. The
//! rules and the state are in update.rs. Nothing is downloaded before the user asks for it.

use crate::pages::{Shared, DASHBOARD};
use crate::reading::USER_AGENT;
use monitor_core::egress::{Egress, Policy};
use monitor_http::UreqTransport;
use monitor_reader::journal::{Journal, Level};
use monitor_reader::probe::home_folder;
use monitor_reader::session::now_unix;
use serde_json::Value;
use std::env::consts::{ARCH, OS};
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};
use tauri::{command, AppHandle, Emitter, Manager};
use toktach::install::put;
use toktach::release::{ask, is_ours, newer, Release};
use toktach::update::{remove_left, rules, Fault, Progress, Rules, Stage, MOST_BYTES};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a start without a network, and to follow the choice of the user.
const HOUR: Duration = Duration::from_secs(60 * 60);
const ANSWER_WITHIN: Duration = Duration::from_secs(30);
/// The description of a version is a page of text.
const LONGEST_ANSWER: u64 = 256 * 1024;

/// Present only in a build that has an address for its updates.
struct Updates {
    rules: Rules,
    progress: Progress,
    found: Mutex<Option<Release>>,
    /// What a newer version takes the place of, or the folder where its installer is left.
    place: PathBuf,
}

/// A failure, and why in words for the journal.
type Failed = (Fault, String);

fn note(app: &AppHandle, level: Level, text: &str) {
    let mut journal = Journal::new(&home_folder());
    journal.set_offset(app.state::<Shared>().offset());
    journal.note(now_unix(), level, &format!("update {text}"));
}

/// For the page; null when this build has no updates.
pub fn told(app: &AppHandle) -> Value {
    app.try_state::<Updates>()
        .map_or(Value::Null, |updates| updates.progress.told())
}

fn show(app: &AppHandle) {
    if let Err(error) = app.emit_to(DASHBOARD, "update", told(app)) {
        eprintln!("the state of the update did not reach the page: {error}");
    }
}

fn step(app: &AppHandle, work: u64, stage: Stage) -> bool {
    let goes_on = app.state::<Updates>().progress.step(work, stage);
    if goes_on {
        show(app);
    }
    goes_on
}

fn fail(app: &AppHandle, work: u64, fault: Fault, why: &str) {
    if step(app, work, Stage::Failed(fault)) {
        note(app, Level::Warning, &format!("failed: {why}"));
    }
}

fn exit(rules: &Rules, timeout: Duration, longest: u64) -> Egress<UreqTransport> {
    let policy = Policy {
        allowed_hosts: rules.hosts.clone(),
        timeout,
        max_body: longest as usize,
        user_agent: USER_AGENT.into(),
    };
    Egress::new(UreqTransport, policy)
}

fn look(rules: &Rules) -> Result<Option<Release>, Failed> {
    let egress = exit(rules, ANSWER_WITHIN, LONGEST_ANSWER);
    let answer = ask(&egress, &rules.address, &mut |_, _| true);
    let answer = answer.map_err(|why| (Fault::Network, why))?;
    newer(&answer, env!("CARGO_PKG_VERSION"), &format!("{OS}-{ARCH}"))
        .map_err(|fault| (fault, "the answer has another form".into()))
}

fn check(app: &AppHandle) {
    let Some(work) = app.state::<Updates>().progress.begin(Stage::Checking) else {
        return;
    };
    show(app);
    let app = app.clone();
    thread::spawn(move || {
        let updates = app.state::<Updates>();
        let found = match look(&updates.rules) {
            Ok(found) => found,
            Err((fault, why)) => return fail(&app, work, fault, &why),
        };
        let offer = found
            .as_ref()
            .map(|release| (release.version.clone(), release.notes.clone()));
        if let Some((version, _)) = &offer {
            note(&app, Level::Info, &format!("found {version}"));
        }
        *updates.found.lock().unwrap_or_else(PoisonError::into_inner) = found;
        updates.progress.offer(work, offer);
        show(&app);
    });
}

/// The bytes of the file, only if they are ours. It stops by itself when it was cancelled.
fn download(app: &AppHandle, work: u64, release: &Release) -> Result<Vec<u8>, Failed> {
    let updates = app.state::<Updates>();
    let mut shown = 0;
    let mut heard = |got: u64, total: Option<u64>| {
        let stage = Stage::Downloading(got, total);
        let part = got * 100 / total.unwrap_or(got).max(1);
        if part == shown {
            return stage.fits() && updates.progress.step(work, stage);
        }
        shown = part;
        stage.fits() && step(app, work, stage)
    };
    let egress = exit(&updates.rules, HOUR, MOST_BYTES);
    let file = ask(&egress, &release.address, &mut heard).map_err(|why| (Fault::Network, why))?;
    if is_ours(&file, release, &updates.rules.key) {
        Ok(file)
    } else {
        Err((Fault::Signature, "the file is not ours".into()))
    }
}

/// The program ends here, and the new one opens.
#[cfg(windows)]
fn restart(_app: &AppHandle, installer: PathBuf) -> io::Result<()> {
    toktach::install::start(&installer)?;
    std::process::exit(0)
}

#[cfg(not(windows))]
fn restart(app: &AppHandle, _program: PathBuf) -> io::Result<()> {
    // The new copy must find the place of the only one free.
    let _ = app.state::<std::fs::File>().unlock();
    app.restart()
}

fn install(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let found = updates.found.lock().unwrap_or_else(PoisonError::into_inner);
    let start = Stage::Downloading(0, None);
    let (Some(release), Some(work)) = (found.clone(), updates.progress.begin(start)) else {
        return;
    };
    show(app);
    let app = app.clone();
    thread::spawn(move || {
        let file = match download(&app, work, &release) {
            Ok(file) => file,
            Err((fault, why)) => return fail(&app, work, fault, &why),
        };
        if !step(&app, work, Stage::Installing) {
            return;
        }
        note(&app, Level::Info, &format!("installs {}", release.version));
        let placed = put(&app.state::<Updates>().place, &release.version, &file);
        if let Err(error) = placed.and_then(|placed| restart(&app, placed)) {
            fail(&app, work, Fault::Install, &error.to_string());
        }
    });
}

fn cancel(app: &AppHandle) {
    if app.state::<Updates>().progress.cancel() {
        show(app);
    }
}

/// What the user asked for in the dashboard.
#[command]
pub fn update(wish: String, app: AppHandle) -> Result<(), String> {
    if app.try_state::<Updates>().is_none() {
        return Err("no updates in this build".into());
    }
    match wish.as_str() {
        "check" => check(&app),
        "install" => install(&app),
        "cancel" => cancel(&app),
        _ => return Err("unknown wish".into()),
    }
    Ok(())
}

/// Once a day while the user wants it. The clock of the system also counts the time asleep.
fn look_every_day(app: AppHandle) {
    // The journal writes the hours of the user, which a page says.
    app.state::<Shared>().wait_for_offset();
    let mut last: Option<SystemTime> = None;
    loop {
        // At the start after an update its installer may still be open: the next time does it.
        remove_left(&std::env::temp_dir());
        let wanted = app.state::<Shared>().choice("updates").as_deref() != Some("off");
        let due = last.is_none_or(|then| then.elapsed().is_ok_and(|past| past >= DAY));
        if wanted && due {
            check(&app);
            last = Some(SystemTime::now());
        }
        thread::sleep(HOUR);
        if told(&app)["fault"] == "network" {
            last = None;
        }
    }
}

#[cfg(windows)]
fn place(_app: &AppHandle) -> Option<PathBuf> {
    Some(std::env::temp_dir())
}

/// On Linux only the program made of one file can take the place of itself.
#[cfg(not(windows))]
fn place(app: &AppHandle) -> Option<PathBuf> {
    app.env().appimage.map(PathBuf::from)
}

/// Without an address in the settings of the build nothing starts and nothing is asked.
pub fn set_up(app: &AppHandle) -> tauri::Result<()> {
    let plugins = serde_json::to_value(&app.config().plugins)?;
    let (Some(rules), Some(place)) = (rules(&plugins), place(app)) else {
        return Ok(());
    };
    app.manage(Updates {
        rules,
        progress: Progress::default(),
        found: Mutex::default(),
        place,
    });
    let app = app.clone();
    thread::spawn(move || look_every_day(app));
    Ok(())
}

//! TokTach: the bar docked to a side of the screen, and the dashboard.
//!
//! This program joins two parts that do not know each other: `monitor-reader`, which gives data
//! and never text, and the interface, which draws what it is given.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod loader;
mod pages;
mod reading;
mod updating;

use monitor_reader::journal::Journal;
use monitor_reader::link::{Links, Offers, TELL};
use monitor_reader::probe::home_folder;
use monitor_reader::session::{now_unix, Session};
use pages::Shared;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use tauri::{App, Manager};
use toktach::startup::Startup;
use toktach::store::only_one;

/// Asks for the report of what happened, without opening a window.
const REPORT: [&str; 1] = ["report"];

/// Asks to take back the links with the programs of the AIs and the opening with the computer: the
/// uninstaller does it.
const UNLINK: [&str; 1] = ["unlink"];

fn set_up(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let folder = app.path().app_config_dir()?;
    let Some(place) = only_one(&folder.join("running.lock"))? else {
        // Another copy already shows the bar.
        app.handle().exit(0);
        return Ok(());
    };
    app.manage(place);
    let (wish, wishes) = channel();
    app.manage(Shared::new(folder.join("settings.json"), wish));
    let catalog = app.path().resource_dir()?.join("catalog");
    pages::make_bar(app.handle())?;
    let saved = app.path().app_local_data_dir()?.join("read.json");
    let links = Links::new(home_folder(), std::env::current_exe()?);
    let session = Session::saved_at(saved)
        .with_offers(Offers::new(links))
        .with_journal(Journal::new(&home_folder()));
    reading::keep_reading(app.handle().clone(), catalog, session, wishes);
    updating::set_up(app.handle())?;
    Ok(())
}

/// On Wayland a program cannot choose where its window stands nor keep it in front. The layer for
/// the programs of X11 can, so it is used unless the user chose otherwise.
#[cfg(target_os = "linux")]
fn choose_display() {
    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
}

/// Started by the status line of another program, only to keep the limits it gives. It says nothing
/// if this fails: what it writes would be shown there.
fn tell() {
    let links = Links::new(home_folder(), PathBuf::new());
    let kept = links.tell(std::io::stdin(), now_unix());
    std::process::exit(i32::from(kept.is_err()));
}

/// The report goes where the user finds what was downloaded or, without that folder, at home.
fn report(home: &Path) {
    let made = pages::write_report(Some(home.join("Downloads")), 0, None);
    std::process::exit(i32::from(made.is_err()));
}

fn unlink() {
    let program = std::env::current_exe().unwrap_or_default();
    let left = Links::new(home_folder(), program).leave();
    let removed = Startup::new().map_or(Ok(()), |startup| startup.set(false));
    std::process::exit(i32::from(left.is_err() || removed.is_err()));
}

fn main() {
    if std::env::args().skip(1).eq(UNLINK) {
        unlink();
    }
    if std::env::args().skip(1).eq(TELL) {
        tell();
    }
    if std::env::args().skip(1).eq(REPORT) {
        report(&home_folder());
    }
    #[cfg(target_os = "linux")]
    choose_display();
    let program = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            pages::start,
            pages::fit,
            pages::keep,
            pages::link,
            pages::export,
            pages::read,
            pages::startup,
            pages::open_dashboard,
            pages::bar_menu,
            updating::update
        ])
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => pages::show_dashboard(app.clone()),
            "quit" => app.exit(0),
            _ => {}
        })
        .setup(set_up)
        .run(tauri::generate_context!());
    if let Err(error) = program {
        eprintln!("TokTach cannot start: {error}");
        std::process::exit(1);
    }
}

//! The reading of this machine, again and again, away from the window.

use crate::pages::{place_bar, Shared, VERSION};
use monitor_core::egress::Egress;
use monitor_core::fetch::route_policy;
use monitor_core::route::RouteSpec;
use monitor_http::UreqTransport;
use monitor_reader::journal::{Journal, Level};
use monitor_reader::link::Wish;
use monitor_reader::probe::home_folder;
use monitor_reader::reading::Preferences;
use monitor_reader::session::{now_unix, Period, Session};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const EVERY: Duration = Duration::from_secs(60);
/// How often to look at what runs on this machine, between two readings.
const GLANCE: Duration = Duration::from_secs(5);
const DAYS: usize = 30;
/// By then a page has said how far its clock is from UTC, unless something is wrong.
const PAGES_WITHIN: Duration = Duration::from_secs(10);
pub const USER_AGENT: &str = concat!("toktach/", env!("CARGO_PKG_VERSION"));

fn make_egress(route: &RouteSpec) -> Egress<UreqTransport> {
    Egress::new(UreqTransport, route_policy(route, USER_AGENT))
}

fn read(session: &mut Session, catalog: &Path, utc_offset: i32) -> Value {
    let period = Period {
        days: DAYS,
        utc_offset,
        ask: true,
    };
    let read = session.read(catalog, &Preferences::default(), &period, make_egress);
    // The pages say that the data cannot be read when there is no snapshot.
    read.unwrap_or_else(|error| json!({ "problems": [format!("catalog {}", error.kind())] }))
}

/// Keeps the reading for the pages that open later, and sends it to those already open.
fn show(app: &AppHandle, reading: &Value) {
    app.state::<Shared>().set_reading(reading.clone());
    if let Err(error) = app.emit("reading", reading) {
        eprintln!("the reading did not reach the pages: {error}");
    }
}

/// Written with the hour of the user, which a page says. A program without pages says it all the
/// same, because then it matters more.
fn note_start(app: &AppHandle, started: i64) {
    let mut journal = Journal::new(&home_folder());
    journal.set_offset(
        app.state::<Shared>()
            .offset_within(PAGES_WITHIN)
            .unwrap_or(0),
    );
    let text = format!("start {VERSION} {}", std::env::consts::OS);
    journal.note(started, Level::Info, &text);
}

/// Starts when a page says how far its clock is from UTC, and ends with the program.
pub fn keep_reading(
    app: AppHandle,
    catalog: PathBuf,
    mut session: Session,
    wishes: Receiver<(String, Wish)>,
) {
    let started = now_unix();
    thread::spawn(move || {
        note_start(&app, started);
        loop {
            let offset = app.state::<Shared>().wait_for_offset();
            let mut reading = read(&mut session, &catalog, offset);
            show(&app, &reading);
            // The screen may have changed since the last time.
            place_bar(&app);
            let next = Instant::now() + EVERY;
            while Instant::now() < next {
                let changed = match wishes.recv_timeout(GLANCE) {
                    Ok((ai, wish)) => Some(session.link(&ai, wish)),
                    Err(_) => session.glance(make_egress),
                };
                if let Some(snapshot) = changed {
                    reading["snapshot"] = snapshot;
                    show(&app, &reading);
                }
            }
        }
    });
}

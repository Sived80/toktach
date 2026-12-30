//! The two windows and what their pages may ask.

use monitor_reader::journal::{Fault, Journal, Level};
use monitor_reader::link::{by_hand, Wish};
use monitor_reader::probe::home_folder;
use monitor_reader::sealed::PublicKey;
use monitor_reader::session::now_unix;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::utils::config::Color;
use tauri::{
    command, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
#[cfg(windows)]
use toktach::place::part_of;
use toktach::place::{frame, Rect, Side};
use toktach::startup::Startup;
use toktach::store;
use toktach::texts::Text;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const BAR: &str = "bar";
pub const DASHBOARD: &str = "dashboard";
/// The ground of the dashboard, so that it does not open white.
const GROUND: Color = Color(11, 11, 14, 255);

/// In the pixels of the page.
#[derive(Clone, Copy, PartialEq)]
struct Sizes {
    /// What is drawn now: the bar, with its panel when it is open.
    drawn: (f64, f64),
    /// The bar with the room for its panel.
    room: (f64, f64),
}

#[derive(Default)]
struct Known {
    utc_offset: Option<i32>,
    reading: Value,
    settings: Value,
    /// The sizes asked by the bar, once it has something to show.
    bar: Option<Sizes>,
}

/// What the windows and the reader have in common.
pub struct Shared {
    known: Mutex<Known>,
    offset_known: Condvar,
    settings_file: PathBuf,
    /// To the reader, which alone touches the programs of the AIs.
    wishes: Sender<(String, Wish)>,
}

impl Shared {
    pub fn new(settings_file: PathBuf, wishes: Sender<(String, Wish)>) -> Shared {
        let settings = store::load(&settings_file).unwrap_or_else(|error| {
            eprintln!("the settings cannot be read, so the defaults are used: {error}");
            json!({})
        });
        Shared {
            known: Mutex::new(Known {
                settings,
                ..Known::default()
            }),
            offset_known: Condvar::new(),
            settings_file,
            wishes,
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wait_for_offset(&self) -> i32 {
        let mut known = self.known();
        loop {
            if let Some(offset) = known.utc_offset {
                return offset;
            }
            known = self
                .offset_known
                .wait(known)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// None when no page has said it in this time.
    pub fn offset_within(&self, limit: Duration) -> Option<i32> {
        let unknown = |known: &mut Known| known.utc_offset.is_none();
        let waited = self
            .offset_known
            .wait_timeout_while(self.known(), limit, unknown);
        waited.unwrap_or_else(PoisonError::into_inner).0.utc_offset
    }

    /// In minutes; that of UTC until a page says it.
    pub fn offset(&self) -> i32 {
        self.known().utc_offset.unwrap_or(0)
    }

    pub fn set_reading(&self, reading: Value) {
        self.known().reading = reading;
    }

    pub fn choice(&self, name: &str) -> Option<String> {
        self.known().settings[name].as_str().map(String::from)
    }
}

/// Says what went wrong and goes on: the bar is worth showing even a little out of place.
fn report(what: &str, result: tauri::Result<()>) {
    if let Err(error) = result {
        eprintln!("{what}: {error}");
    }
}

/// What a page needs to begin: the choices of the user, the last reading, null if none yet, and what
/// is known of a newer version, null in a build without updates, and whether a report can be closed
/// for the developer.
#[command]
pub fn start(utc_offset: i32, app: AppHandle) -> Value {
    let carried = app.path().resource_dir();
    let extension = carried.map(|folder| folder.join("claude-extension")).ok();
    let line = extension.and_then(|folder| by_hand(&home_folder(), &folder));
    let shared = app.state::<Shared>();
    let mut known = shared.known();
    known.utc_offset = Some(utc_offset);
    shared.offset_known.notify_all();
    let update = crate::updating::told(&app);
    json!({ "settings": known.settings, "reading": known.reading, "update": update,
        "sealsReports": report_key(&app).is_some(), "byHand": line })
}

/// The bar, or the bar with its panel open, is as large as `drawn`.
#[command]
pub fn fit(drawn: (f64, f64), room: (f64, f64), app: AppHandle) {
    let sizes = Sizes { drawn, room };
    let before = app.state::<Shared>().known().bar.replace(sizes);
    place_bar(&app);
    if before.is_none() {
        show_bar(&app, !dashboard_covers(&app));
    }
}

pub fn place_bar(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let side = Side::from_name(shared.choice("side").as_deref());
    let sizes = shared.known().bar;
    if let (Some(bar), Some(sizes)) = (app.get_webview_window(BAR), sizes) {
        report("the bar cannot be placed", move_to(&bar, side, sizes));
    }
}

/// Where a part of the window can be shown, the window keeps its place and its size when the panel
/// opens; elsewhere it grows.
fn move_to(bar: &WebviewWindow, side: Side, sizes: Sizes) -> tauri::Result<()> {
    let Some(screen) = bar.primary_monitor()? else {
        return Ok(());
    };
    let free = screen.work_area();
    let area = Rect {
        x: free.position.x,
        y: free.position.y,
        width: free.size.width as i32,
        height: free.size.height as i32,
    };
    let scale = screen.scale_factor();
    let size = if cfg!(windows) {
        sizes.room
    } else {
        sizes.drawn
    };
    let place = frame(area, side, size, scale);
    bar.set_position(PhysicalPosition::new(place.x, place.y))?;
    bar.set_size(PhysicalSize::new(place.width as u32, place.height as u32))?;
    #[cfg(windows)]
    crate::clip::show_only(bar, part_of(place, side, sizes.drawn, scale))?;
    Ok(())
}

/// The dashboard shows all that the bar does: while it is open and not reduced, the bar makes room
/// for it. The focus must not count here: hiding and showing a window moves it, in a circle.
fn dashboard_covers(app: &AppHandle) -> bool {
    app.get_webview_window(DASHBOARD)
        .is_some_and(|dashboard| !dashboard.is_minimized().unwrap_or(false))
}

fn show_bar(app: &AppHandle, visible: bool) {
    let ready = app.state::<Shared>().known().bar.is_some();
    let Some(bar) = app.get_webview_window(BAR).filter(|_| ready) else {
        return;
    };
    if bar.is_visible().unwrap_or(!visible) != visible {
        let done = if visible { bar.show() } else { bar.hide() };
        report("the bar cannot be shown or hidden", done);
    }
}

/// The old layer goes first: leaving either of them takes the window away from the front.
fn apply_layer(bar: &WebviewWindow, behind: bool) -> tauri::Result<()> {
    if behind {
        bar.set_always_on_top(false)?;
        bar.set_always_on_bottom(true)
    } else {
        bar.set_always_on_bottom(false)?;
        bar.set_always_on_top(true)
    }
}

/// The dashboard changed the settings: they are kept, and the bar follows them at once.
#[command]
pub fn keep(settings: Value, app: AppHandle) -> Result<(), String> {
    let settings = store::checked(settings).map_err(|error| error.to_string())?;
    let shared = app.state::<Shared>();
    shared.known().settings = settings.clone();
    if let Some(bar) = app.get_webview_window(BAR) {
        let behind = settings["layer"] == "behind";
        report("the bar cannot change layer", apply_layer(&bar, behind));
        report(
            "the bar did not get the settings",
            bar.emit("settings", &settings),
        );
    }
    store::save(&shared.settings_file, &settings).map_err(|error| error.to_string())
}

/// The user chose what to do with the other way to the limits of an AI.
#[command]
pub fn link(ai: String, wish: String, app: AppHandle) -> Result<(), String> {
    let wish = Wish::from_name(&wish).ok_or("unknown wish")?;
    let wishes = &app.state::<Shared>().wishes;
    wishes.send((ai, wish)).map_err(|error| error.to_string())
}

/// The key of who looks into the problems, from the settings of the build.
fn report_key(app: &AppHandle) -> Option<PublicKey> {
    let report = app.config().plugins.0.get("report")?;
    PublicKey::from_text(report.get("pubkey")?.as_str()?)
}

/// Write the report of what happened among the downloads or, without that folder, at home. The
/// answer is where, "downloads" or "home", and the name of the file.
pub fn write_report(
    downloads: Option<PathBuf>,
    utc_offset: i32,
    key: Option<&PublicKey>,
) -> Result<Value, Fault> {
    let home = home_folder();
    let mut journal = Journal::new(&home);
    journal.set_offset(utc_offset);
    let (place, folder) = match downloads.filter(|folder| folder.is_dir()) {
        Some(folder) => ("downloads", folder),
        None => ("home", home),
    };
    let file = journal.export(&folder, VERSION, now_unix(), key)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    Ok(json!({ "place": place, "name": name }))
}

/// `reader` is "developer", who alone can open the file, or "me".
#[command]
pub fn export(reader: String, app: AppHandle) -> Result<Value, String> {
    let key = match reader.as_str() {
        "developer" => Some(report_key(&app).ok_or("no key in this build")?),
        "me" => None,
        _ => return Err("unknown reader".into()),
    };
    let offset = app.state::<Shared>().offset();
    let downloads = app.path().download_dir().ok();
    let made = write_report(downloads, offset, key.as_ref());
    Ok(made.unwrap_or_else(|fault| json!({ "fault": fault.name() })))
}

/// Open a text of the licenses, "license" or "others".
#[command]
pub fn read(which: String, app: AppHandle) -> Result<(), String> {
    let text = Text::from_name(&which).ok_or("unknown text")?;
    let resources = app
        .path()
        .resource_dir()
        .map_err(|error| error.to_string())?;
    text.open(&resources)
        .map_err(|error| error.kind().to_string())
}

/// Whether the program opens with the computer, after doing what the user wants about it. None if
/// the system does not say it.
#[command]
pub fn startup(wanted: Option<bool>, app: AppHandle) -> Option<&'static str> {
    let startup = Startup::new()?;
    let done = wanted.map_or(Ok(()), |wanted| startup.set(wanted));
    let state = done.and_then(|()| startup.state());
    if let Err(error) = &state {
        let mut journal = Journal::new(&home_folder());
        journal.set_offset(app.state::<Shared>().offset());
        let what = format!("startup failed: {}", error.kind());
        journal.note(now_unix(), Level::Warning, &what);
    }
    state
        .or_else(|_| startup.state())
        .ok()
        .map(|state| state.name())
}

#[command]
pub fn open_dashboard(app: AppHandle) {
    show_dashboard(app);
}

/// A window cannot be made while the event that asks for it is being served.
pub fn show_dashboard(app: AppHandle) {
    thread::spawn(move || {
        let done = match app.get_webview_window(DASHBOARD) {
            Some(open) => open.unminimize().and_then(|()| open.set_focus()),
            None => make_dashboard(&app),
        };
        report("the dashboard cannot be opened", done);
    });
}

fn make_dashboard(app: &AppHandle) -> tauri::Result<()> {
    let page = WebviewUrl::App("host/dashboard.html".into());
    let dashboard = WebviewWindowBuilder::new(app, DASHBOARD, page)
        .title("TokTach")
        .inner_size(1180.0, 760.0)
        .min_inner_size(420.0, 480.0)
        .maximized(true)
        .theme(Some(Theme::Dark))
        .background_color(GROUND)
        .build()?;
    show_bar(app, false);
    let app = app.clone();
    dashboard.on_window_event(move |event| match event {
        WindowEvent::Resized(_) => show_bar(&app, !dashboard_covers(&app)),
        WindowEvent::Destroyed => show_bar(&app, true),
        _ => {}
    });
    Ok(())
}

/// The bar has no frame of its own: this is the way out of the program.
#[command]
pub fn bar_menu(open: String, quit: String, window: WebviewWindow) -> Result<(), String> {
    let make = || {
        let open = MenuItem::with_id(&window, "open", &open, true, None::<&str>)?;
        let quit = MenuItem::with_id(&window, "quit", &quit, true, None::<&str>)?;
        window.popup_menu(&Menu::with_items(&window, &[&open, &quit])?)
    };
    make().map_err(|error: tauri::Error| error.to_string())
}

/// Hidden until its page says how large it is. It never takes the keyboard from another program.
pub fn make_bar(app: &AppHandle) -> tauri::Result<()> {
    let page = WebviewUrl::App("host/bar.html".into());
    let bar = WebviewWindowBuilder::new(app, BAR, page)
        .title("TokTach")
        .visible(false)
        .focused(false)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        // Without it Windows paints a title bar of the old kind, seen through the clear corners.
        .no_redirection_bitmap(true)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .build()?;
    let behind = app.state::<Shared>().choice("layer").as_deref() == Some("behind");
    apply_layer(&bar, behind)?;
    let app = app.clone();
    bar.on_window_event(move |event| {
        match event {
            WindowEvent::ScaleFactorChanged { .. } => place_bar(&app),
            // Without the bar there would be no way back to the program.
            WindowEvent::CloseRequested { .. } => app.exit(0),
            _ => {}
        }
    });
    Ok(())
}

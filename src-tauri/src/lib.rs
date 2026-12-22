use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_global_shortcut::Shortcut;
use tauri_plugin_sql::{Migration, MigrationKind};

mod sources;
#[cfg(test)]
mod tests;

const DEFAULT_QUICK_ADD_SHORTCUT: &str = "ctrl+alt+n";
const DEFAULT_LIST_SHORTCUT: &str = "ctrl+alt+l";

/// The schema, shared with the frontend tests that run the real SQL. sqlx
/// stores a checksum of every applied migration and refuses to open a
/// database whose shipped migration changed, so these files must never be
/// edited, not even their whitespace (.gitattributes keeps them LF) — add a
/// new file for every schema change.
const MIGRATION_1_SQL: &str = include_str!("../migrations/0001_create_schema.sql");
const MIGRATION_2_SQL: &str = include_str!("../migrations/0002_add_notes.sql");
const MIGRATION_3_SQL: &str = include_str!("../migrations/0003_add_external_source_columns.sql");
const MIGRATION_4_SQL: &str = include_str!("../migrations/0004_track_data_source_syncs.sql");

/// Import files larger than this are rejected — a todo list is a few KB.
const MAX_IMPORT_BYTES: u64 = 200 * 1024;

const TRAY_DARK: tauri::image::Image<'static> = tauri::include_image!("./icons/tray-dark-32.png");

/// Whether the Windows taskbar (and tray area) is in light mode. The taskbar
/// follows the *system* theme (`SystemUsesLightTheme`), which can differ from
/// the app theme (`AppsUseLightTheme`) in Custom personalization mode, so the
/// registry is read directly. A missing value defaults to a dark taskbar.
#[cfg(windows)]
fn taskbar_is_light() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value("SystemUsesLightTheme"))
        .map(|value: u32| value == 1)
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn taskbar_is_light() -> bool {
    false
}

/// Fields missing from settings.json fall back to `Settings::default()`.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    hour24: bool,
    /// Look for a newer release at startup, daily and when the popup opens.
    /// On by default; the tray's "Check for updates…" works regardless.
    auto_update_check: bool,
    quick_add_shortcut: String,
    list_shortcut: String,
    /// Language due dates are typed in: "auto" (the Windows display
    /// language), "en" or "de".
    date_language: String,
    /// Where to look for `latest.json` instead of the latest GitHub release.
    /// Not exposed in the UI: a hand-edited settings.json entry for testing
    /// pre-releases, e.g. `https://github.com/hel800/purser/releases/download/v0.4.1-beta.2/latest.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    update_endpoint: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hour24: true,
            auto_update_check: true,
            quick_add_shortcut: DEFAULT_QUICK_ADD_SHORTCUT.into(),
            list_shortcut: DEFAULT_LIST_SHORTCUT.into(),
            date_language: "auto".into(),
            update_endpoint: None,
        }
    }
}

/// Settings as sent to the webviews — includes display-ready shortcut
/// strings so combo formatting lives in one place (the tray uses it too).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsDto {
    hour24: bool,
    auto_update_check: bool,
    quick_add_shortcut: String,
    list_shortcut: String,
    quick_add_pretty: String,
    list_pretty: String,
    date_language: String,
}

impl From<&Settings> for SettingsDto {
    fn from(s: &Settings) -> Self {
        Self {
            hour24: s.hour24,
            auto_update_check: s.auto_update_check,
            quick_add_shortcut: s.quick_add_shortcut.clone(),
            list_shortcut: s.list_shortcut.clone(),
            quick_add_pretty: pretty_shortcut(&s.quick_add_shortcut),
            list_pretty: pretty_shortcut(&s.list_shortcut),
            date_language: s.date_language.clone(),
        }
    }
}

/// The app menu's entries whose text follows the settings: the two global
/// shortcuts, shown as accelerator text.
#[derive(Clone)]
struct AppMenuItems {
    add: MenuItem<tauri::Wry>,
    list: MenuItem<tauri::Wry>,
}

/// The tray menu's `AppMenuItems`, so their accelerator text can be
/// refreshed when a shortcut changes.
struct TrayItems(Mutex<Option<AppMenuItems>>);

/// True while a logo menu (`show_app_menu`) is open over a window. The window
/// must not hide meanwhile, as it would on losing focus.
struct AppMenuOpen(AtomicBool);

/// Label of the window that opened the keyboard-shortcut sheet, if it is
/// open. Kept so the caller stays visible underneath (modal behavior) and
/// regains focus when the sheet closes.
struct SheetOwner(Mutex<Option<String>>);

/// Label of the window that opened About, if it is open: the same modal
/// behavior as the keyboard-shortcut sheet (`SheetOwner`).
struct AboutOwner(Mutex<Option<String>>);

/// Label of the window that opened Settings, if it is open: the same modal
/// behavior as About.
struct SettingsOwner(Mutex<Option<String>>);

/// True while the help sheet or Settings is recording a combo. A combo owned
/// by another application triggers that app and steals focus — in that case
/// the window must stay open (the frontend stops the recording and explains)
/// instead of silently disappearing.
struct Capturing(AtomicBool);

/// True while the full-size view's print dialog is open. The dialog takes
/// focus from the view, which must not hide (as it would on any other blur)
/// or the dialog disappears with it.
struct Printing(AtomicBool);

/// The view and filters handed from the popup to the full-size view. Kept
/// here for the view to pull, since an event sent before its webview has
/// mounted (L right after startup) would be lost.
struct ListState(Mutex<serde_json::Value>);

/// True from opening the import file dialog until the popup webview reports
/// the import finished, so a second menu click can't start a parallel one.
struct Importing(AtomicBool);

/// Guards against `Importing` getting stuck: the file content goes to the
/// popup webview as an event, which has no delivery guarantee (no listener
/// yet, webview reloading). The webview acknowledges with `import_started`;
/// if that doesn't arrive within `IMPORT_ACK_TIMEOUT`, the import is given
/// up. The generation tells a late watchdog apart from a newer import.
struct ImportAck {
    generation: AtomicU32,
    acked: AtomicBool,
}

const IMPORT_ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

fn settings_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("settings.json"))
}

/// Returns the stored settings and whether this is the first run.
fn load_settings(app: &AppHandle) -> (Settings, bool) {
    match settings_path(app) {
        Some(path) => read_settings_file(&path),
        None => (Settings::default(), false),
    }
}

/// Reads `path`; a missing file means the first run.
///
/// A broken `settings.json` would otherwise be silently replaced by defaults
/// on the next save — the user's choices gone without a word. Instead, log
/// the parse error and move the file aside to `settings.json.bak` so the
/// original is still recoverable.
fn read_settings_file(path: &std::path::Path) -> (Settings, bool) {
    match std::fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<Settings>(&raw) {
            Ok(mut settings) => {
                // A hand-edited value like "fr" would leave no option
                // selected in Settings while the frontend falls back to
                // Automatic.
                if !DATE_LANGUAGES.contains(&settings.date_language.as_str()) {
                    settings.date_language = "auto".into();
                }
                (settings, false)
            }
            Err(e) => {
                eprintln!("settings.json unreadable ({e}); backing up to settings.json.bak and starting with defaults");
                let bak = path.with_file_name("settings.json.bak");
                if let Err(e) = std::fs::rename(path, &bak) {
                    eprintln!("could not back up settings.json: {e}");
                }
                (Settings::default(), false)
            }
        },
        Err(_) => (Settings::default(), true),
    }
}

fn save_settings(app: &AppHandle, settings: &Settings) {
    if let Some(path) = settings_path(app) {
        write_settings_file(&path, settings);
    }
}

fn write_settings_file(path: &std::path::Path, settings: &Settings) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(raw) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, raw);
    }
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Mutex<Settings>>) -> SettingsDto {
    SettingsDto::from(&*state.lock().unwrap())
}

#[tauri::command]
fn open_about(window: WebviewWindow, app: AppHandle) {
    show_dialog(&app, "about", Some(window.label().to_string()));
}

#[tauri::command]
fn close_about(app: AppHandle) {
    close_dialog(&app, "about");
}

/// `Ctrl+,` in the popup, quick-add or full-size view.
#[tauri::command]
fn open_settings(window: WebviewWindow, app: AppHandle) {
    show_dialog(&app, "settings", Some(window.label().to_string()));
}

#[tauri::command]
fn close_settings(app: AppHandle) {
    close_dialog(&app, "settings");
}

/// The values `date_language` may take.
const DATE_LANGUAGES: [&str; 3] = ["auto", "en", "de"];

/// What the Settings window changes: each field only when present.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsChange {
    hour24: Option<bool>,
    auto_update_check: Option<bool>,
    date_language: Option<String>,
}

impl SettingsChange {
    /// Err for a value the settings cannot take.
    fn validate(&self) -> Result<(), String> {
        match &self.date_language {
            Some(language) if !DATE_LANGUAGES.contains(&language.as_str()) => {
                Err(format!("Unknown date language \"{language}\"."))
            }
            _ => Ok(()),
        }
    }
}

/// Applies a validated `change` to `settings`.
fn apply_settings_change(settings: &mut Settings, change: SettingsChange) {
    if let Some(hour24) = change.hour24 {
        settings.hour24 = hour24;
    }
    if let Some(check) = change.auto_update_check {
        settings.auto_update_check = check;
    }
    if let Some(language) = change.date_language {
        settings.date_language = language;
    }
}

#[tauri::command]
fn change_settings(app: AppHandle, change: SettingsChange) -> Result<(), String> {
    // validated first, so an invalid change neither saves nor notifies; then
    // applied under the lock, so a change made meanwhile is not overwritten
    change.validate()?;
    update_settings(&app, |s| apply_settings_change(s, change));
    Ok(())
}

/// Start with Windows as the Settings window shows it. It is not part of
/// `Settings`: the registry entry is the state.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AutostartDto {
    enabled: bool,
    /// false in debug builds (see `autostart_editable`)
    editable: bool,
}

fn autostart_state(app: &AppHandle) -> AutostartDto {
    AutostartDto {
        enabled: app.autolaunch().is_enabled().unwrap_or(false),
        editable: autostart_editable(),
    }
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> AutostartDto {
    autostart_state(&app)
}

/// Switches Start with Windows and returns the actual state, also when
/// switching failed. Debug builds never register their exe: it would come up
/// without its Vite dev server after login.
#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> AutostartDto {
    if autostart_editable() {
        let _ = if enabled {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        };
    }
    autostart_state(&app)
}

/// The keyboard-shortcut sheet is a small always-on-top window like About,
/// but it behaves like a modal: whichever window opened it (or the tray)
/// stays visible underneath, and the sheet hands focus back on close.
fn show_help(app: &AppHandle, owner: Option<String>) {
    if let Some(win) = app.get_webview_window("help") {
        // set the owner before taking focus, so the caller's focus-loss
        // handler sees the sheet as open and does not hide it
        *app.state::<SheetOwner>().0.lock().unwrap() = owner;
        let _ = win.center();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn help_is_open(app: &AppHandle) -> bool {
    app.state::<SheetOwner>().0.lock().unwrap().is_some()
}

/// While the help sheet records a combo, Purser's own global shortcuts are
/// unregistered so the keypress reaches the sheet's webview (where it is
/// captured by a plain keydown handler) instead of firing its action.
#[tauri::command]
fn begin_capture(app: AppHandle) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    app.state::<Capturing>().0.store(true, Ordering::Relaxed);
    let _ = app.global_shortcut().unregister_all();
}

/// Recording ended without an assignment (cancelled, or the sheet lost
/// focus): restore the registration for whatever Settings holds.
#[tauri::command]
fn end_capture(app: AppHandle) {
    app.state::<Capturing>().0.store(false, Ordering::Relaxed);
    if let Err(e) = register_both(&app) {
        eprintln!("shortcut registration: {e}");
        let _ = app.emit("purser://shortcut-error", e);
    }
}

/// (Re-)registers both global shortcuts from the current Settings, replacing
/// whatever is registered. Invalid stored combos are skipped (startup resets
/// those to defaults); a registration failure is returned for the caller to
/// revert or surface.
fn register_both(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;

    let (qa_raw, list_raw) = {
        let state = app.state::<Mutex<Settings>>();
        let s = state.lock().unwrap();
        (s.quick_add_shortcut.clone(), s.list_shortcut.clone())
    };
    let _ = app.global_shortcut().unregister_all();
    let mut problems = Vec::new();
    for raw in [&qa_raw, &list_raw] {
        if let Ok(combo) = raw.parse::<Shortcut>() {
            if let Err(e) = app.global_shortcut().register(combo) {
                problems.push(format!("{} ({e})", pretty_shortcut(raw)));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Could not register {} — the combination may be in use by another application.",
            problems.join(" and ")
        ))
    }
}

fn close_help_inner(app: &AppHandle) {
    let owner = {
        let state = app.state::<SheetOwner>();
        let mut guard = state.0.lock().unwrap();
        guard.take()
    };
    if let Some(win) = app.get_webview_window("help") {
        let _ = win.hide();
    }
    if let Some(label) = owner {
        if let Some(owner_win) = app.get_webview_window(&label) {
            if owner_win.is_visible().unwrap_or(false) {
                let _ = owner_win.set_focus();
            }
        }
    }
}

#[tauri::command]
fn open_help(window: WebviewWindow, app: AppHandle) {
    show_help(&app, Some(window.label().to_string()));
}

/// The popup's import button: same flow as the tray entry.
#[tauri::command]
fn open_import(app: AppHandle) {
    start_import(&app);
}

#[tauri::command]
fn close_help(app: AppHandle) {
    close_help_inner(&app);
}

fn toggle_quick_add(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("quickadd") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.center();
            let _ = win.show();
            let _ = win.set_focus();
            let _ = win.emit("purser://focus", ());
        }
    }
}

/// The monitor the popup lives on: the primary one, since the tray with the
/// clock is on the primary monitor on Windows. The full list opens there too.
fn popup_monitor(win: &WebviewWindow) -> Option<tauri::Monitor> {
    win.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| win.current_monitor().ok().flatten())
}

/// Bottom-right of the popup monitor's work area — directly above the
/// clock, clear of the taskbar and never spilling onto another monitor.
fn position_popup(win: &WebviewWindow) {
    let (Some(monitor), Ok(size)) = (popup_monitor(win), win.outer_size()) else {
        return;
    };
    let wa = monitor.work_area();
    let margin = (12.0 * monitor.scale_factor()).round() as i32;
    let x = wa.position.x + wa.size.width as i32 - size.width as i32 - margin;
    let y = wa.position.y + wa.size.height as i32 - size.height as i32 - margin;
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Brings the popup up above the clock and tells it to reload (it is hidden,
/// never destroyed, so its state is still there).
fn show_popup(win: &WebviewWindow) {
    position_popup(win);
    let _ = win.show();
    let _ = win.set_focus();
    let _ = win.emit("purser://refresh", ());
}

fn toggle_popup(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("popup") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            show_popup(&win);
        }
    }
}

/// Swaps the small popup for the full-size view: the same list, view-only,
/// covering the popup monitor's work area. `state` (view and filters, or
/// null for a fresh Open view) is handed over so it feels like one window.
fn show_list(app: &AppHandle, state: serde_json::Value) {
    let Some(win) = app.get_webview_window("list") else {
        return;
    };
    end_print_inner(app);
    if let Some(monitor) = popup_monitor(&win) {
        let area = monitor.work_area();
        let _ = win.set_position(area.position);
        let _ = win.set_size(area.size);
    }
    *app.state::<ListState>().0.lock().unwrap() = state;
    // tells a mounted view to pull the new state (see `list_state`)
    let _ = win.emit("purser://list-state", ());
    let _ = win.show();
    let _ = win.set_focus();
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.hide();
    }
}

/// Back from the full-size view to the small popup, keeping view and filters.
fn hide_list(app: &AppHandle, state: serde_json::Value) {
    end_print_inner(app);
    if let Some(win) = app.get_webview_window("list") {
        let _ = win.hide();
    }
    if let Some(popup) = app.get_webview_window("popup") {
        position_popup(&popup);
        let _ = popup.show();
        let _ = popup.set_focus();
        let _ = popup.emit("purser://refresh", state);
    }
}

#[tauri::command]
fn open_list(app: AppHandle, state: serde_json::Value) {
    show_list(&app, state);
}

/// The state last handed to the full-size view, or null for a fresh Open view.
#[tauri::command]
fn list_state(state: tauri::State<'_, ListState>) -> serde_json::Value {
    state.0.lock().unwrap().clone()
}

/// Called right before `window.print()`; cleared when the view regains focus
/// after the dialog closes (see `on_window_event`).
#[tauri::command]
fn begin_print(app: AppHandle) {
    app.state::<Printing>().0.store(true, Ordering::Relaxed);
}

/// Called once `window.print()` returns. If no dialog ever took focus (print
/// failed, no printer…), the focus-gain that normally clears the flag never
/// comes, and the next real blur would leave the view on top of everything.
#[tauri::command]
fn end_print(app: AppHandle) {
    end_print_inner(&app);
}

fn end_print_inner(app: &AppHandle) {
    app.state::<Printing>().0.store(false, Ordering::Relaxed);
}

#[tauri::command]
fn close_list(app: AppHandle, state: serde_json::Value) {
    hide_list(&app, state);
}

/// Payload of `purser://import`: the decoded file content, parsed and
/// inserted by the popup webview (which owns the quick-add parser and DB).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportRequest {
    file_name: String,
    csv: bool,
    content: String,
}

fn show_import_message(app: &AppHandle, kind: MessageDialogKind, text: String) {
    app.dialog()
        .message(text)
        .title("Import todos")
        .kind(kind)
        .show(|_| {});
}

/// Opens the native file dialog (tray entry "Import todos…"). The import
/// itself continues in `import_path` once a file was picked.
fn start_import(app: &AppHandle) {
    let importing = &app.state::<Importing>().0;
    if importing.swap(true, Ordering::Relaxed) {
        return; // a dialog or an import is already running
    }
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Import todos")
        // Windows appends the "(*.txt;*.csv)" pattern to the name itself
        .add_filter("Todo lists", &["txt", "csv"])
        .pick_file(move |picked| {
            let path = picked.and_then(|p| p.into_path().ok());
            match path {
                Some(path) => import_path(&handle, &path),
                None => handle
                    .state::<Importing>()
                    .0
                    .store(false, Ordering::Relaxed),
            }
        });
}

/// Validates and decodes the picked file and hands its content to the popup
/// webview. Any problem ends the import here with an error box — nothing is
/// imported from a file that can't be read in full.
fn import_path(app: &AppHandle, path: &std::path::Path) {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let result = read_import_file(path).and_then(|(csv, content)| {
        let ack = app.state::<ImportAck>();
        ack.acked.store(false, Ordering::Relaxed);
        let generation = ack.generation.fetch_add(1, Ordering::Relaxed) + 1;
        app.emit_to(
            "popup",
            "purser://import",
            ImportRequest {
                file_name: file_name.clone(),
                csv,
                content,
            },
        )
        .map_err(|e| e.to_string())?;
        watch_import_ack(app, generation, file_name.clone());
        Ok(())
    });
    if let Err(reason) = result {
        app.state::<Importing>().0.store(false, Ordering::Relaxed);
        show_import_message(
            app,
            MessageDialogKind::Error,
            format!("Could not import {file_name}: {reason}"),
        );
    }
}

/// Releases `Importing` with an error box if the popup webview has not
/// acknowledged the request of this `generation` in time.
fn watch_import_ack(app: &AppHandle, generation: u32, file_name: String) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(IMPORT_ACK_TIMEOUT);
        let ack = handle.state::<ImportAck>();
        if ack.generation.load(Ordering::Relaxed) != generation || ack.acked.load(Ordering::Relaxed)
        {
            return; // acknowledged, or a newer import took over
        }
        if handle.state::<Importing>().0.swap(false, Ordering::Relaxed) {
            show_import_message(
                &handle,
                MessageDialogKind::Error,
                format!(
                    "Could not import {file_name}: the import did not start. Please try again."
                ),
            );
        }
    });
}

/// The popup webview received the import request (see `ImportAck`).
#[tauri::command]
fn import_started(app: AppHandle) {
    app.state::<ImportAck>()
        .acked
        .store(true, Ordering::Relaxed);
}

/// Returns (is_csv, decoded text) or a user-facing reason why the file
/// can't be imported.
fn read_import_file(path: &std::path::Path) -> Result<(bool, String), String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let csv = match ext.as_str() {
        "csv" => true,
        "txt" => false,
        _ => return Err("only .txt and .csv files are supported.".into()),
    };
    let size = std::fs::metadata(path)
        .map_err(|e| format!("the file can't be read ({e})."))?
        .len();
    if size > MAX_IMPORT_BYTES {
        return Err(format!(
            "the file is larger than {} KB.",
            MAX_IMPORT_BYTES / 1024
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("the file can't be read ({e})."))?;
    let text = decode_text(&bytes);
    if text.contains('\0') {
        return Err("the file is not a text file.".into());
    }
    if text.trim().is_empty() {
        return Err("the file is empty.".into());
    }
    Ok((csv, text))
}

/// Windows-1252 code points for bytes 0x80–0x9F, where it differs from
/// Latin-1 (which has C1 control characters there). The five unassigned
/// bytes map to U+FFFD.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

/// Decodes UTF-8 (BOM stripped) and BOM-marked UTF-16 (Excel's "Unicode
/// text"); anything else that isn't valid UTF-8 is read as Windows-1252,
/// which Excel's "ANSI" CSV exports on Windows use. It is Latin-1 except for
/// 0x80–0x9F, where the euro sign, dashes and typographic quotes live.
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], from: fn([u8; 2]) -> u16| {
        // a trailing odd byte is dropped, as with chunks_exact
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| from(c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes
                .iter()
                .map(|&b| match b {
                    0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
                    _ => b as char,
                })
                .collect(),
        },
    }
}

/// Asked by the popup webview before importing many todos (the threshold is
/// `CONFIRM_ABOVE` in src/lib/import.ts).
#[tauri::command]
async fn confirm_import(app: AppHandle, file_name: String, count: u32) -> bool {
    app.dialog()
        .message(format!("Import {count} new todos from {file_name}?"))
        .title("Import todos")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Import".into(),
            "Cancel".into(),
        ))
        .blocking_show()
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Reported by the popup webview when an import ended: summarizes it in a
/// native box and then shows the list with the new todos.
#[tauri::command]
fn import_finished(
    app: AppHandle,
    file_name: String,
    imported: u32,
    skipped: u32,
    duplicates: u32,
    cancelled: bool,
    error: Option<String>,
) {
    app.state::<Importing>().0.store(false, Ordering::Relaxed);
    if cancelled {
        return;
    }
    let (kind, mut text) = match &error {
        Some(e) => (
            MessageDialogKind::Error,
            format!("Could not import {file_name}: {e}"),
        ),
        None if imported == 0 => (
            MessageDialogKind::Info,
            format!("Nothing new to import from {file_name}."),
        ),
        None => (
            MessageDialogKind::Info,
            format!(
                "Imported {} from {file_name}.",
                plural(imported, "todo", "todos")
            ),
        ),
    };
    if error.is_some() && imported > 0 {
        text.push_str(&format!(
            "\n\n{} added before the error.",
            plural(imported, "todo", "todos")
        ));
    }
    if duplicates > 0 {
        text.push_str(&format!(
            "\n\n{} not imported because {} already.",
            plural(duplicates, "todo was", "todos were"),
            if duplicates == 1 {
                "it exists"
            } else {
                "they exist"
            }
        ));
    }
    if skipped > 0 {
        text.push_str(&format!(
            "\n\n{} skipped (no text, invalid due date or already done).",
            plural(skipped, "entry", "entries")
        ));
    }
    let handle = app.clone();
    app.dialog()
        .message(text)
        .title("Import todos")
        .kind(kind)
        .show(move |_| {
            if imported > 0 {
                if let Some(win) = handle.get_webview_window("popup") {
                    show_popup(&win);
                }
            }
        });
}

/// Applies `change` to the settings, saves them and tells the webviews and
/// the tray menu.
fn update_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    let snapshot = {
        let state = app.state::<Mutex<Settings>>();
        let mut s = state.lock().unwrap();
        change(&mut s);
        s.clone()
    };
    save_settings(app, &snapshot);
    refresh_tray_items(app);
    let _ = app.emit("purser://settings-changed", SettingsDto::from(&snapshot));
}

/// The update found by `check_update`, kept until `install_update` has
/// installed it (the webview only gets the `UpdateInfo` summary).
struct PendingUpdate(Mutex<Option<tauri_plugin_updater::Update>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    version: String,
}

/// The updater from the plugin config, with the endpoint swapped for the
/// `updateEndpoint` setting if one is present.
fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    use tauri_plugin_updater::UpdaterExt;

    // Tauri builds the windows from tauri.conf.json right before it runs our
    // setup() hook, so the popup webview is already loading while setup() is
    // still reading settings.json. `check_update` is async and runs on the
    // tokio pool without waiting for the main thread, so a call can arrive
    // before `app.manage(Mutex::new(settings))`. The popup's startup check
    // waits for `initSettings`, which asks until setup() is done; for any
    // other early call `try_state` turns this into a plain command error
    // instead of a panic on the tokio worker.
    let endpoint = app
        .try_state::<Mutex<Settings>>()
        .ok_or_else(|| "the app is still starting".to_string())?
        .lock()
        .unwrap()
        .update_endpoint
        .clone()
        .filter(|u| !u.trim().is_empty());
    let mut builder = app.updater_builder();
    if let Some(url) = endpoint {
        let url: tauri::Url = url.parse().map_err(|e| format!("updateEndpoint: {e}"))?;
        builder = builder.endpoints(vec![url]).map_err(|e| e.to_string())?;
    }
    builder.build().map_err(|e| e.to_string())
}

/// Asks the endpoint whether a newer version exists; remembers it for
/// `install_update`. Errors (offline, no manifest yet) go to the webview,
/// which ignores them for automatic checks and shows them for manual ones.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = updater(&app)?.check().await.map_err(|e| e.to_string());
    // visible in `tauri dev` output
    match &update {
        Ok(Some(u)) => eprintln!("update check: {} available", u.version),
        Ok(None) => eprintln!("update check: up to date"),
        Err(e) => eprintln!("update check failed: {e}"),
    }
    let update = update?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
    });
    // managed a few lines after Settings in setup(); same race, same answer
    *app.try_state::<PendingUpdate>()
        .ok_or_else(|| "the app is still starting".to_string())?
        .0
        .lock()
        .unwrap() = update;
    Ok(info)
}

/// Downloads and installs the pending update, reporting the download as
/// `purser://update-progress` percentages (null while the size is unknown),
/// one event per changed value. The pending update stays until the install
/// went through, so a failed download can be retried. On Windows the
/// installer takes over and the plugin exits the app; on other platforms the
/// app restarts into the new version.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = app
        .state::<PendingUpdate>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or("no update to install")?;
    let progress = app.clone();
    let mut received: u64 = 0;
    let mut last: Option<Option<u8>> = None;
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                let percent = total.map(|t| (received * 100 / t.max(1)).min(100) as u8);
                if last != Some(percent) {
                    last = Some(percent);
                    let _ = progress.emit_to("popup", "purser://update-progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    *app.state::<PendingUpdate>().0.lock().unwrap() = None;
    let _ = app.emit_to("popup", "purser://update-progress", Some(100u8));
    app.restart();
}

/// Tray "Check for updates…". The popup webview owns the updater and shows
/// the outcome as a banner, so the popup is brought up if it is hidden.
fn check_for_updates(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("popup") {
        if !win.is_visible().unwrap_or(false) {
            show_popup(&win);
        }
        let _ = win.emit("purser://check-update", ());
    }
}

/// The owner slot of a dialog window: the label of the window that opened
/// About or Settings, while it is open. None for any other window.
fn dialog_owner<'a>(app: &'a AppHandle, label: &str) -> Option<&'a Mutex<Option<String>>> {
    match label {
        "about" => Some(&app.state::<AboutOwner>().inner().0),
        "settings" => Some(&app.state::<SettingsOwner>().inner().0),
        _ => None,
    }
}

/// About and Settings behave like the keyboard-shortcut sheet (see
/// `show_help`): the window that opened them stays visible underneath and
/// regains focus when they close (see `close_dialog` and `dismiss_dialog`).
fn show_dialog(app: &AppHandle, label: &str, owner: Option<String>) {
    let (Some(slot), Some(win)) = (dialog_owner(app, label), app.get_webview_window(label)) else {
        return;
    };
    // set before taking focus, so the owner's focus-loss handler keeps it
    *slot.lock().unwrap() = owner;
    let _ = win.center();
    let _ = win.show();
    let _ = win.set_focus();
    // the window is hidden, never destroyed: let it reload what may have
    // changed meanwhile (Start with Windows, the data sources)
    let _ = app.emit_to(label, "purser://dialog-shown", ());
}

fn dialog_is_open(app: &AppHandle, label: &str) -> bool {
    dialog_owner(app, label).is_some_and(|slot| slot.lock().unwrap().is_some())
}

/// Whether the keyboard-shortcut sheet, About or Settings is open, so the
/// window under it must stay.
fn any_dialog_open(app: &AppHandle) -> bool {
    help_is_open(app) || dialog_is_open(app, "about") || dialog_is_open(app, "settings")
}

/// Hides a dialog and releases its owner, returning the owner's window.
fn hide_dialog(app: &AppHandle, label: &str) -> Option<WebviewWindow> {
    let owner = dialog_owner(app, label)?.lock().unwrap().take();
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.hide();
    }
    owner.and_then(|owner| app.get_webview_window(&owner))
}

/// A dialog closed with ✕, Esc or Alt+F4: the owner gets its focus back.
fn close_dialog(app: &AppHandle, label: &str) {
    if let Some(owner_win) = hide_dialog(app, label) {
        if owner_win.is_visible().unwrap_or(false) {
            let _ = owner_win.set_focus();
        }
    }
}

/// How long `dismiss_dialog` waits for the owner to receive the focus.
const OWNER_FOCUS_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

/// A dialog lost focus, e.g. to a click into another app. Taking the focus
/// back for the owner would steal it from that app (or, if Windows refuses,
/// leave the owner visible but unfocused, so it would never hide). Instead
/// the owner hides too, as it would have on its own focus loss — unless the
/// click went to the owner itself. Windows hands that focus over only after
/// the dialog lost it, hence the short wait before checking.
fn dismiss_dialog(app: &AppHandle, label: &str) {
    let Some(owner_win) = hide_dialog(app, label) else {
        return;
    };
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(OWNER_FOCUS_DELAY);
        let still_needed = owner_win.is_focused().unwrap_or(false) || any_dialog_open(&handle);
        if !still_needed {
            let _ = owner_win.hide();
        }
    });
}

/// The punctuation keys a shortcut can use: the token the recorder stores,
/// the character the key carries on a US layout and its Windows virtual key.
/// Windows registers a hotkey by virtual key, and which character that key
/// carries depends on the layout: `backquote` (VK_OEM_3) is ` on a US
/// keyboard and ö on a German one.
const PUNCTUATION_KEYS: [(&str, char, u32); 11] = [
    ("semicolon", ';', 0xBA),
    ("equal", '=', 0xBB),
    ("comma", ',', 0xBC),
    ("minus", '-', 0xBD),
    ("period", '.', 0xBE),
    ("slash", '/', 0xBF),
    ("backquote", '`', 0xC0),
    ("bracketleft", '[', 0xDB),
    ("backslash", '\\', 0xDC),
    ("bracketright", ']', 0xDD),
    ("quote", '\'', 0xDE),
];

/// The character a virtual key types (unshifted) on the active keyboard
/// layout, or None if it types nothing. The layout is the foreground
/// window's: a tauri command runs on a worker thread, whose own layout is
/// the system default rather than the one the user is typing with.
#[cfg(windows)]
fn layout_char(vk: u32) -> Option<char> {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, process_id: *mut u32) -> u32;
        fn GetKeyboardLayout(thread_id: u32) -> *mut c_void;
        fn MapVirtualKeyExW(code: u32, map_type: u32, layout: *mut c_void) -> u32;
    }
    const MAPVK_VK_TO_CHAR: u32 = 2;
    // SAFETY: plain user32 queries without pointers we own; a null window
    // gives thread 0, which GetKeyboardLayout reads as the current thread
    let mapped = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, GetKeyboardLayout(thread))
    };
    // the top bit marks a dead key (^ or ´): its character is still the label
    char::from_u32(mapped & 0x7FFF_FFFF).filter(|c| *c != '\0')
}

/// Elsewhere a punctuation hotkey is registered by its US character.
#[cfg(not(windows))]
fn layout_char(_vk: u32) -> Option<char> {
    None
}

/// Human-friendly form of a stored combo ("ctrl+alt+n" → "Ctrl+Alt+N") for
/// the tray menu accelerator text and the settings.
fn pretty_shortcut(combo: &str) -> String {
    pretty_shortcut_with(combo, layout_char)
}

/// `pretty_shortcut` with the layout lookup passed in: a punctuation key is
/// shown as the character it carries on the user's keyboard ("Ö"), falling
/// back to the US one.
fn pretty_shortcut_with(combo: &str, layout_char: impl Fn(u32) -> Option<char>) -> String {
    combo
        .split('+')
        .map(|token| {
            let token = token.to_ascii_lowercase();
            if let Some((_, us_char, vk)) = PUNCTUATION_KEYS.iter().find(|(t, ..)| *t == token) {
                let label = layout_char(*vk).unwrap_or(*us_char);
                // ö → Ö, but ß stays ß: its uppercase form is "SS"
                let mut upper = label.to_uppercase();
                return match (upper.next(), upper.next()) {
                    (Some(single), None) => single.to_string(),
                    _ => label.to_string(),
                };
            }
            match token.as_str() {
                "ctrl" | "control" => "Ctrl".to_string(),
                "alt" | "option" => "Alt".to_string(),
                "shift" => "Shift".to_string(),
                "super" | "cmd" | "command" | "win" => "Win".to_string(),
                t if t.len() == 1 => t.to_uppercase(),
                t => {
                    let mut chars = t.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Texts of the tray's "Add todo" and "Show todos" items, with the current
/// shortcut as the right-aligned accelerator text.
fn tray_shortcut_labels(settings: &Settings) -> (String, String) {
    (
        format!(
            "Add todo\t{}",
            pretty_shortcut(&settings.quick_add_shortcut)
        ),
        format!("Show todos\t{}", pretty_shortcut(&settings.list_shortcut)),
    )
}

/// Start with Windows is a release-only setting: a debug build loads its
/// windows from the Vite dev server, and autostarting it after login only
/// shows "localhost refused to connect" (issue #80).
fn autostart_editable() -> bool {
    !cfg!(debug_assertions)
}

/// The executable a `Run` command starts. The autostart plugin writes
/// `C:\…\purser.exe --autostart`; older versions quoted the path.
fn autostart_command_exe(command: &str) -> &str {
    let command = command.trim();
    command
        .strip_suffix(" --autostart")
        .unwrap_or(command)
        .trim()
        .trim_matches('"')
}

/// Whether a `Run` command starts `exe` (Windows compares paths without case).
fn autostart_command_runs(command: &str, exe: &str) -> bool {
    autostart_command_exe(command).eq_ignore_ascii_case(exe)
}

/// The commands registered for this app (`…\Run`, under the value name the
/// autostart plugin uses), one per hive. The plugin writes `HKCU` unless it
/// can write `HKLM`, i.e. when the first run was elevated.
#[cfg(windows)]
fn registered_autostart_commands(app: &AppHandle) -> Vec<String> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };

    let name = &app.package_info().name;
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .filter_map(|root| {
            RegKey::predef(*root)
                .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
                .and_then(|key| key.get_value::<String, _>(name))
                .ok()
        })
        .collect()
}

/// Other platforms have no `Run` key to inspect.
#[cfg(not(windows))]
fn registered_autostart_commands(_app: &AppHandle) -> Vec<String> {
    Vec::new()
}

/// Whether any of the registered commands starts something other than `exe`.
fn autostart_commands_point_elsewhere(commands: &[String], exe: &str) -> bool {
    commands
        .iter()
        .any(|command| !autostart_command_runs(command, exe))
}

/// Whether an entry starts something other than this exe: a moved install,
/// or a dev build that registered itself before this fix. Both hives are
/// checked, because a stale value in the one the plugin did not use last
/// would still launch at login.
fn autostart_points_elsewhere(app: &AppHandle) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    autostart_commands_point_elsewhere(&registered_autostart_commands(app), &exe.to_string_lossy())
}

/// Points an enabled entry at this exe again. Debug builds never touch it:
/// their exe can't start without the Vite dev server.
fn repair_autostart(app: &AppHandle) {
    if !autostart_editable() {
        return;
    }
    if app.autolaunch().is_enabled().unwrap_or(false) && autostart_points_elsewhere(app) {
        // disable() clears both hives, enable() re-adds the value in the one
        // it prefers (HKLM when elevated): a stale value left in the other
        // hive would still start at login
        let _ = app.autolaunch().disable();
        let _ = app.autolaunch().enable();
    }
}

/// Sets the tray menu's shortcut texts from the settings.
fn refresh_tray_items(app: &AppHandle) {
    let settings = app.state::<Mutex<Settings>>().lock().unwrap().clone();
    // a clone, so the lock is released before the setters below: they wait
    // for the main thread, which could be waiting for this lock
    let Some(items) = app.state::<TrayItems>().0.lock().unwrap().clone() else {
        return;
    };
    let (add_text, list_text) = tray_shortcut_labels(&settings);
    let _ = items.add.set_text(add_text);
    let _ = items.list.set_text(list_text);
}

/// The app menu, shown by the tray icon (`opener` None) and by the logo of the
/// popup, quick-add and full-size view (`opener` is that window's label). A
/// logo menu leaves out the entry for its own window, and its "Settings…",
/// "Keyboard shortcuts" and "About Purser" carry the opener in their id
/// ("about:popup"), so the opener stays underneath like with its own buttons.
/// The shortcut texts follow the current settings.
fn build_app_menu(
    app: &AppHandle,
    opener: Option<&str>,
) -> tauri::Result<(Menu<tauri::Wry>, AppMenuItems)> {
    let without = match opener {
        Some("popup") => Some("list"),
        Some("quickadd") => Some("add"),
        Some("list") => Some("fulllist"),
        _ => None,
    };
    let owned_id = |id: &str| match opener {
        Some(label) => format!("{id}:{label}"),
        None => id.to_string(),
    };
    let settings = app.state::<Mutex<Settings>>().lock().unwrap().clone();
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);

    let (add_text, list_text) = tray_shortcut_labels(&settings);
    let add = item("add", &add_text)?;
    let list = item("list", &list_text)?;
    let full_list = item("fulllist", "Show full list")?;
    let import = item("import", "Import todos…")?;
    let settings_item = item(&owned_id("settings"), "Settings…")?;
    let separator = PredefinedMenuItem::separator(app)?;
    let help = item(&owned_id("help"), "Keyboard shortcuts")?;
    let about = item(&owned_id("about"), "About Purser")?;
    let update = item("update", "Check for updates…")?;
    let quit = item("quit", "Quit")?;
    let entries: [(&str, &dyn IsMenuItem<tauri::Wry>); 10] = [
        ("add", &add),
        ("list", &list),
        ("fulllist", &full_list),
        ("import", &import),
        ("settings", &settings_item),
        ("separator", &separator),
        ("help", &help),
        ("about", &about),
        ("update", &update),
        ("quit", &quit),
    ];
    let kept: Vec<&dyn IsMenuItem<tauri::Wry>> = entries
        .iter()
        .filter(|(id, _)| Some(*id) != without)
        .map(|(_, item)| *item)
        .collect();
    let menu = Menu::with_items(app, &kept)?;

    Ok((menu, AppMenuItems { add, list }))
}

/// Clicks in the tray menu and in every logo menu land here.
fn on_app_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id.as_ref() {
        "add" => toggle_quick_add(app),
        "list" => toggle_popup(app),
        "fulllist" => show_list(app, serde_json::Value::Null),
        "import" => start_import(app),
        "update" => check_for_updates(app),
        "quit" => app.exit(0),
        "help" => show_help(app, None),
        dialog @ ("about" | "settings") => show_dialog(app, dialog, None),
        // from a logo menu, with the window it was opened from
        id => match id.split_once(':') {
            Some(("help", owner)) => show_help(app, Some(owner.into())),
            Some((dialog @ ("about" | "settings"), owner)) => {
                show_dialog(app, dialog, Some(owner.into()))
            }
            _ => {}
        },
    }
}

/// A left or right click on the logo: the app menu at the cursor, without
/// the entry for the calling window. Built anew each time, so it is always
/// current; its clicks reach `on_app_menu_event` like the tray's. Not
/// offered by the keyboard-shortcut sheet, About and Settings.
#[tauri::command]
fn show_app_menu(window: WebviewWindow) -> Result<(), String> {
    if !matches!(window.label(), "popup" | "quickadd" | "list") {
        return Ok(());
    }
    let app = window.app_handle();
    let (menu, _) = build_app_menu(app, Some(window.label())).map_err(|e| e.to_string())?;
    // the menu runs its own loop until it closes; meanwhile a lost focus
    // must not hide the window under it
    let open = &app.state::<AppMenuOpen>().0;
    open.store(true, Ordering::Relaxed);
    let shown = window.popup_menu(&menu);
    open.store(false, Ordering::Relaxed);
    shown.map_err(|e| e.to_string())
}

/// Replaces one of the two global shortcuts: validates the combo, persists
/// it and re-registers both hotkeys (reverting the setting on failure).
#[tauri::command]
fn set_shortcut(app: AppHandle, id: String, shortcut: String) -> Result<(), String> {
    let parsed: Shortcut = shortcut
        .parse()
        .map_err(|_| format!("Unsupported key combination \"{shortcut}\"."))?;
    if parsed.mods.is_empty() {
        return Err("A shortcut needs at least one modifier (Ctrl, Alt, Shift or Win).".into());
    }

    let settings_state = app.state::<Mutex<Settings>>();
    let mut settings = settings_state.lock().unwrap();
    let (old_raw, other_raw) = match id.as_str() {
        "quick_add" => (
            settings.quick_add_shortcut.clone(),
            settings.list_shortcut.clone(),
        ),
        "list" => (
            settings.list_shortcut.clone(),
            settings.quick_add_shortcut.clone(),
        ),
        _ => return Err("Unknown shortcut id.".into()),
    };
    // compare parsed values, not strings, so "alt+ctrl+n" == "ctrl+alt+n"
    if other_raw.parse::<Shortcut>().ok() == Some(parsed) {
        return Err("That combination is already used by the other shortcut.".into());
    }
    if old_raw.parse::<Shortcut>().ok() == Some(parsed) {
        // keeping the current combo is a no-op, not an error; re-register
        // since capture mode unregistered everything
        drop(settings);
        app.state::<Capturing>().0.store(false, Ordering::Relaxed);
        return register_both(&app);
    }

    match id.as_str() {
        "quick_add" => settings.quick_add_shortcut = shortcut,
        "list" => settings.list_shortcut = shortcut,
        _ => unreachable!(),
    }
    let snapshot = settings.clone();
    drop(settings);

    if let Err(e) = register_both(&app) {
        // revert the setting and restore the previous registration
        {
            let mut settings = settings_state.lock().unwrap();
            match id.as_str() {
                "quick_add" => settings.quick_add_shortcut = old_raw.clone(),
                _ => settings.list_shortcut = old_raw.clone(),
            }
        }
        if let Err(revert_err) = register_both(&app) {
            let _ = app.emit(
                "purser://shortcut-error",
                format!(
                    "Restoring {} also failed: {revert_err}",
                    pretty_shortcut(&old_raw)
                ),
            );
        }
        return Err(e);
    }

    app.state::<Capturing>().0.store(false, Ordering::Relaxed);
    save_settings(&app, &snapshot);
    refresh_tray_items(&app);
    let _ = app.emit("purser://settings-changed", SettingsDto::from(&snapshot));
    Ok(())
}

/// CLI flags double as the hotkey fallback on Linux/Wayland, where
/// applications cannot grab global shortcuts: bind e.g.
/// `purser --quick-add` in the desktop environment's keyboard settings.
fn handle_cli_args(app: &AppHandle, args: &[String]) {
    if args.iter().any(|a| a == "--quick-add") {
        toggle_quick_add(app);
    } else if args.iter().any(|a| a == "--toggle-list") {
        toggle_popup(app);
    } else if args.iter().any(|a| a == "--autostart") {
        // started with Windows: stay in the tray, show nothing
    } else {
        toggle_popup(app);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let migrations = vec![
        Migration {
            version: 1,
            description: "create schema",
            sql: MIGRATION_1_SQL,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 2,
            description: "add notes to todos",
            sql: MIGRATION_2_SQL,
            kind: MigrationKind::Up,
        },
        // Todos mirrored from an external data source: `source_id` names the
        // source (NULL for the user's own todos, which stay the only editable
        // ones), `external_id` the item there, `url` where to open it.
        Migration {
            version: 3,
            description: "add external source columns to todos",
            sql: MIGRATION_3_SQL,
            kind: MigrationKind::Up,
        },
        // when each data source last synced successfully; a source without
        // a row has never synced, which the popup confirms once
        Migration {
            version: 4,
            description: "track data source syncs",
            sql: MIGRATION_4_SQL,
            kind: MigrationKind::Up,
        },
    ];

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            handle_cli_args(app, &argv);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // self-update from GitHub releases, driven by `check_update` and
        // `install_update` below (the popup webview shows the banner)
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations("sqlite:purser.db", migrations)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_shortcut,
            begin_capture,
            end_capture,
            open_about,
            close_about,
            open_settings,
            close_settings,
            change_settings,
            get_autostart,
            set_autostart,
            open_help,
            open_list,
            list_state,
            close_list,
            begin_print,
            end_print,
            close_help,
            open_import,
            confirm_import,
            import_started,
            import_finished,
            check_update,
            install_update,
            show_app_menu,
            sources::list_sources,
            sources::reveal_sources_file,
            sources::run_source
        ])
        .setup(|app| {
            sources::ensure_sources_file(app.handle());
            let (settings, first_run) = load_settings(app.handle());
            if first_run {
                // opt in to autostart once; afterwards the Settings choice rules
                #[cfg(not(debug_assertions))]
                let _ = app.autolaunch().enable();
                save_settings(app.handle(), &settings);
            }
            // a moved install, or an entry a dev build registered earlier,
            // points at the wrong exe: release builds fix that here
            repair_autostart(app.handle());
            app.manage(Mutex::new(settings));
            app.manage(SheetOwner(Mutex::new(None)));
            app.manage(AboutOwner(Mutex::new(None)));
            app.manage(SettingsOwner(Mutex::new(None)));
            app.manage(Capturing(AtomicBool::new(false)));
            app.manage(Printing(AtomicBool::new(false)));
            app.manage(ListState(Mutex::new(serde_json::Value::Null)));
            app.manage(Importing(AtomicBool::new(false)));
            app.manage(ImportAck {
                generation: AtomicU32::new(0),
                acked: AtomicBool::new(false),
            });
            app.manage(TrayItems(Mutex::new(None)));
            app.manage(AppMenuOpen(AtomicBool::new(false)));
            app.manage(PendingUpdate(Mutex::new(None)));

            // an invalid stored combo would otherwise be un-fixable from the
            // UI: reset it to the default so display and registration agree
            {
                let state = app.state::<Mutex<Settings>>();
                let mut s = state.lock().unwrap();
                let mut fixed = false;
                if s.quick_add_shortcut.parse::<Shortcut>().is_err() {
                    s.quick_add_shortcut = DEFAULT_QUICK_ADD_SHORTCUT.into();
                    fixed = true;
                }
                if s.list_shortcut.parse::<Shortcut>().is_err() {
                    s.list_shortcut = DEFAULT_LIST_SHORTCUT.into();
                    fixed = true;
                }
                if fixed {
                    let snapshot = s.clone();
                    drop(s);
                    save_settings(app.handle(), &snapshot);
                }
            }

            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::ShortcutState;

                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_handler(move |app, shortcut, event| {
                            if event.state() != ShortcutState::Pressed {
                                return;
                            }
                            // derived from Settings on each press (presses are
                            // rare) so there is no second copy to keep in sync
                            let (quick_add, list) = {
                                let state = app.state::<Mutex<Settings>>();
                                let s = state.lock().unwrap();
                                (
                                    s.quick_add_shortcut.parse::<Shortcut>().ok(),
                                    s.list_shortcut.parse::<Shortcut>().ok(),
                                )
                            };
                            if quick_add.as_ref() == Some(shortcut) {
                                toggle_quick_add(app);
                            } else if list.as_ref() == Some(shortcut) {
                                toggle_popup(app);
                            }
                        })
                        .build(),
                )?;

                // a failure (combo owned by another app) must not be silent:
                // log it and say so in the tray tooltip
                let registration_error = register_both(app.handle()).err();
                if let Some(e) = &registration_error {
                    eprintln!("shortcut registration: {e}");
                }
                let tooltip = match &registration_error {
                    Some(e) => format!("Purser — {e}"),
                    None => "Purser".into(),
                };

                let (menu, items) = build_app_menu(app.handle(), None)?;
                // kept so the shortcut texts can be refreshed
                *app.state::<TrayItems>().0.lock().unwrap() = Some(items);

                TrayIconBuilder::with_id("main")
                    .icon(if taskbar_is_light() {
                        TRAY_DARK
                    } else {
                        app.default_window_icon().unwrap().clone()
                    })
                    .tooltip(&tooltip)
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    // also receives the clicks of every logo menu
                    .on_menu_event(on_app_menu_event)
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            toggle_popup(tray.app_handle());
                        }
                    })
                    .build(app)?;

                let args: Vec<String> = std::env::args().skip(1).collect();
                if !args.is_empty() {
                    handle_cli_args(app.handle(), &args);
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // the app lives in the tray: closing or losing focus just hides
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                // the sheet and the dialogs also release their owner (Alt+F4)
                match window.label() {
                    "help" => close_help_inner(window.app_handle()),
                    dialog @ ("about" | "settings") => close_dialog(window.app_handle(), dialog),
                    _ => {
                        let _ = window.hide();
                    }
                }
            }
            WindowEvent::Focused(true) if window.label() == "list" => {
                // back from the print dialog (or any other return): blur hides again
                window
                    .app_handle()
                    .state::<Printing>()
                    .0
                    .store(false, Ordering::Relaxed);
            }
            WindowEvent::Focused(false) => {
                let app = window.app_handle();
                if app.state::<AppMenuOpen>().0.load(Ordering::Relaxed) {
                    // the logo menu is open over this window — keep it
                } else if window.label() == "list"
                    && app.state::<Printing>().0.load(Ordering::Relaxed)
                {
                    // the print dialog took focus — keep the view open under it
                } else if window.label() == "help" {
                    if app.state::<Capturing>().0.load(Ordering::Relaxed) {
                        // recording lost focus — most likely the combo is
                        // owned by another app and just triggered it. Keep
                        // the sheet open; the frontend stops the recording
                        // (so nothing can be captured unfocused) and explains.
                    } else {
                        // sheet lost focus (tray click, another popup…) —
                        // close it and hand focus back to the opener
                        close_help_inner(app);
                    }
                } else if window.label() == "about" {
                    // the keyboard-shortcut sheet opened from About stays on
                    // top of it; any other focus loss closes About
                    if !help_is_open(app) {
                        dismiss_dialog(app, "about");
                    }
                } else if window.label() == "settings" {
                    // recording a shortcut: as with the help sheet, a combo
                    // owned by another app steals the focus, and the frontend
                    // explains; any other focus loss closes Settings
                    if !app.state::<Capturing>().0.load(Ordering::Relaxed) {
                        dismiss_dialog(app, "settings");
                    }
                } else if !any_dialog_open(app) {
                    let _ = window.hide();
                }
                // else: the keyboard-shortcut sheet, About or Settings is on
                // top — keep the caller open underneath so it reads like a modal
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

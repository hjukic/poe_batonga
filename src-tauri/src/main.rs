#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod layer_shell;
mod bundle;
mod layout;
mod minimap;
mod restart;
mod tracker;
mod characters;
mod game;
mod identity;
mod quest_screen;
mod gamepad;

/// The radar and layout recognition: the screenshots of the minimap and the big map, the
/// map recorder, the layout drawn under the checklist, boss kills read from the map, the
/// map preview and the parked compass. Parked by the owner on 2026-11-13 ("we will go into
/// another direction with the app"): none of it runs, no screenshot is taken, and their
/// settings are hidden. The code and its tests stay; `true` turns it all back on.
pub const RADAR: bool = false;

use std::str::FromStr;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const DEFAULT_TOGGLE_SHORTCUT: &str = "Ctrl+Space";
const SETTINGS_FILE: &str = "settings.json";

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    visible: bool,
    /// false = locked: click-through except the areas the page sends (`InputRects`), and not
    /// draggable.
    interactive: bool,
    toggle_shortcut: String,
    /// "Tick next" and "Undo" (`Action`): each one's key, and its controller buttons as shown
    /// ("View + Up"); None: not set.
    tick_shortcut: Option<String>,
    tick_buttons: Option<String>,
    undo_shortcut: Option<String>,
    undo_buttons: Option<String>,
    /// The action whose controller buttons are being set (`set_buttons_mode`).
    setting_buttons: Option<Action>,
    shortcut_error: Option<String>,
    last_error: Option<String>,
    /// Wayland layer-shell surface: moved by margins (move_overlay_by), not window dragging.
    layer_shell: bool,
    /// The app can tell whether the game is on screen (`game_on_screen`: Hyprland answers), so
    /// "Hide when game is off screen" works. Decided once at start.
    watches_game: bool,
}

struct OverlayState(Mutex<Status>);

/// An area of the overlay, in its CSS pixels.
#[derive(Clone, Copy, Default, Debug, serde::Deserialize)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

/// The only areas that take mouse input; everything else is click-through, locked or not.
/// The areas the page sends, and changes with the lock (`syncInput` in `src/main.ts` says which).
struct InputRects(Mutex<Vec<Rect>>);

/// Set while the top bar is being dragged on Hyprland (see `start_overlay_drag`).
struct Dragging(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
struct Settings {
    toggle_shortcut: String,
    /// "Tick next" and "Undo" (`Action`): each a key, and controller buttons held together
    /// (`gamepad`). Not set by default.
    tick_shortcut: Option<String>,
    tick_buttons: Vec<String>,
    undo_shortcut: Option<String>,
    undo_buttons: Vec<String>,
    /// Overlay offset from the screen's top-left corner (layer-shell only).
    overlay_x: i32,
    overlay_y: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            toggle_shortcut: DEFAULT_TOGGLE_SHORTCUT.into(),
            tick_shortcut: None,
            tick_buttons: Vec::new(),
            undo_shortcut: None,
            undo_buttons: Vec::new(),
            overlay_x: 20,
            overlay_y: 170,
        }
    }
}

fn settings_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|dir| dir.join(SETTINGS_FILE))
}

fn load_settings(app: &AppHandle) -> Settings {
    settings_path(app).map(|path| read_settings(&path)).unwrap_or_default()
}

/// The settings in `path`; the defaults when there are none, or when the file does not
/// parse: it is then kept as `.bad` and said in the terminal.
fn read_settings(path: &std::path::Path) -> Settings {
    let Ok(bytes) = std::fs::read(path) else { return Settings::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        keep_broken(path, &error.to_string());
        Settings::default()
    })
}

fn save_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = settings_path(app).ok_or("No settings folder")?;
    let json = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    write_through_temp(&path, &json).map_err(|e| e.to_string())
}

/// Writes `bytes` to `path` through a temporary file and a rename, so a crash or a full
/// disk leaves the old file or the new one, never half of one. The temporary file is flushed
/// to the disk before the rename: a rename of data still in the system's cache can survive a
/// power cut as an empty file under the real name. Then the folder is flushed where the
/// system lets a folder be (Unix), so the rename itself is on disk; a refusal there is
/// ignored, the file is whole either way. A write that fails leaves the old file as it was.
pub fn write_through_temp(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent();
    if let Some(dir) = dir {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let written = std::fs::File::create(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(error) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    #[cfg(unix)]
    if let Some(dir) = dir {
        let _ = std::fs::File::open(dir).and_then(|folder| folder.sync_all());
    }
    Ok(())
}

/// A file of ours that does not parse: renamed to `<name>.bad` (the last broken one is
/// kept) and said in the terminal, so the defaults that replace it are not a silent loss.
pub fn keep_broken(path: &std::path::Path, error: &str) {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bad");
    let bad = path.with_file_name(name);
    match std::fs::rename(path, &bad) {
        Ok(()) => eprintln!("{} could not be read ({error}); kept as {}, defaults used", path.display(), bad.display()),
        Err(rename) => eprintln!("{} could not be read ({error}) nor kept ({rename}); defaults used", path.display()),
    }
}

fn overlay(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("overlay").ok_or_else(|| "Overlay window missing".into())
}

/// The compass window, made at start only while the radar runs (`make_compass`): parked,
/// there is none (C1 of 2026-12-06: it kept a second, hidden WebView alive), and nothing
/// asks for it.
fn compass(app: &AppHandle) -> Option<WebviewWindow> {
    if !RADAR {
        return None;
    }
    app.get_webview_window("compass")
}

/// Makes the compass window from its entry in `tauri.conf.json`, which Tauri does not make
/// at start (`"create": false`). Only while the radar runs.
fn make_compass(app: &AppHandle) -> Result<(), String> {
    if !RADAR {
        return Ok(());
    }
    let config = app.config().app.windows.iter().find(|w| w.label == "compass").ok_or("No compass window in tauri.conf.json")?;
    tauri::WebviewWindowBuilder::from_config(app, config).and_then(|builder| builder.build()).map(|_| ()).map_err(|e| e.to_string())
}

/// The compass around the player: shown and hidden with the overlay while the page's
/// "Compass (parked)" setting is on (`set_compass_enabled`), never takes input. Hidden, its
/// page draws nothing.
fn show_compass(app: &AppHandle, visible: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let Some(window) = compass(app) else { return };
    if !visible || !minimap::compass_on() {
        let _ = window.hide();
        return;
    }
    let _ = window.show();
    // A layer surface mapped for the first time stays blank until hidden and shown again
    // (`first_show`). With the compass off at start its first show comes later, so it
    // gets the same step here. Assumed for the compass alone: seen for both at start.
    static COMPASS_MAPPED: AtomicBool = AtomicBool::new(false);
    if !COMPASS_MAPPED.swap(true, Ordering::SeqCst) {
        let handle = app.clone();
        std::thread::spawn(move || {
            let pause = std::time::Duration::from_millis(250);
            std::thread::sleep(pause);
            if let Some(window) = compass(&handle) {
                let _ = window.hide();
            }
            std::thread::sleep(pause);
            show_compass(&handle, snapshot(&handle).is_ok_and(|status| status.visible));
        });
    }
    #[cfg(target_os = "linux")]
    if snapshot(app).is_ok_and(|s| s.layer_shell) {
        let shown = window.clone();
        let _ = app.run_on_main_thread(move || {
            if let Ok(gtk_window) = shown.gtk_window() {
                layer_shell::place_compass(&gtk_window);
            }
        });
        return;
    }
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.center();
}

/// The checklist panel's rectangle in global logical pixels (x, y, width, height), for the
/// map reader to leave out of its icon search; None when the overlay is hidden or not a
/// layer surface. Callable from any thread: GTK is asked on the main thread.
pub fn panel_rect(app: &AppHandle) -> Option<[f64; 4]> {
    #[cfg(target_os = "linux")]
    {
        let status = snapshot(app).ok()?;
        if !status.visible || !status.layer_shell {
            return None;
        }
        let window = overlay(app).ok()?;
        let (send, receive) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            use gtk::prelude::{MonitorExt, WidgetExt};
            let rect = window.gtk_window().ok().and_then(|gtk_window| {
                let (left, top) = layer_shell::position(&gtk_window);
                let (width, height) = layer_shell::content_size(&gtk_window);
                let area = gtk_window.display().monitor_at_window(&gtk_window.window()?)?.geometry();
                Some([(area.x() + left) as f64, (area.y() + top) as f64, width as f64, height as f64])
            });
            let _ = send.send(rect);
        })
        .ok()?;
        receive.recv_timeout(std::time::Duration::from_millis(200)).ok().flatten()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        None
    }
}

fn snapshot(app: &AppHandle) -> Result<Status, String> {
    Ok(relock(&app.state::<OverlayState>().0).clone())
}

/// Takes a lock even when a thread panicked while holding it. The data is the last state
/// written (at worst a half-done update), which beats every later caller giving up.
pub fn relock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs one unit of a background loop (a frame, a log batch). A panic in it is printed
/// in the terminal and the loop carries on; `None` then.
pub fn guarded<T>(what: &str, run: impl FnOnce() -> T) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(value) => Some(value),
        Err(panic) => {
            let message = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            eprintln!("{what} panicked ({message}); carrying on");
            None
        }
    }
}

fn publish(app: &AppHandle) {
    if let Ok(status) = snapshot(app) {
        let _ = app.emit("overlay-status", status);
    }
}

/// Linux: GTK's input shape limits mouse input to the input rects. On a layer surface the
/// keyboard is also only taken while unlocked (for recording a shortcut).
#[cfg(target_os = "linux")]
fn apply_input(app: &AppHandle, window: &WebviewWindow, interactive: bool) -> Result<(), String> {
    let rects = relock(&app.state::<InputRects>().0).clone();
    let layer = snapshot(app)?.layer_shell;
    let window = window.clone();
    // GTK objects are not Send, so fetch and change the GTK window on the main thread.
    app.run_on_main_thread(move || {
        use gtk::prelude::WidgetExt;
        let Ok(gtk_window) = window.gtk_window() else { return };
        if layer {
            layer_shell::set_interactive(&gtk_window, interactive);
        }
        let region = gtk::cairo::Region::create();
        for rect in &rects {
            let _ = region.union_rectangle(&gtk::cairo::RectangleInt::new(
                rect.x.floor() as i32,
                rect.y.floor() as i32,
                rect.width.ceil() as i32,
                rect.height.ceil() as i32,
            ));
        }
        gtk_window.input_shape_combine_region(Some(&region));
    })
    .map_err(|e| e.to_string())
}

/// Elsewhere the window ignores the mouse except while the cursor is over an input rect,
/// and only `watch_input_hover` changes that. The rects or the lock changed here, so the
/// state it last applied is forgotten and its next tick applies the right one.
///
/// (Up to v0.1.115 this made the window click-through itself while the watcher still
/// believed the cursor was over a rect: after unlocking, opening the menu or any new rects
/// from the page, the buttons under the cursor took no hover or click until the cursor
/// left every rect and came back. Linux uses an input shape and never had this.)
#[cfg(not(target_os = "linux"))]
fn apply_input(app: &AppHandle, _window: &WebviewWindow, _interactive: bool) -> Result<(), String> {
    app.state::<HoverInput>().0.store(HOVER_UNKNOWN, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// Not Linux: what `watch_input_hover` last applied to the overlay window.
#[cfg_attr(target_os = "linux", allow(dead_code))]
struct HoverInput(std::sync::atomic::AtomicU8);
#[cfg_attr(target_os = "linux", allow(dead_code))]
const HOVER_UNKNOWN: u8 = 0;
#[cfg_attr(target_os = "linux", allow(dead_code))]
const HOVER_IGNORES: u8 = 1;
#[cfg_attr(target_os = "linux", allow(dead_code))]
const HOVER_TAKES: u8 = 2;

/// Not Linux: poll the cursor and make the window clickable only over the input rects.
/// The only caller of `set_ignore_cursor_events` on the overlay, so what it applied and
/// what it remembers cannot drift apart.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn watch_input_hover(app: AppHandle) {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let Ok(status) = snapshot(&app) else { continue };
        let Ok(window) = overlay(&app) else { continue };
        let inside = status.visible && cursor_over_input(&app, &window).unwrap_or(false);
        let want = if inside { HOVER_TAKES } else { HOVER_IGNORES };
        let applied = &app.state::<HoverInput>().0;
        if applied.swap(want, Ordering::SeqCst) != want && window.set_ignore_cursor_events(!inside).is_err() {
            applied.store(HOVER_UNKNOWN, Ordering::SeqCst); // try again on the next tick
        }
    });
}

/// Whether the cursor is over one of the input rects; None when the cursor or the window
/// position cannot be read.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn cursor_over_input(app: &AppHandle, window: &WebviewWindow) -> Option<bool> {
    let rects = relock(&app.state::<InputRects>().0).clone();
    let cursor = app.cursor_position().ok()?;
    let origin = window.inner_position().ok()?;
    let scale = window.scale_factor().ok()?;
    let x = (cursor.x - origin.x as f64) / scale;
    let y = (cursor.y - origin.y as f64) / scale;
    Some(rects.iter().any(|rect| rect.contains(x, y)))
}

/// Hyprland's global cursor position, in the same logical pixels as layer margins.
#[cfg(target_os = "linux")]
fn hyprland_cursor() -> Option<(f64, f64)> {
    let reply = layer_shell::hyprland_request("cursorpos")?;
    let (x, y) = reply.trim().split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

// All input behavior belongs to our window; no keys or mouse actions are sent to the game.
fn apply_interaction(app: &AppHandle, interactive: bool) -> Result<Status, String> {
    let window = overlay(app)?;
    apply_input(app, &window, interactive)?;
    let state = app.state::<OverlayState>();
    let mut status = relock(&state.0);
    window.set_focusable(interactive).map_err(|e| e.to_string())?;
    status.interactive = interactive;
    status.last_error = None;
    Ok(status.clone())
}

fn apply_visibility(app: &AppHandle, visible: bool) -> Result<Status, String> {
    // Showing always returns to locked; a hidden window cannot leave an input trap.
    // On Linux a window that was never shown has no native GdkWindow yet, so show first.
    let window = overlay(app)?;
    if visible {
        // Hyprland: open on the game's monitor rather than whichever one has focus.
        #[cfg(target_os = "linux")]
        if snapshot(app)?.layer_shell {
            let target = window.clone();
            let _ = app.run_on_main_thread(move || {
                if let (Ok(gtk_window), Some((x, y))) = (target.gtk_window(), layer_shell::game_center()) {
                    layer_shell::set_monitor_at(&gtk_window, x, y);
                }
            });
        }
        window.show().map_err(|e| e.to_string())?;
        // Now that the layer surface is on a monitor, keep it within that monitor.
        #[cfg(target_os = "linux")]
        if snapshot(app)?.layer_shell {
            let shown = window.clone();
            let _ = app.run_on_main_thread(move || {
                if let Ok(gtk_window) = shown.gtk_window() {
                    let (x, y) = layer_shell::position(&gtk_window);
                    layer_shell::move_to(&gtk_window, x, y);
                }
            });
        }
        apply_interaction(app, false)?;
        show_compass(app, true);
    } else {
        apply_interaction(app, false)?;
        window.hide().map_err(|e| e.to_string())?;
        show_compass(app, false);
    }
    let state = app.state::<OverlayState>();
    let mut status = relock(&state.0);
    status.visible = visible;
    Ok(status.clone())
}

fn report(app: &AppHandle, result: Result<Status, String>) -> Result<Status, String> {
    if let Err(error) = &result {
        eprintln!("Overlay: {error}");
        relock(&app.state::<OverlayState>().0).last_error = Some(error.clone());
    }
    publish(app);
    result
}

fn toggle_visibility(app: &AppHandle) {
    if let Ok(status) = snapshot(app) {
        app.state::<Presence>().owner_chose();
        if status.visible {
            let _ = report(app, apply_visibility(app, false));
        } else {
            show_overlay(app);
        }
    }
}

/// Hides the overlay while the game is not on screen and brings it back when it is
/// (Hyprland; elsewhere the game is taken to be on screen).
struct Presence {
    /// The setting "Hide when the game is off screen".
    auto_hide: std::sync::atomic::AtomicBool,
    /// The watcher hid the overlay and will show it again.
    hidden_by_watcher: std::sync::atomic::AtomicBool,
    /// The overlay page has loaded: the window may be shown.
    page_ready: std::sync::atomic::AtomicBool,
}

impl Presence {
    fn new() -> Presence {
        Presence {
            auto_hide: std::sync::atomic::AtomicBool::new(true),
            hidden_by_watcher: Default::default(),
            page_ready: Default::default(),
        }
    }

    /// The owner showed or hid the overlay (the shortcut, Escape, a second launch): the
    /// watcher owes no show any more.
    fn owner_chose(&self) {
        self.hidden_by_watcher.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Shows the overlay; the very first time with `first_show`'s extra hide-and-show.
fn show_overlay(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static FIRST_DONE: AtomicBool = AtomicBool::new(false);
    if FIRST_DONE.swap(true, Ordering::SeqCst) {
        let _ = report(app, apply_visibility(app, true));
    } else {
        first_show(app);
    }
}

#[cfg(target_os = "linux")]
fn game_on_screen() -> Option<bool> {
    layer_shell::game_on_screen()
}
#[cfg(not(target_os = "linux"))]
fn game_on_screen() -> Option<bool> {
    None
}

/// Every two seconds: when the game leaves the screen (closed, or its workspace is not
/// shown) the overlay hides; when it comes back, an overlay hidden that way shows again.
fn watch_game(app: AppHandle) {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let mut last: Option<bool> = None;
        #[cfg(target_os = "linux")]
        let mut last_monitor: Option<i64> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            guarded("Game watcher", || {
                let presence = app.state::<Presence>();
                if !presence.page_ready.load(Ordering::SeqCst) {
                    return;
                }
                let Some(on) = game_on_screen() else { return };
                // The game opened on, or moved to, another monitor: the overlay goes with it
                // (it was left on another monitor once when the game started, 2026-11-12).
                #[cfg(target_os = "linux")]
                {
                    let monitor = layer_shell::game_monitor();
                    if on && monitor.is_some() && monitor != last_monitor && snapshot(&app).is_ok_and(|status| status.visible) {
                        let _ = report(&app, apply_visibility(&app, true));
                    }
                    if on {
                        last_monitor = monitor;
                    }
                }
                if last == Some(on) {
                    return;
                }
                last = Some(on);
                if !presence.auto_hide.load(Ordering::SeqCst) {
                    return;
                }
                if on {
                    if presence.hidden_by_watcher.swap(false, Ordering::SeqCst) {
                        show_overlay(&app);
                    }
                } else if snapshot(&app).is_ok_and(|status| status.visible) {
                    presence.hidden_by_watcher.store(true, Ordering::SeqCst);
                    let _ = report(&app, apply_visibility(&app, false));
                }
            });
        }
    });
}

/// The setting "Hide when the game is off screen". Switched off, an overlay the watcher
/// hid comes back.
#[tauri::command]
fn set_auto_hide(app: AppHandle, enabled: bool) {
    use std::sync::atomic::Ordering;
    let presence = app.state::<Presence>();
    presence.auto_hide.store(enabled, Ordering::SeqCst);
    if !enabled && presence.hidden_by_watcher.swap(false, Ordering::SeqCst) {
        show_overlay(&app);
    }
}

fn parse_shortcut(accelerator: &str) -> Result<Shortcut, String> {
    Shortcut::from_str(accelerator).map_err(|e| format!("{accelerator}: {e}"))
}

#[tauri::command]
fn overlay_status(state: State<'_, OverlayState>) -> Result<Status, String> {
    Ok(relock(&state.0).clone())
}

#[tauri::command]
fn set_interaction(app: AppHandle, interactive: bool) -> Result<Status, String> {
    report(&app, apply_interaction(&app, interactive))
}

#[tauri::command]
fn set_visibility(app: AppHandle, visible: bool) -> Result<Status, String> {
    app.state::<Presence>().owner_chose();
    report(&app, apply_visibility(&app, visible))
}

/// Layer-shell only: moves the overlay by (dx, dy) pixels. Sync commands run on the main
/// thread, so GTK can be used directly.
#[tauri::command]
fn move_overlay_by(app: AppHandle, dx: i32, dy: i32) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let gtk_window = overlay(&app)?.gtk_window().map_err(|e| e.to_string())?;
        let (x, y) = layer_shell::position(&gtk_window);
        layer_shell::move_to(&gtk_window, x + dx, y + dy);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, dx, dy);
    Ok(())
}

/// Fits the overlay to its panel (and open menu). Sync commands run on the main thread,
/// so GTK can be used directly.
#[tauri::command]
fn resize_overlay(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let window = overlay(&app)?;
    #[cfg(target_os = "linux")]
    if snapshot(&app)?.layer_shell {
        // The layer surface keeps its fixed size; record the panel's and keep it on-screen.
        layer_shell::set_content_size(width.ceil() as i32, height.ceil() as i32);
        let gtk_window = window.gtk_window().map_err(|e| e.to_string())?;
        let (x, y) = layer_shell::position(&gtk_window);
        layer_shell::move_to(&gtk_window, x, y);
        return Ok(());
    }
    window.set_size(tauri::LogicalSize::new(width, height)).map_err(|e| e.to_string())
}

/// Layer-shell only: keeps the current position for the next start.
#[tauri::command]
fn save_overlay_position(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let gtk_window = overlay(&app)?.gtk_window().map_err(|e| e.to_string())?;
        let (overlay_x, overlay_y) = layer_shell::position(&gtk_window);
        save_settings(&app, &Settings { overlay_x, overlay_y, ..load_settings(&app) })?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
fn set_input_rects(app: AppHandle, rects: Vec<Rect>) -> Result<(), String> {
    *relock(&app.state::<InputRects>().0) = rects;
    let status = snapshot(&app)?;
    if status.visible {
        apply_input(&app, &overlay(&app)?, status.interactive)?;
    }
    Ok(())
}

/// Hyprland + layer-shell: the overlay follows the real cursor until `end_overlay_drag`,
/// so dragging is as smooth as the cursor. Returns false when unavailable; the page then
/// falls back to moving the overlay by pointer deltas.
#[tauri::command]
fn start_overlay_drag(app: AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::Ordering;
        if !snapshot(&app)?.layer_shell {
            return Ok(false);
        }
        let Some(start) = hyprland_cursor() else { return Ok(false) };
        let gtk_window = overlay(&app)?.gtk_window().map_err(|e| e.to_string())?;
        let origin = layer_shell::position(&gtk_window);
        let dragging = app.state::<Dragging>().0.clone();
        if dragging.swap(true, Ordering::SeqCst) {
            return Ok(true); // already following the cursor
        }
        let handle = app.clone();
        std::thread::spawn(move || {
            let mut last = origin;
            while dragging.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(4));
                let Some(cursor) = hyprland_cursor() else { continue };
                let target = (
                    origin.0 + (cursor.0 - start.0).round() as i32,
                    origin.1 + (cursor.1 - start.1).round() as i32,
                );
                if target == last {
                    continue;
                }
                last = target;
                let window = handle.get_webview_window("overlay");
                let _ = handle.run_on_main_thread(move || {
                    if let Some(Ok(gtk_window)) = window.map(|w| w.gtk_window()) {
                        layer_shell::move_to(&gtk_window, target.0, target.1);
                    }
                });
            }
        });
        Ok(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(false)
    }
}

/// Stops following the cursor and keeps the position for the next start.
#[tauri::command]
fn end_overlay_drag(app: AppHandle) -> Result<(), String> {
    app.state::<Dragging>().0.store(false, std::sync::atomic::Ordering::SeqCst);
    // Queued after the drag thread's last move, so the saved position is the final one.
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = save_overlay_position(handle);
    })
    .map_err(|e| e.to_string())
}

/// What a key or the controller's buttons do to the list on show, besides show/hide: "Tick
/// next" ticks its first open row, "Undo" takes back the last row ticked by hand (the page does
/// both, as a click would: `tickNext`, `undoTick`).
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Tick,
    Undo,
}

impl Action {
    pub const ALL: [Action; 2] = [Action::Tick, Action::Undo];

    fn name(self) -> &'static str {
        match self {
            Action::Tick => "Tick next",
            Action::Undo => "Undo",
        }
    }

    fn shortcut(self, status: &Status) -> Option<&str> {
        match self {
            Action::Tick => status.tick_shortcut.as_deref(),
            Action::Undo => status.undo_shortcut.as_deref(),
        }
    }
}

/// Registers the global shortcuts: show/hide, and each action's key that is set. One key does
/// one thing.
fn register_shortcuts(app: &AppHandle, toggle: &str, keys: [Option<&str>; 2]) -> Result<(), String> {
    let named: Vec<(&str, &str)> = std::iter::once((toggle, "Show / hide"))
        .chain(Action::ALL.iter().zip(keys).filter_map(|(action, key)| key.map(|key| (key, action.name()))))
        .collect();
    for (i, (key, _)) in named.iter().enumerate() {
        if let Some((_, other)) = named[..i].iter().find(|(earlier, _)| earlier.eq_ignore_ascii_case(key)) {
            return Err(format!("{key} is {other} already"));
        }
    }
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    for (accelerator, _) in named {
        let shortcut = parse_shortcut(accelerator)?;
        shortcuts.register(shortcut).map_err(|error| format!("{accelerator} can't be used: {error}"))?;
    }
    Ok(())
}

/// Changes the shortcuts: show/hide and the actions' keys (None: not set). On failure the
/// previous ones stay registered.
fn change_shortcuts(app: &AppHandle, toggle: String, keys: [Option<String>; 2]) -> Result<Status, String> {
    let old = snapshot(app)?;
    if let Err(error) = register_shortcuts(app, &toggle, keys.each_ref().map(Option::as_deref)) {
        let _ = register_shortcuts(app, &old.toggle_shortcut, Action::ALL.map(|action| action.shortcut(&old)));
        return Err(error);
    }
    let [tick, undo] = keys;
    let settings = Settings { toggle_shortcut: toggle.clone(), tick_shortcut: tick.clone(), undo_shortcut: undo.clone(), ..load_settings(app) };
    save_settings(app, &settings)?;
    {
        let state = app.state::<OverlayState>();
        let mut status = relock(&state.0);
        status.toggle_shortcut = toggle;
        status.tick_shortcut = tick;
        status.undo_shortcut = undo;
        status.shortcut_error = None;
    }
    publish(app);
    snapshot(app)
}

fn action_keys(status: &Status) -> [Option<String>; 2] {
    Action::ALL.map(|action| action.shortcut(status).map(str::to_string))
}

/// Changes the show/hide shortcut.
#[tauri::command]
fn set_toggle_shortcut(app: AppHandle, accelerator: String) -> Result<Status, String> {
    let keys = action_keys(&snapshot(&app)?);
    change_shortcuts(&app, accelerator, keys)
}

/// Sets or clears (None) an action's key.
#[tauri::command]
fn set_action_shortcut(app: AppHandle, action: Action, accelerator: Option<String>) -> Result<Status, String> {
    let status = snapshot(&app)?;
    let mut keys = action_keys(&status);
    keys[action as usize] = accelerator;
    change_shortcuts(&app, status.toggle_shortcut, keys)
}

/// An action, by its key or the controller's buttons: the page does it to the list on show.
pub fn act(app: &AppHandle, action: Action) {
    let _ = app.emit("panel-action", action);
}

/// Starts setting an action's controller buttons, or stops (None): the next buttons one
/// controller holds and lets go of are taken (`gamepad::Chords`, `set_buttons`).
#[tauri::command]
fn set_buttons_mode(app: AppHandle, action: Option<Action>) -> Result<Status, String> {
    let pad = app.state::<gamepad::Pad>();
    if action.is_some() && !pad.connected.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("No controller found".into());
    }
    relock(&pad.chords).set_mode(action);
    relock(&app.state::<OverlayState>().0).setting_buttons = action;
    publish(&app);
    snapshot(&app)
}

/// Clears an action's controller buttons.
#[tauri::command]
fn clear_buttons(app: AppHandle, action: Action) -> Result<Status, String> {
    relock(&app.state::<gamepad::Pad>().chords).set_mode(None);
    set_buttons(&app, action, Vec::new());
    snapshot(&app)
}

/// An action's controller buttons: kept, saved and shown.
pub fn set_buttons(app: &AppHandle, action: Action, buttons: Vec<String>) {
    let mut settings = load_settings(app);
    match action {
        Action::Tick => settings.tick_buttons = buttons.clone(),
        Action::Undo => settings.undo_buttons = buttons.clone(),
    }
    let saved = save_settings(app, &settings);
    {
        let state = app.state::<OverlayState>();
        let mut status = relock(&state.0);
        let shown = gamepad::label(&buttons);
        match action {
            Action::Tick => status.tick_buttons = shown,
            Action::Undo => status.undo_buttons = shown,
        }
        status.setting_buttons = None;
        status.shortcut_error = saved.err();
    }
    relock(&app.state::<gamepad::Pad>().buttons)[action as usize] = buttons;
    publish(app);
}

// Off the UI thread: it waits on a lock the background readers may hold for a while.
#[tauri::command(async)]
fn tracker_state(tracker: State<'_, tracker::Tracker>) -> Result<tracker::TrackerView, String> {
    Ok(relock(&tracker.0).view())
}

/// Ticks or unticks a step by hand (recovery when the log misses or misreads one).
#[tauri::command]
fn toggle_step(app: AppHandle, id: String) -> Result<tracker::TrackerView, String> {
    let tracker = app.state::<tracker::Tracker>();
    let mut inner = relock(&tracker.0);
    if !inner.in_zone || inner.characters.active.is_none() {
        return Err("Enter a zone and choose your character in settings first".into());
    }
    inner.click(&id)?;
    inner.sync_navigation(&app);
    inner.save();
    let view = inner.view();
    let _ = app.emit("tracker-state", view.clone());
    // Ticking the boss's step by hand ends its fight.
    inner.settle_fight();
    Ok(view)
}

#[tauri::command]
fn select_character(app: AppHandle, name: String, import_legacy: bool) -> Result<tracker::TrackerView, String> {
    let tracker = app.state::<tracker::Tracker>();
    let mut inner = relock(&tracker.0);
    if !inner.in_zone {
        return Err("Enter a zone before selecting your character".into());
    }
    let tracker::Inner { characters, progress, .. } = &mut *inner;
    characters.select(progress, &name, import_legacy)?;
    tracker::replay_unbound(&mut inner);
    inner.identity.invalidate();
    inner.identity.note = format!("Tracking: {}", inner.characters.active.as_deref().unwrap_or(&name));
    identity::set_context(inner.in_zone, true);
    inner.fight = None;
    inner.sync_navigation(&app);
    inner.save();
    let view = inner.view();
    let _ = app.emit("tracker-state", view.clone());
    Ok(view)
}

/// The page's "Compass (parked)" setting. Off, the compass window stays hidden and the
/// minimap reader sends no needle-only views.
#[tauri::command]
fn set_compass_enabled(app: AppHandle, enabled: bool) {
    minimap::set_compass_on(enabled);
    show_compass(&app, snapshot(&app).is_ok_and(|status| status.visible));
}

/// The page's "Optional content" (off by default). Off, the compass passes over optional steps
/// and an optional boss starts no fight (`tracker::hear_boss`). The name is older than the
/// second job; the page calls it by this name.
#[tauri::command]
fn set_compass_optional(app: AppHandle, follow: bool) -> Result<(), String> {
    let tracker = app.state::<tracker::Tracker>();
    let mut inner = relock(&tracker.0);
    inner.skip_optional = !follow;
    inner.sync_navigation(&app);
    Ok(())
}

/// Clears all ticks. Log reading continues from where it is; past lines are not replayed.
#[tauri::command]
fn reset_progress(app: AppHandle) -> Result<tracker::TrackerView, String> {
    let tracker = app.state::<tracker::Tracker>();
    let mut inner = relock(&tracker.0);
    if inner.characters.active.is_none() {
        return Err("Choose a character before resetting progress".into());
    }
    inner.progress.completed.clear();
    inner.progress.dismissed.clear();
    inner.progress.reopened.clear();
    inner.sync_navigation(&app);
    inner.save();
    let view = inner.view();
    let _ = app.emit("tracker-state", view.clone());
    Ok(view)
}

// Off the UI thread: it waits on a lock the background readers may hold for a while.
#[tauri::command(async)]
fn minimap_state(minimap: State<'_, minimap::Minimap>) -> Result<minimap::MinimapView, String> {
    Ok(relock(&minimap.last).clone())
}

/// Whether the player is in a zone (not at the login or character screen).
#[tauri::command]
fn in_zone(tracker: State<'_, tracker::Tracker>) -> bool {
    relock(&tracker.0).in_zone
}

// Off the UI thread: it waits on a lock the background readers may hold for a while.
#[tauri::command(async)]
fn layout_state(recorder: State<'_, layout::Recorder>) -> Option<layout::LayoutView> {
    recorder.view()
}

/// Page errors and notes, printed in the app's terminal (the webview has no visible console).
#[tauri::command]
fn client_log(window: tauri::Window, message: String) {
    if message.contains("Character recognition") || message.starts_with("Start:") {
        identity::trace("frontend-error",serde_json::json!({"window":window.label(),"message":message}));
    }
    eprintln!("Page [{}]: {message}", window.label());
}

/// The first time the layer surfaces are mapped they stay blank (Hyprland, seen
/// 2026-11-12: listed by the compositor, nothing drawn); hidden and shown again they
/// draw. So the first show is followed by one hide-and-show, off the main thread so
/// the compositor handles each step.
fn first_show(app: &AppHandle) {
    let _ = report(app, apply_visibility(app, true));
    let handle = app.clone();
    std::thread::spawn(move || {
        let pause = std::time::Duration::from_millis(250);
        std::thread::sleep(pause);
        let _ = report(&handle, apply_visibility(&handle, false));
        std::thread::sleep(pause);
        let _ = report(&handle, apply_visibility(&handle, true));
    });
}

/// The overlay page has loaded: show the windows for the first time.
#[tauri::command]
fn page_ready(app: AppHandle, window: tauri::Window) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let presence = app.state::<Presence>();
    if window.label() == "overlay" && !presence.page_ready.swap(true, Ordering::SeqCst) && !snapshot(&app)?.visible {
        // With the game off screen the overlay stays hidden until the game shows up.
        if presence.auto_hide.load(Ordering::SeqCst) && game_on_screen() == Some(false) {
            presence.hidden_by_watcher.store(true, Ordering::SeqCst);
        } else {
            show_overlay(&app);
        }
    }
    Ok(())
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// Writes what quitting would lose: the tracker's progress with its log offset, and the
/// recorder's map and the end of its flight recording (both are otherwise written only
/// every few seconds). Once, at the first exit event.
fn save_on_exit(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAVED: AtomicBool = AtomicBool::new(false);
    if SAVED.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(recorder) = app.try_state::<layout::Recorder>() {
        recorder.save_now();
    }
    if let Some(tracker) = app.try_state::<tracker::Tracker>() {
        relock(&tracker.0).save();
    }
}

/// Ctrl+C in the app's terminal (SIGINT) and SIGTERM quit the app as its own Quit does,
/// so `save_on_exit` runs. A second signal ends it at once. (A kill -9 cannot be caught.)
#[cfg(unix)]
fn quit_on_signals(app: AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ASKED: AtomicBool = AtomicBool::new(false);
    extern "C" fn on_signal(_: i32) {
        // Only async-signal-safe work here: an atomic store, or `_exit`.
        if ASKED.swap(true, Ordering::SeqCst) {
            unsafe { _exit(130) }
        }
    }
    extern "C" {
        fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
        fn _exit(status: i32) -> !;
    }
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    unsafe {
        signal(SIGINT, on_signal);
        signal(SIGTERM, on_signal);
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if ASKED.load(Ordering::SeqCst) {
            eprintln!("Overlay: stopping (signal); saving first");
            app.exit(0);
            return;
        }
    });
}

/// Linux: with nvidia-utils installed but no NVIDIA driver loaded (e.g. an AMD-only
/// machine), glvnd tries NVIDIA's EGL first and WebKit's page process crashes inside
/// libnvidia-gpucomp or draws nothing. Use Mesa then. Runs before any thread or GL use;
/// an explicit __EGL_VENDOR_LIBRARY_FILENAMES from the user always wins.
#[cfg(target_os = "linux")]
fn prefer_mesa_egl() {
    const MESA: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
    let nvidia_loaded = std::path::Path::new("/proc/driver/nvidia").exists();
    if std::env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_none()
        && !nvidia_loaded
        && std::path::Path::new(MESA).exists()
    {
        std::env::set_var("__EGL_VENDOR_LIBRARY_FILENAMES", MESA);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    prefer_mesa_egl();
    tauri::Builder::default()
        // Only one copy runs: a second launch shows the existing overlay and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch asks for the overlay: show it whatever the watcher did.
            app.state::<Presence>().owner_chose();
            show_overlay(app);
        }))
        .manage(Presence::new())
        .manage(InputRects(Mutex::new(Vec::new())))
        .manage(HoverInput(std::sync::atomic::AtomicU8::new(HOVER_UNKNOWN)))
        .manage(Dragging(Default::default()))
        .invoke_handler(tauri::generate_handler![
            overlay_status,
            set_interaction,
            set_visibility,
            move_overlay_by,
            save_overlay_position,
            resize_overlay,
            set_input_rects,
            start_overlay_drag,
            end_overlay_drag,
            set_toggle_shortcut,
            set_action_shortcut,
            set_buttons_mode,
            clear_buttons,
            tracker_state,
            toggle_step,
            select_character,
            identity::identity_observed,
            identity::identity_ready,
            reset_progress,
            set_compass_optional,
            set_compass_enabled,
            set_auto_hide,
            minimap_state,
            layout_state,
            in_zone,
            restart::restart_latest,
            client_log,
            page_ready,
            quit
        ])
        .setup(|app| {
            let settings = load_settings(app.handle());
            // Wayland: make the overlay a layer surface before it is first shown.
            #[cfg(target_os = "linux")]
            let layer_shell = layer_shell::supported()
                && overlay(app.handle())
                    .and_then(|window| window.gtk_window().map_err(|e| e.to_string()))
                    .map(|gtk_window| layer_shell::init(&gtk_window, settings.overlay_x, settings.overlay_y))
                    .is_ok();
            if let Err(error) = make_compass(app.handle()) {
                eprintln!("Overlay: compass window not made: {error}");
            }
            #[cfg(target_os = "linux")]
            if layer_shell {
                if let Some(Ok(gtk_window)) = compass(app.handle()).map(|w| w.gtk_window()) {
                    layer_shell::init_compass(&gtk_window);
                }
            }
            #[cfg(not(target_os = "linux"))]
            let layer_shell = false;
            app.manage(OverlayState(Mutex::new(Status {
                visible: false,
                interactive: false,
                toggle_shortcut: settings.toggle_shortcut.clone(),
                tick_shortcut: settings.tick_shortcut.clone(),
                tick_buttons: gamepad::label(&settings.tick_buttons),
                undo_shortcut: settings.undo_shortcut.clone(),
                undo_buttons: gamepad::label(&settings.undo_buttons),
                setting_buttons: None,
                shortcut_error: None,
                last_error: None,
                layer_shell,
                watches_game: game_on_screen().is_some(),
            })));
            // Before the tracker and minimap threads, which both feed it.
            let layouts = app.path().app_data_dir().ok().map(|dir| dir.join("layouts"));
            app.manage(layout::Recorder::new(layouts));
            app.manage(tracker::init(app.handle()));
            identity::spawn(app.handle().clone());
            relock(&app.state::<tracker::Tracker>().0).sync_navigation(app.handle());
            tracker::spawn(app.handle().clone());
            quest_screen::spawn(app.handle().clone());
            let reader = minimap::init(RADAR);
            if RADAR {
                minimap::spawn(app.handle().clone(), &reader);
            }
            app.manage(reader);
            #[cfg(not(target_os = "linux"))]
            watch_input_hover(app.handle().clone());

            // The global shortcuts: show/hide, and "Tick next" when set. A failure is shown in
            // the settings menu.
            let plugin = tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let action = snapshot(app).ok().and_then(|status| {
                        Action::ALL.into_iter().find(|action| action.shortcut(&status).and_then(|a| parse_shortcut(a).ok()).as_ref() == Some(shortcut))
                    });
                    match action {
                        Some(action) => act(app, action),
                        None => toggle_visibility(app),
                    }
                })
                .build();
            let registered = app
                .handle()
                .plugin(plugin)
                .map_err(|e| e.to_string())
                .and_then(|()| register_shortcuts(app.handle(), &settings.toggle_shortcut, [settings.tick_shortcut.as_deref(), settings.undo_shortcut.as_deref()]));
            app.manage(gamepad::Pad::new([settings.tick_buttons.clone(), settings.undo_buttons.clone()]));
            gamepad::spawn(app.handle().clone());
            if let Err(error) = registered {
                eprintln!("Overlay: global shortcut not registered: {error}");
                relock(&app.state::<OverlayState>().0).shortcut_error = Some(error);
            }
            // The overlay is shown once its page has loaded (`page_ready`), and hidden
            // while the game is off screen.
            watch_game(app.handle().clone());
            #[cfg(unix)]
            quit_on_signals(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Unable to start Batonga overlay")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit) {
                save_on_exit(app);
                identity::stop();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F13: every status the page gets says whether the app can watch the game.
    #[test]
    fn the_status_says_whether_the_game_is_watched() {
        let status = Status {
            visible: false, interactive: false, toggle_shortcut: String::new(), tick_shortcut: None,
            tick_buttons: None, undo_shortcut: None, undo_buttons: None, setting_buttons: None, shortcut_error: None,
            last_error: None, layer_shell: false, watches_game: true,
        };
        assert_eq!(serde_json::to_value(status).unwrap()["watchesGame"], serde_json::json!(true));
        #[cfg(not(target_os = "linux"))]
        assert!(game_on_screen().is_none(), "nothing watches the game here: watchesGame is false");
    }

    /// C1 (2026-12-06): Tauri makes the overlay at start and not the compass, which
    /// `make_compass` makes from the same entry only while the radar runs; parked, `compass`
    /// gives none to anything that asks (showing and hiding the overlay, the layer surface).
    #[test]
    fn the_compass_window_is_made_only_while_the_radar_runs() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = config["app"]["windows"].as_array().unwrap();
        let entry = |label: &str| windows.iter().find(|w| w["label"] == label).unwrap();
        assert_eq!(entry("compass")["create"], false, "made by make_compass, not at start");
        assert_eq!(entry("compass")["url"], "compass.html");
        assert!(entry("overlay").get("create").is_none_or(|create| create == true));
        assert_eq!(windows.len(), 2);
    }

    #[test]
    fn legacy_capture_settings_do_not_disable_reading_or_change_other_preferences() {
        let old: Settings = serde_json::from_str(r#"{"readMinimap":false,"windowsCaptureOptIn":false,"toggleShortcut":"F9","overlayX":80}"#).unwrap();
        assert_eq!(old.toggle_shortcut, "F9");
        assert_eq!(old.overlay_x, 80);
        let saved = serde_json::to_value(old).unwrap();
        assert!(saved.get("readMinimap").is_none());
        assert!(saved.get("windowsCaptureOptIn").is_none());
        // Old settings do not switch reading off; the radar's own switch does.
        assert!(minimap::init(true).last.lock().unwrap().enabled);
        assert!(!minimap::init(false).last.lock().unwrap().enabled, "parked: the pages hide its settings");
    }

    #[test]
    fn a_panic_in_one_frame_does_not_stop_the_next() {
        let state = Mutex::new(vec![1]);
        let first = guarded::<()>("Test: a frame", || {
            state.lock().unwrap().push(2);
            let _held = state.lock();
            panic!("boom");
        });
        assert!(first.is_none());
        // Poisoned while held: plain `lock()` fails from now on, `relock` does not.
        assert!(state.is_poisoned() && state.lock().is_err());
        let next = guarded("Test: a frame", || {
            relock(&state).push(3);
            relock(&state).clone()
        });
        assert_eq!(next, Some(vec![1, 2, 3]));
    }

    #[test]
    fn the_owners_choice_clears_the_watchers_owed_show() {
        let presence = Presence::new();
        presence.hidden_by_watcher.store(true, std::sync::atomic::Ordering::SeqCst);
        presence.owner_chose();
        assert!(!presence.hidden_by_watcher.load(std::sync::atomic::Ordering::SeqCst));
    }

    /// T3 (council F9): a write that fails leaves the old file whole, and no half-written
    /// temporary file behind; the next write that works replaces it.
    #[test]
    fn a_failed_write_leaves_the_old_file_whole() {
        let dir = std::env::temp_dir().join(format!("poe-batonga-test-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("progress.json");
        write_through_temp(&path, b"old").unwrap();
        // The temporary file cannot be made (a folder has its name): on every system, as any user.
        std::fs::create_dir(dir.join("progress.json.tmp")).unwrap();
        assert!(write_through_temp(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        std::fs::remove_dir(dir.join("progress.json.tmp")).unwrap();
        write_through_temp(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(!dir.join("progress.json.tmp").exists());
        // The folder cannot be made (a file stands where it should be): an error, nothing written.
        assert!(write_through_temp(&path.join("inside.json"), b"x").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_torn_settings_file_is_kept_and_the_defaults_used() {
        let dir = std::env::temp_dir().join(format!("poe-batonga-test-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(SETTINGS_FILE);
        let settings = Settings { toggle_shortcut: "F9".into(), overlay_x: 80, overlay_y: 90, ..Settings::default() };
        write_through_temp(&path, &serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
        assert_eq!(read_settings(&path).overlay_x, 80);
        assert!(!dir.join("settings.json.tmp").exists());
        // Cut short (a crash while writing, before v0.1.83): kept as .bad, defaults used.
        std::fs::write(&path, br#"{"toggleShortcut":"F9","over"#).unwrap();
        let read = read_settings(&path);
        assert_eq!((read.toggle_shortcut.as_str(), read.overlay_x), (DEFAULT_TOGGLE_SHORTCUT, 20));
        assert!(!path.exists());
        assert_eq!(std::fs::read(dir.join("settings.json.bad")).unwrap(), br#"{"toggleShortcut":"F9","over"#);
        // No file at all: the defaults, nothing kept.
        assert_eq!(read_settings(&path).overlay_y, 170);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepts_the_accelerators_the_settings_menu_records() {
        for accelerator in ["Ctrl+Space", "Ctrl+Alt+KeyO", "Shift+F5", "Super+Digit1", "F9"] {
            assert!(parse_shortcut(accelerator).is_ok(), "{accelerator}");
        }
        assert!(parse_shortcut("Ctrl+").is_err());
    }
}

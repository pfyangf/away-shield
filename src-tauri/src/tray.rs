//! System tray menu: Lock, power/privacy toggles, theme, Quit.
//!
//! Lock goes through the same async [`crate::arm_lock`] path as the control
//! panel / hotkey so the PIN gate and WebView2-safe overlay create apply.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::domain::settings::{Settings, Theme};
use crate::domain::settings_store;
use crate::{request_lock_async, show_main_window, AppState};

/// Live tray check items so UI / settings updates can keep marks in sync.
pub struct TrayChecks {
    pub keep_awake: CheckMenuItem<tauri::Wry>,
    pub display_on: CheckMenuItem<tauri::Wry>,
    pub hide_titles: CheckMenuItem<tauri::Wry>,
    pub theme_dark: CheckMenuItem<tauri::Wry>,
    pub theme_light: CheckMenuItem<tauri::Wry>,
}

impl TrayChecks {
    pub fn sync_from(&self, settings: &Settings) {
        let _ = self.keep_awake.set_checked(settings.keep_awake);
        let _ = self.display_on.set_checked(settings.display_on);
        let _ = self.hide_titles.set_checked(settings.hide_titles);
        let _ = self
            .theme_dark
            .set_checked(matches!(settings.theme, Theme::Dark));
        let _ = self
            .theme_light
            .set_checked(matches!(settings.theme, Theme::Light));
    }
}

pub fn install(app: &App) -> tauri::Result<TrayChecks> {
    let settings = app
        .state::<AppState>()
        .settings
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let lock_i = MenuItem::with_id(app, "lock", "Lock", true, None::<&str>)?;
    let keep_awake = CheckMenuItem::with_id(
        app,
        "keep_awake",
        "Keep awake",
        true,
        settings.keep_awake,
        None::<&str>,
    )?;
    let display_on = CheckMenuItem::with_id(
        app,
        "display_on",
        "Display always on",
        true,
        settings.display_on,
        None::<&str>,
    )?;
    let hide_titles = CheckMenuItem::with_id(
        app,
        "hide_titles",
        "Hide task titles",
        true,
        settings.hide_titles,
        None::<&str>,
    )?;
    let theme_dark = CheckMenuItem::with_id(
        app,
        "theme_dark",
        "Dark",
        true,
        matches!(settings.theme, Theme::Dark),
        None::<&str>,
    )?;
    let theme_light = CheckMenuItem::with_id(
        app,
        "theme_light",
        "Light",
        true,
        matches!(settings.theme, Theme::Light),
        None::<&str>,
    )?;
    let theme_menu = Submenu::with_id_and_items(
        app,
        "theme",
        "Theme",
        true,
        &[&theme_dark, &theme_light],
    )?;
    let show_i = MenuItem::with_id(app, "show", "Open control panel", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &lock_i,
            &sep1,
            &keep_awake,
            &display_on,
            &hide_titles,
            &theme_menu,
            &sep2,
            &show_i,
            &quit_i,
        ],
    )?;

    let checks = TrayChecks {
        keep_awake: keep_awake.clone(),
        display_on: display_on.clone(),
        hide_titles: hide_titles.clone(),
        theme_dark: theme_dark.clone(),
        theme_light: theme_light.clone(),
    };

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("bundled window icon");

    TrayIconBuilder::with_id("away-shield-tray")
        .icon(icon)
        .tooltip("Away Shield")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Left-click still opens the menu (show_menu_on_left_click);
                // double-duty: also surface the control panel on left-up when unlocked.
                let app = tray.app_handle();
                let locked = app
                    .try_state::<AppState>()
                    .and_then(|s| s.locked.lock().ok().map(|g| *g))
                    .unwrap_or(false);
                if !locked {
                    show_main_window(app);
                }
            }
        })
        .build(app)?;

    Ok(checks)
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "lock" => request_lock_async(app),
        "show" => show_main_window(app),
        "quit" => quit_best_effort(app),
        "keep_awake" | "display_on" | "hide_titles" | "theme_dark" | "theme_light" => {
            if let Err(err) = toggle_setting(app, id) {
                let _ = app.emit("tray-error", err);
            }
        }
        _ => {}
    }
}

fn toggle_setting(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "app state missing".to_string())?;

    let mut next = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .clone();

    match id {
        "keep_awake" => next.keep_awake = !next.keep_awake,
        "display_on" => next.display_on = !next.display_on,
        "hide_titles" => next.hide_titles = !next.hide_titles,
        "theme_dark" => next.theme = Theme::Dark,
        "theme_light" => next.theme = Theme::Light,
        _ => return Ok(()),
    }

    apply_settings_update(app, &state, next)
}

/// Shared path for tray toggles and the `update_settings` command.
pub fn apply_settings_update(
    app: &AppHandle,
    state: &AppState,
    next: Settings,
) -> Result<(), String> {
    let next = next.sanitized();

    let prev_hotkey = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .hotkey
        .clone();

    let was_locked = *state
        .locked
        .lock()
        .map_err(|_| "lock poisoned".to_string())?;

    {
        let mut settings = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?;
        *settings = next.clone();
    }

    if was_locked {
        let mut power = state
            .power
            .lock()
            .map_err(|_| "power poisoned".to_string())?;
        power
            .set(next.keep_awake, next.display_on)
            .map_err(|e| e.to_string())?;
    }

    if let Ok(dir) = app.path().app_config_dir() {
        if let Err(err) = settings_store::save_to_dir(&dir, &next) {
            eprintln!("away-shield: failed to save settings: {err}");
        }
    }

    if let Ok(tray) = state.tray.lock() {
        if let Some(checks) = tray.as_ref() {
            checks.sync_from(&next);
        }
    }

    if next.hotkey != prev_hotkey {
        crate::hotkey::reregister(app, &next.hotkey);
    }

    let _ = app.emit("settings-changed", next);
    Ok(())
}

/// Tray **Quit**: best-effort power clear, then exit. Never blocks the main
/// thread.
///
/// Menu events run on the main thread. An in-flight `arm_lock` (async) may hold
/// `transition` while it waits for the main thread to create overlay webviews,
/// so a blocking `transition.lock()` here could deadlock. Instead the cleanup
/// runs on the async runtime (off the main thread) and only uses `try_lock` on
/// `power`; if `power` is busy, cleanup is skipped. `transition` is not taken at
/// all. Overlays are not destroyed here; process exit tears down all windows.
/// `app.exit(0)` is always reached.
fn quit_best_effort(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(state) = app.try_state::<AppState>() {
            match state.power.try_lock() {
                Ok(mut power) => {
                    if let Err(err) = power.clear() {
                        eprintln!("away-shield: quit: power clear failed: {err}");
                    }
                }
                Err(_) => {
                    eprintln!("away-shield: quit: power busy; skipping power clear");
                }
            }
        }
        app.exit(0);
    });
}

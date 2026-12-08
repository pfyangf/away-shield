//! Global hotkey registration (`Super+Shift+L` → Win+Shift+L on Windows).

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::domain::settings::DEFAULT_HOTKEY;
use crate::request_lock_async;

/// Install the plugin with a handler that locks when the configured hotkey is pressed.
pub fn install_plugin(app: &AppHandle) -> tauri::Result<()> {
    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                let Some(state) = app.try_state::<crate::AppState>() else {
                    return;
                };
                let configured = state
                    .settings
                    .lock()
                    .ok()
                    .map(|s| s.hotkey.clone())
                    .unwrap_or_else(|| DEFAULT_HOTKEY.to_string());
                let Ok(expected) = configured.parse::<Shortcut>() else {
                    return;
                };
                if shortcut.id() == expected.id() {
                    request_lock_async(app);
                }
            })
            .build(),
    )?;
    Ok(())
}

/// Register (or replace) the active global shortcut. Failures are logged; the app keeps running.
pub fn register_current(app: &AppHandle, hotkey: &str) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if let Err(err) = gs.register(hotkey) {
        // Headless CI / shortcut already taken: non-fatal.
        eprintln!("away-shield: global hotkey `{hotkey}` not registered: {err}");
    }
}

pub fn reregister(app: &AppHandle, hotkey: &str) {
    register_current(app, hotkey);
}

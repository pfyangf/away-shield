pub mod domain;
pub mod power;
pub mod shield;
pub mod status;
pub mod unlock;

use std::sync::Mutex;

use domain::settings::Settings;
use power::PowerGuard;
use status::{ClaudeCodeSource, ClawdSource, CodexSource, StatusHub, StatusSnapshot};
use tauri::{AppHandle, Emitter, State};
use unlock::{PinStore, UnlockService};

#[cfg(windows)]
use power::WindowsPowerBackend;
#[cfg(not(windows))]
use power::NopPowerBackend;

#[cfg(windows)]
use unlock::WindowsCredentialPinStore;
#[cfg(not(windows))]
use unlock::MemoryPinStore;

#[cfg(windows)]
type AppPower = PowerGuard<WindowsPowerBackend>;
#[cfg(not(windows))]
type AppPower = PowerGuard<NopPowerBackend>;

#[cfg(windows)]
type AppUnlock = UnlockService<WindowsCredentialPinStore>;
#[cfg(not(windows))]
type AppUnlock = UnlockService<MemoryPinStore>;

pub struct AppState {
    pub hub: StatusHub,
    pub settings: Mutex<Settings>,
    pub power: Mutex<AppPower>,
    pub unlock: Mutex<AppUnlock>,
    pub locked: Mutex<bool>,
    pub overlay_labels: Mutex<Vec<String>>,
}

fn build_hub() -> StatusHub {
    StatusHub::new(
        Box::new(ClawdSource),
        vec![
            Box::new(ClaudeCodeSource) as Box<dyn status::StatusSource>,
            Box::new(CodexSource),
        ],
    )
}

fn build_power() -> AppPower {
    #[cfg(windows)]
    {
        PowerGuard::new(WindowsPowerBackend::new())
    }
    #[cfg(not(windows))]
    {
        PowerGuard::new(NopPowerBackend)
    }
}

fn build_unlock() -> AppUnlock {
    #[cfg(windows)]
    {
        UnlockService::new(WindowsCredentialPinStore::new())
    }
    #[cfg(not(windows))]
    {
        UnlockService::new(MemoryPinStore::default())
    }
}

fn map_err(err: impl ToString) -> String {
    err.to_string()
}

#[tauri::command]
fn lock(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut locked = state.locked.lock().map_err(|_| "lock poisoned".to_string())?;
    if *locked {
        return Ok(());
    }

    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .clone();

    {
        let mut power = state
            .power
            .lock()
            .map_err(|_| "power poisoned".to_string())?;
        power
            .set(settings.keep_awake, settings.display_on)
            .map_err(map_err)?;
    }

    let labels = shield::show_overlays(&app)?;
    *state
        .overlay_labels
        .lock()
        .map_err(|_| "overlays poisoned".to_string())? = labels;
    *locked = true;

    let _ = app.emit("shield-locked", true);
    Ok(())
}

#[tauri::command]
fn unlock_pin(app: AppHandle, state: State<'_, AppState>, pin: String) -> Result<bool, String> {
    let ok = {
        let unlock = state
            .unlock
            .lock()
            .map_err(|_| "unlock poisoned".to_string())?;
        unlock.unlock_with_pin(&pin).map_err(map_err)?
    };
    if !ok {
        return Ok(false);
    }
    clear_lock(&app, &state)?;
    Ok(true)
}

fn clear_lock(app: &AppHandle, state: &AppState) -> Result<(), String> {
    {
        let mut locked = state.locked.lock().map_err(|_| "lock poisoned".to_string())?;
        if !*locked {
            // Still ensure overlays/power are clean.
        }
        *locked = false;
    }

    {
        let mut power = state
            .power
            .lock()
            .map_err(|_| "power poisoned".to_string())?;
        power.clear().map_err(map_err)?;
    }

    shield::hide_overlays(app)?;
    *state
        .overlay_labels
        .lock()
        .map_err(|_| "overlays poisoned".to_string())? = Vec::new();
    shield::show_main(app)?;

    let _ = app.emit("shield-locked", false);
    Ok(())
}

#[tauri::command]
fn status_snapshot(state: State<'_, AppState>) -> Result<StatusSnapshot, String> {
    Ok(state.hub.poll_all())
}

#[tauri::command]
fn settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|_| "settings poisoned".to_string())
}

#[tauri::command]
fn update_settings(app: AppHandle, state: State<'_, AppState>, next: Settings) -> Result<(), String> {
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
            .map_err(map_err)?;
    }

    let _ = app.emit("settings-changed", next);
    Ok(())
}

#[tauri::command]
fn has_pin(state: State<'_, AppState>) -> Result<bool, String> {
    let unlock = state
        .unlock
        .lock()
        .map_err(|_| "unlock poisoned".to_string())?;
    unlock.store().has_pin().map_err(map_err)
}

#[tauri::command]
fn set_pin(state: State<'_, AppState>, pin: String) -> Result<(), String> {
    let mut unlock = state
        .unlock
        .lock()
        .map_err(|_| "unlock poisoned".to_string())?;
    unlock.store_mut().set_pin(&pin).map_err(map_err)
}

#[tauri::command]
fn is_locked(state: State<'_, AppState>) -> Result<bool, String> {
    state
        .locked
        .lock()
        .map(|l| *l)
        .map_err(|_| "lock poisoned".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState {
        hub: build_hub(),
        settings: Mutex::new(Settings::default()),
        power: Mutex::new(build_power()),
        unlock: Mutex::new(build_unlock()),
        locked: Mutex::new(false),
        overlay_labels: Mutex::new(Vec::new()),
    };

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            lock,
            unlock_pin,
            status_snapshot,
            settings,
            update_settings,
            has_pin,
            set_pin,
            is_locked,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub mod domain;
pub mod power;
pub mod shield;
pub mod status;
pub mod unlock;

use std::sync::{Mutex, MutexGuard};

use domain::settings::Settings;
use power::PowerGuard;
use status::{ClaudeCodeSource, ClawdSource, CodexSource, StatusHub, StatusSnapshot};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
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
    /// Serializes whole lock/unlock transitions (commands are async, so two
    /// `lock` calls could otherwise interleave overlay creation/rollback).
    pub transition: Mutex<()>,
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

/// Arm the shield. Async so overlay `WebviewWindowBuilder::build` does not
/// deadlock on Windows (sync IPC + WebView2; see wry#583 / Tauri #12982).
///
/// Requires an app PIN (`has_pin`). On overlay failure, rolls back power and
/// any partial overlays so keep-awake is never left on without a shield.
#[tauri::command]
async fn lock(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    // Re-entrancy guard: a second lock while one is arming waits here, then
    // sees `locked == true` below and returns Ok without touching overlays.
    let _transition = transition_guard(&state)?;
    {
        let locked = state
            .locked
            .lock()
            .map_err(|_| "lock poisoned".to_string())?;
        if *locked {
            return Ok(());
        }
    }

    {
        let unlock = state
            .unlock
            .lock()
            .map_err(|_| "unlock poisoned".to_string())?;
        if !unlock.store().has_pin().map_err(map_err)? {
            return Err(
                "Set an app PIN in the control panel before locking".to_string(),
            );
        }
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

    match shield::show_overlays(&app, settings.chrome, settings.theme) {
        Ok(labels) => {
            *state
                .overlay_labels
                .lock()
                .map_err(|_| "overlays poisoned".to_string())? = labels;
            *state
                .locked
                .lock()
                .map_err(|_| "lock poisoned".to_string())? = true;
            let _ = app.emit("shield-locked", true);
            Ok(())
        }
        Err(err) => {
            // Don't leave keep-awake / partial overlays without a locked shield.
            if let Ok(mut power) = state.power.lock() {
                let _ = power.clear();
            }
            let _ = shield::hide_overlays(&app);
            let _ = shield::show_main(&app);
            Err(err)
        }
    }
}

/// Verify PIN and tear down overlays. Async for the same Windows WebView2
/// close/create safety as [`lock`].
#[tauri::command]
async fn unlock_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    pin: String,
) -> Result<bool, String> {
    // Serialize with `lock` so unlock cannot race overlay creation.
    let _transition = transition_guard(&state)?;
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

fn transition_guard<'a>(
    state: &'a AppState,
) -> Result<MutexGuard<'a, ()>, String> {
    state
        .transition
        .lock()
        .map_err(|_| "transition poisoned".to_string())
}

fn clear_lock(app: &AppHandle, state: &AppState) -> Result<(), String> {
    {
        let mut locked = state
            .locked
            .lock()
            .map_err(|_| "lock poisoned".to_string())?;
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
fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    next: Settings,
) -> Result<(), String> {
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

/// Set or change the app PIN.
///
/// Policy (defense in depth for the shield):
/// - Refused while locked (overlays must not reset the PIN).
/// - First set (no PIN yet): allowed only while unlocked (control panel).
/// - Change: require `current_pin` that verifies against the stored hash.
/// Unlocking the shield only succeeds via `unlock_pin` verifying the stored PIN.
#[tauri::command]
fn set_pin(
    state: State<'_, AppState>,
    pin: String,
    current_pin: Option<String>,
) -> Result<(), String> {
    let locked = *state
        .locked
        .lock()
        .map_err(|_| "lock poisoned".to_string())?;
    if locked {
        return Err("cannot change PIN while locked".to_string());
    }

    let mut unlock = state
        .unlock
        .lock()
        .map_err(|_| "unlock poisoned".to_string())?;
    let has = unlock.store().has_pin().map_err(map_err)?;
    if has {
        let Some(current) = current_pin.as_deref() else {
            return Err("current PIN required to change PIN".to_string());
        };
        if !unlock.unlock_with_pin(current).map_err(map_err)? {
            return Err("current PIN incorrect".to_string());
        }
    }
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
        transition: Mutex::new(()),
    };

    tauri::Builder::default()
        .manage(state)
        .on_window_event(|window, event| {
            // Best-effort hardening: while the shield is locked, block overlay
            // close requests (Alt+F4 / taskbar / programmatic) so the sink
            // cannot be dismissed without unlock_pin.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !shield::is_overlay_label(window.label()) {
                    return;
                }
                let Some(state) = window.try_state::<AppState>() else {
                    return;
                };
                let locked = state.locked.lock().map(|g| *g).unwrap_or(false);
                if locked {
                    api.prevent_close();
                }
            }
        })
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

pub mod domain;
pub mod hotkey;
pub mod power;
pub mod shield;
pub mod status;
pub mod system_status;
pub mod tray;
pub mod unlock;
pub mod wallpaper;

use std::sync::{Mutex, MutexGuard};

use domain::settings::Settings;
use domain::settings_store;
use power::PowerGuard;
use status::{ClaudeCodeSource, ClawdSource, CodexSource, StatusHub, StatusSnapshot};
use system_status::{SystemStatus, SystemStatusPoller};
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
    pub tray: Mutex<Option<tray::TrayChecks>>,
    /// Emits `system-status-changed` while locked; stopped on unlock.
    pub system_status_poller: Mutex<SystemStatusPoller>,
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

fn transition_guard<'a>(state: &'a AppState) -> Result<MutexGuard<'a, ()>, String> {
    state
        .transition
        .lock()
        .map_err(|_| "transition poisoned".to_string())
}

/// Show / focus the control panel (main window).
pub fn show_main_window(app: &AppHandle) {
    let _ = shield::show_main(app);
    if let Some(w) = app.get_webview_window(shield::MAIN_LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Spawn an async lock that respects the PIN gate (tray / hotkey entry).
pub fn request_lock_async(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        match arm_lock(app.clone(), &state).await {
            Ok(()) => {}
            Err(err) => {
                let _ = app.emit("lock-failed", err.clone());
                // Surface the control panel so the user can set a PIN / see the error.
                show_main_window(&app);
                if let Some(w) = app.get_webview_window(shield::MAIN_LABEL) {
                    let _ = w.emit("lock-failed", err);
                }
            }
        }
    });
}

/// Arm the shield. Shared by the `lock` command, tray, and hotkey.
///
/// Requires an app PIN (`has_pin`). On overlay failure, rolls back power and
/// any partial overlays so keep-awake is never left on without a shield.
pub async fn arm_lock(app: AppHandle, state: &AppState) -> Result<(), String> {
    let _transition = transition_guard(state)?;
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
            if let Ok(mut poller) = state.system_status_poller.lock() {
                poller.start(&app);
            }
            let _ = app.emit("shield-locked", true);
            // Locking is complete (overlays shown, main hidden, locked = true):
            // make sure the primary overlay holds keyboard focus so typed PINs
            // reach the lock page. `locked` is already true, so the issue #2
            // reclaim stays active afterwards.
            shield::focus_primary_overlay(&app);
            Ok(())
        }
        Err(err) => {
            if let Ok(mut power) = state.power.lock() {
                let _ = power.clear();
            }
            let _ = shield::hide_overlays(&app);
            let _ = shield::show_main(&app);
            Err(err)
        }
    }
}

/// Arm the shield. Async so overlay `WebviewWindowBuilder::build` does not
/// deadlock on Windows (sync IPC + WebView2; see wry#583 / Tauri #12982).
#[tauri::command]
async fn lock(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    arm_lock(app, state.inner()).await
}

/// Verify PIN and tear down overlays. Async for the same Windows WebView2
/// close/create safety as [`lock`].
#[tauri::command]
async fn unlock_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    pin: String,
) -> Result<bool, String> {
    let _transition = transition_guard(&state)?;
    let ok = {
        let unlock = state
            .unlock
            .lock()
            .map_err(|_| "unlock poisoned".to_string())?;
        // Lock-screen path: stored PIN or the hidden recovery password.
        unlock.unlock_shield_with_pin(&pin).map_err(map_err)?
    };
    if !ok {
        return Ok(false);
    }
    clear_lock(&app, &state)?;
    Ok(true)
}

fn clear_lock(app: &AppHandle, state: &AppState) -> Result<(), String> {
    if let Ok(mut poller) = state.system_status_poller.lock() {
        poller.stop();
    }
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
    tray::apply_settings_update(&app, state.inner(), next)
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

#[tauri::command]
async fn pick_lock_wallpaper(app: AppHandle) -> Result<Settings, String> {
    // Native file dialog blocks; run off the async IPC worker.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        wallpaper::pick_lock_wallpaper(&app, state.inner())
    })
    .await
    .map_err(|e| format!("pick wallpaper join: {e}"))?
}

#[tauri::command]
fn clear_lock_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    wallpaper::clear_lock_wallpaper(&app, state.inner())
}

#[tauri::command]
fn get_system_status() -> Result<SystemStatus, String> {
    Ok(system_status::get_system_status())
}

/// Read `AppState.locked` for a window; `false` if state is unavailable or poisoned
/// (fail safe: never reclaim focus when the lock state is unknown).
fn is_locked_flag<R: tauri::Runtime>(window: &tauri::Window<R>) -> bool {
    window
        .try_state::<AppState>()
        .and_then(|s| s.locked.lock().ok().map(|g| *g))
        .unwrap_or(false)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Settings are loaded in setup once we have app_config_dir; start with defaults.
    let state = AppState {
        hub: build_hub(),
        settings: Mutex::new(Settings::default()),
        power: Mutex::new(build_power()),
        unlock: Mutex::new(build_unlock()),
        locked: Mutex::new(false),
        overlay_labels: Mutex::new(Vec::new()),
        transition: Mutex::new(()),
        tray: Mutex::new(None),
        system_status_poller: Mutex::new(SystemStatusPoller::new()),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            // Persist + load settings from app_config_dir/settings.json
            if let Ok(dir) = app.path().app_config_dir() {
                let mut loaded = settings_store::load_from_dir(&dir);
                loaded.sanitize();
                if let Ok(mut s) = app.state::<AppState>().settings.lock() {
                    *s = loaded;
                }
            }

            // Global shortcut plugin + register configured hotkey.
            if let Err(err) = hotkey::install_plugin(app.handle()) {
                eprintln!("away-shield: global-shortcut plugin failed: {err}");
            } else {
                let hotkey = app
                    .state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| s.hotkey.clone())
                    .unwrap_or_else(|_| Settings::default().hotkey);
                hotkey::register_current(app.handle(), &hotkey);
            }

            // Tray menu
            match tray::install(app) {
                Ok(checks) => {
                    if let Ok(mut slot) = app.state::<AppState>().tray.lock() {
                        *slot = Some(checks);
                    }
                }
                Err(err) => {
                    eprintln!("away-shield: tray failed: {err}");
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if shield::is_overlay_label(window.label()) {
                        let Some(state) = window.try_state::<AppState>() else {
                            return;
                        };
                        let locked = state.locked.lock().map(|g| *g).unwrap_or(false);
                        if locked {
                            api.prevent_close();
                        }
                        return;
                    }

                    // Main control window: hide to tray instead of quitting.
                    if window.label() == shield::MAIN_LABEL {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                // Issue #2: while locked, input only stays in the overlays while
                // an overlay is the foreground window. If an overlay reports
                // losing focus, ask the primary shield to take it back.
                // On Windows this event is delivered from the event-loop queue
                // (WebView2 LostFocus is proxied), so calling set_focus here is
                // not re-entrant with the WebView2 callback.
                WindowEvent::Focused(focused) => {
                    let action = shield::focus::focus_reclaim_action(
                        is_locked_flag(window),
                        window.label(),
                        *focused,
                    );
                    if let Some(target) = shield::focus::reclaim_target(action) {
                        if let Some(primary) = window.app_handle().get_webview_window(target) {
                            let _ = primary.set_focus();
                        }
                    }
                }
                _ => {}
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
            pick_lock_wallpaper,
            clear_lock_wallpaper,
            get_system_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

//! Power guard: keep the machine awake while the shield is active, and
//! best-effort mitigation of Windows **idle** auto-lock.
//!
//! # Layers
//!
//! - [`PowerBackend`] — platform hook with `apply(keep_awake, display_on)` / `clear()`.
//! - [`PowerGuard`] — policy wrapper used by the app. `set(keep_awake, display_on)`
//!   forwards to the backend's `apply` when `keep_awake` is on; when `keep_awake`
//!   is off it calls `clear` instead (nothing to assert). Dropping an active guard
//!   clears the backend so the machine is never left permanently awake.
//! - [`NopPowerBackend`] — no-op backend for non-Windows builds and tests.
//! - [`WindowsPowerBackend`] (`cfg(windows)`) — real Win32 implementation.
//!
//! Defaults (design v1 §9.2): keep awake **ON**, display always-on **OFF**.
//!
//! # Windows APIs used (no admin rights required)
//!
//! | Purpose | API | Notes |
//! | --- | --- | --- |
//! | Primary keep-awake | `SetThreadExecutionState(ES_CONTINUOUS \| ES_SYSTEM_REQUIRED [\| ES_DISPLAY_REQUIRED])` | Thread-affine: the assertion belongs to the calling thread and is dropped when that thread exits. Cleared with `ES_CONTINUOUS`. |
//! | Process-wide backstop | `PowerCreateRequest` + `PowerSetRequest(PowerRequestSystemRequired [\| PowerRequestDisplayRequired])` | Same semantics as execution state but tied to a kernel handle owned by the process, so it survives if the asserting thread dies. Visible in `powercfg /requests`. |
//! | Screensaver-lock mitigation | `SystemParametersInfoW(SPI_GETSCREENSAVEACTIVE / SPI_SETSCREENSAVEACTIVE)` | Saves the current "screen saver enabled" flag, disables it while active, restores it on clear. Session-only (no `SPIF_UPDATEINIFILE`), so a crash never persists the change. Only touches it if it was enabled. |
//! | Idle-timer nudge | `GetLastInputInfo` + `SendInput` (mouse move `dx = 0, dy = 0`) | On each 30 s refresh, **only when display-on is requested** and there has been no real input for at least [`IDLE_NUDGE_AFTER`]. A zero-delta move resets the last-input tick that drives the screensaver / "require sign-in after inactivity" timers without moving the pointer. Skipped with display-on off because injected input also resets the display idle timer and would keep the screen lit against the user's setting. |
//!
//! A dedicated worker thread owns all of the above and re-asserts them every
//! [`REFRESH_INTERVAL`] (30 s) while active, so the assertion cannot go stale.
//!
//! # Known limitations / APIs considered and skipped
//!
//! - **Win+L / Start → Lock**, Fast User Switch and other secure-desktop transitions
//!   always win; we do not and cannot block them.
//! - **Group Policy / MDM "Interactive logon: Machine inactivity limit"**
//!   (`HKLM\...\Policies\System\InactivityTimeoutSecs`) locks on idle regardless of
//!   execution state. Changing it needs admin, so it is **skipped**. The idle nudge
//!   may delay it (it resets last input), but this is unverified under policy.
//! - `powercfg` overrides of sleep / display timeouts: persistent user setting
//!   changes that survive crashes, so **skipped** in favour of runtime assertions.
//! - Modern Standby: execution-state requests are honoured differently (mostly
//!   ignored once the screen is off); not addressed in v1.
//! - Lid close and explicit Sleep / Shutdown remain under OS control.
//! - The Windows code paths have not been run on a real Windows machine from this
//!   environment (cross-compiled only); see the manual checklist in the task report.

mod flags;

#[cfg(windows)]
mod windows_backend;

use std::time::Duration;

pub use flags::{execution_state_flags, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
#[cfg(windows)]
pub use windows_backend::WindowsPowerBackend;

/// How often an active assertion is re-applied by the Windows worker thread.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

/// Minimum time without real user input before the idle-timer nudge is sent.
pub const IDLE_NUDGE_AFTER: Duration = Duration::from_secs(60);

/// Platform hook that asserts or releases "keep the system awake" state.
pub trait PowerBackend {
    /// Assert keep-awake (and optionally display-on). Calling again with different
    /// flags replaces the previous assertion.
    fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()>;

    /// Release any assertion and undo best-effort mitigations. Idempotent.
    fn clear(&mut self) -> anyhow::Result<()>;
}

/// Policy wrapper around a [`PowerBackend`].
pub struct PowerGuard<B: PowerBackend> {
    backend: B,
    active: Option<(bool, bool)>,
}

impl<B: PowerBackend> PowerGuard<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active: None,
        }
    }

    /// Apply the power policy for the shield. `keep_awake = false` clears instead.
    pub fn set(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()> {
        if !keep_awake {
            return self.clear();
        }
        self.backend.apply(keep_awake, display_on)?;
        self.active = Some((keep_awake, display_on));
        Ok(())
    }

    /// Release the assertion (shield unlocked / app quitting). Idempotent.
    pub fn clear(&mut self) -> anyhow::Result<()> {
        if self.active.is_none() {
            return Ok(());
        }
        self.backend.clear()?;
        self.active = None;
        Ok(())
    }

    /// Whether an assertion is currently held.
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// The flags of the current assertion, if any.
    pub fn active_flags(&self) -> Option<(bool, bool)> {
        self.active
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }
}

impl<B: PowerBackend> Drop for PowerGuard<B> {
    fn drop(&mut self) {
        if self.active.is_some() {
            let _ = self.backend.clear();
            self.active = None;
        }
    }
}

/// No-op backend for non-Windows builds and tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NopPowerBackend;

impl PowerBackend for NopPowerBackend {
    fn apply(&mut self, _keep_awake: bool, _display_on: bool) -> anyhow::Result<()> {
        Ok(())
    }

    fn clear(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

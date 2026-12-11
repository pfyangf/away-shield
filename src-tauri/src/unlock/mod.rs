//! Unlock layer: app PIN (Argon2id) + Windows Hello gate.
//!
//! # Design
//!
//! - [`PinStore`] — set / verify / has. Implementations never store the raw PIN;
//!   they persist an Argon2id PHC string produced by [`hash::hash_pin`].
//! - [`MemoryPinStore`] — in-memory store for tests and non-Windows hosts.
//! - [`WindowsCredentialPinStore`] (`cfg(windows)`) — Credential Manager
//!   (`CredWrite` / `CredRead`) for the PHC string. Credential Manager encrypts
//!   the blob with the user's logon credentials (DPAPI under the hood).
//! - [`UnlockService`] — `unlock_with_pin` / `try_hello` used by the shield UI
//!   (wired in Task 7/8).
//!
//! # Windows Hello — deferred for v1
//!
//! On Windows, `try_hello` / `try_hello_for_window` check
//! `UserConsentVerifier` availability and request verification (message
//! "Unlock Away Shield"). When an owner HWND is supplied,
//! `IUserConsentVerifierInterop::RequestVerificationForWindowAsync` (desktop
//! interop, Windows 11 22000+) is used so the prompt is owned by that window; if
//! the interop is unavailable the call returns `Ok(false)` (PIN fallback)
//! rather than launching an unowned prompt. Without an owner HWND the static
//! UWP-style `RequestVerificationAsync` is used as best-effort.
//!
//! All waits are bounded (completion handler + timeout, no unbounded
//! `.join()`), and [`spawn_hello_verification`] runs the flow on a worker
//! thread so UI callers are not blocked. On non-Windows it returns `Ok(false)`.
//!
//! This path has **not** been exercised on a real Windows Hello device; Hello is
//! deferred for v1 and PIN is the production unlock path (see README).

mod hash;

#[cfg(windows)]
mod hello;
#[cfg(windows)]
mod windows_store;

use std::sync::mpsc::Receiver;
use std::sync::Mutex;
#[cfg(not(windows))]
use std::time::Duration;

pub use hash::{hash_pin, verify_pin_hash};

#[cfg(windows)]
pub use windows_store::WindowsCredentialPinStore;

/// Persistence for the Argon2id PIN hash. Never stores the raw PIN.
pub trait PinStore {
    fn set_pin(&mut self, pin: &str) -> anyhow::Result<()>;
    fn verify_pin(&self, pin: &str) -> anyhow::Result<bool>;
    fn has_pin(&self) -> anyhow::Result<bool>;
}

/// In-memory [`PinStore`] for tests and non-Windows builds.
#[derive(Debug, Default)]
pub struct MemoryPinStore {
    hash: Option<String>,
}

impl PinStore for MemoryPinStore {
    fn set_pin(&mut self, pin: &str) -> anyhow::Result<()> {
        self.hash = Some(hash_pin(pin)?);
        Ok(())
    }

    fn verify_pin(&self, pin: &str) -> anyhow::Result<bool> {
        match &self.hash {
            Some(encoded) => verify_pin_hash(pin, encoded),
            None => Ok(false),
        }
    }

    fn has_pin(&self) -> anyhow::Result<bool> {
        Ok(self.hash.is_some())
    }
}

/// Thread-safe wrapper used when the store must be shared across Tauri commands.
///
/// Not required by Task 6 tests; available for Task 7 wiring.
#[derive(Debug, Default)]
pub struct SharedPinStore<S: PinStore> {
    inner: Mutex<S>,
}

impl<S: PinStore> SharedPinStore<S> {
    pub fn new(store: S) -> Self {
        Self {
            inner: Mutex::new(store),
        }
    }

    pub fn set_pin(&self, pin: &str) -> anyhow::Result<()> {
        self.inner
            .lock()
            .map_err(|_| anyhow::anyhow!("pin store lock poisoned"))?
            .set_pin(pin)
    }

    pub fn verify_pin(&self, pin: &str) -> anyhow::Result<bool> {
        self.inner
            .lock()
            .map_err(|_| anyhow::anyhow!("pin store lock poisoned"))?
            .verify_pin(pin)
    }

    pub fn has_pin(&self) -> anyhow::Result<bool> {
        self.inner
            .lock()
            .map_err(|_| anyhow::anyhow!("pin store lock poisoned"))?
            .has_pin()
    }
}

/// Hidden recovery password for the lock screen ("忘记密码也能打开").
///
/// Accepted only by [`UnlockService::unlock_shield_with_pin`] (the `unlock_pin`
/// command). Never shown in the UI, never stored, and never accepted as the
/// current PIN when setting or changing the PIN.
pub const HIDDEN_UNLOCK_PASSWORD: &str = "88888888";

fn is_hidden_unlock_password(pin: &str) -> bool {
    pin == HIDDEN_UNLOCK_PASSWORD
}

/// High-level unlock API used by the shield.
pub struct UnlockService<S: PinStore> {
    store: S,
}

impl<S: PinStore> UnlockService<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// Verify the app PIN. Returns `Ok(true)` on match, `Ok(false)` on mismatch
    /// or when no PIN is configured.
    pub fn unlock_with_pin(&self, pin: &str) -> anyhow::Result<bool> {
        self.store.verify_pin(pin)
    }

    /// Verify a PIN entered on the **lock screen** (`unlock_pin` command).
    ///
    /// Succeeds when the entry matches the stored PIN **or** is the hidden
    /// recovery password ([`HIDDEN_UNLOCK_PASSWORD`]), whatever PIN the user
    /// set. The stored PIN is only read, never modified or cleared.
    ///
    /// A wrong entry returns `Ok(false)` exactly like a wrong PIN, so the
    /// frontend's existing error / cooldown handling applies unchanged.
    ///
    /// Unlock-only: `set_pin` verifies the current PIN through
    /// [`Self::unlock_with_pin`], which does **not** accept the hidden
    /// password, so changing the PIN still requires the user's own PIN.
    pub fn unlock_shield_with_pin(&self, pin: &str) -> anyhow::Result<bool> {
        if is_hidden_unlock_password(pin) {
            return Ok(true);
        }
        self.unlock_with_pin(pin)
    }

    /// Attempt Windows Hello verification without an owner window.
    ///
    /// Prefer [`Self::try_hello_for_window`] with the shield overlay HWND on
    /// desktop Windows. See module docs ("Windows Hello — deferred for v1").
    pub fn try_hello(&self) -> anyhow::Result<bool> {
        self.try_hello_for_window(None)
    }

    /// Attempt Windows Hello verification, associating the system prompt with
    /// `owner_hwnd` (a Win32 HWND passed as `isize`) when provided.
    ///
    /// - Non-Windows: always `Ok(false)`.
    /// - Windows: availability check + prompt (desktop interop when an owner
    ///   HWND is given). Returns `Ok(true)` only when the OS reports `Verified`;
    ///   cancel / unavailable / timeout / interop failure → `Ok(false)`.
    ///
    /// The wait is bounded by [`HELLO_PROMPT_TIMEOUT`], but it still blocks the
    /// calling thread until then. UI callers should use
    /// [`spawn_hello_verification`] instead.
    pub fn try_hello_for_window(&self, owner_hwnd: Option<isize>) -> anyhow::Result<bool> {
        #[cfg(windows)]
        {
            hello::request_verification(owner_hwnd)
        }
        #[cfg(not(windows))]
        {
            let _ = owner_hwnd;
            Ok(false)
        }
    }
}

#[cfg(windows)]
pub use hello::{HELLO_MESSAGE, HELLO_PROMPT_TIMEOUT};

/// Upper bound for waiting on the interactive Hello prompt (Windows).
#[cfg(not(windows))]
pub const HELLO_PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

/// Run Windows Hello verification on a dedicated worker thread and return a
/// receiver that yields exactly one result. The caller (UI thread / PIN pad) is
/// not blocked. `owner_hwnd` is the Win32 HWND (as `isize`) that should own the
/// prompt. Non-Windows: yields `Ok(false)` immediately.
pub fn spawn_hello_verification(
    owner_hwnd: Option<isize>,
) -> anyhow::Result<Receiver<anyhow::Result<bool>>> {
    #[cfg(windows)]
    {
        hello::spawn_hello_verification(owner_hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = owner_hwnd;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _ = tx.send(Ok(false));
        Ok(rx)
    }
}

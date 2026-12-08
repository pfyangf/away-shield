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
//! # Windows Hello
//!
//! On Windows, `try_hello` calls
//! `UserConsentVerifier::CheckAvailabilityAsync` then
//! `RequestVerificationAsync` (via the `windows` crate). On non-Windows it
//! returns `Ok(false)`. The path is compiled for Windows targets but has **not**
//! been exercised on a real Windows Hello device in this environment — treat it
//! as a real entry point that still needs machine verification (see README).

mod hash;

#[cfg(windows)]
mod hello;
#[cfg(windows)]
mod windows_store;

use std::sync::Mutex;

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

    /// Attempt Windows Hello verification.
    ///
    /// - Non-Windows: always `Ok(false)`.
    /// - Windows: calls `UserConsentVerifier` (availability check + prompt).
    ///   Returns `Ok(true)` only when the OS reports `Verified`.
    pub fn try_hello(&self) -> anyhow::Result<bool> {
        #[cfg(windows)]
        {
            hello::request_verification()
        }
        #[cfg(not(windows))]
        {
            Ok(false)
        }
    }
}

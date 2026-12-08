//! Windows Hello via `UserConsentVerifier`.
//!
//! This module is compiled only on Windows. It is a real API entry point, not a
//! permanent no-op: it checks availability and, when Available, shows the system
//! consent prompt. It still needs verification on a machine with Hello enrolled.

use anyhow::{anyhow, Context};
use windows::core::HSTRING;
use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};

/// Message shown in the Windows Hello / consent prompt.
pub const HELLO_MESSAGE: &str = "Unlock Away Shield";

pub fn request_verification() -> anyhow::Result<bool> {
    // windows 0.62: block with `join()` (formerly `.get()` on older crates).
    let availability = UserConsentVerifier::CheckAvailabilityAsync()
        .context("UserConsentVerifier::CheckAvailabilityAsync")?
        .join()
        .context("await CheckAvailabilityAsync")?;

    if availability != UserConsentVerifierAvailability::Available {
        return Ok(false);
    }

    let result = UserConsentVerifier::RequestVerificationAsync(&HSTRING::from(HELLO_MESSAGE))
        .context("UserConsentVerifier::RequestVerificationAsync")?
        .join()
        .context("await RequestVerificationAsync")?;

    match result {
        UserConsentVerificationResult::Verified => Ok(true),
        UserConsentVerificationResult::Canceled
        | UserConsentVerificationResult::DeviceBusy
        | UserConsentVerificationResult::DeviceNotPresent
        | UserConsentVerificationResult::DisabledByPolicy
        | UserConsentVerificationResult::NotConfiguredForUser
        | UserConsentVerificationResult::RetriesExhausted => Ok(false),
        other => Err(anyhow!(
            "unexpected UserConsentVerificationResult: {:?}",
            other
        )),
    }
}

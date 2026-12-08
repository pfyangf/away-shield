//! Windows Hello via `UserConsentVerifier`.
//!
//! Compiled only on Windows. **Deferred for v1** (see README "Unlock" and the
//! linked tracking issue): the call path is best-effort and has not been run on
//! a real Windows Hello device. PIN is the v1 unlock path.
//!
//! # Desktop prompt ownership
//!
//! The static `UserConsentVerifier::RequestVerificationAsync` is the UWP API.
//! Desktop (Win32) apps should use
//! `IUserConsentVerifierInterop::RequestVerificationForWindowAsync(hwnd, message)`
//! (Windows 11 build 22000+) so the system prompt is owned by an app window.
//! When the caller passes a valid owner HWND (e.g. the shield overlay from
//! `WebviewWindow::hwnd()`), this module uses the interop. If the interop is
//! unavailable or fails, it returns `Ok(false)` (fall back to PIN) instead of
//! launching an unowned prompt that could open behind a topmost overlay.
//! Without an owner HWND it uses the static UWP-style API as best-effort.
//!
//! # Threading
//!
//! No unbounded `.join()`: the async operation is awaited through its
//! completion handler plus `recv_timeout`. On timeout the operation is
//! cancelled and the result is `Ok(false)`. Callers on the UI thread should
//! still prefer [`spawn_hello_verification`], which runs everything on a
//! dedicated worker thread and returns a receiver.

use anyhow::{anyhow, Context};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::core::{factory, HSTRING};
use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows_future::IAsyncOperation;

/// Message shown in the Windows Hello / consent prompt.
pub const HELLO_MESSAGE: &str = "Unlock Away Shield";

/// Upper bound for waiting on the interactive Hello prompt.
pub const HELLO_PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

/// Upper bound for the (non-interactive) availability check.
const HELLO_AVAILABILITY_TIMEOUT: Duration = Duration::from_secs(10);

enum WaitOutcome<T> {
    Done(T),
    TimedOut,
}

/// Wait for a WinRT async operation without an unbounded blocking join.
/// Uses the completion handler + `recv_timeout`; cancels the operation on timeout.
fn wait_bounded<T>(op: &IAsyncOperation<T>, timeout: Duration) -> anyhow::Result<WaitOutcome<T>>
where
    T: windows::core::RuntimeType + Send + 'static,
{
    let (tx, rx) = mpsc::sync_channel::<windows::core::Result<T>>(1);
    op.when(move |result| {
        // Receiver may already be gone after a timeout; ignore send failure.
        let _ = tx.send(result);
    })
    .context("register WinRT completion handler")?;

    match rx.recv_timeout(timeout) {
        Ok(Ok(value)) => Ok(WaitOutcome::Done(value)),
        Ok(Err(err)) => Err(anyhow::Error::new(err).context("WinRT async operation failed")),
        Err(RecvTimeoutError::Timeout) => {
            let _ = op.Cancel();
            Ok(WaitOutcome::TimedOut)
        }
        Err(RecvTimeoutError::Disconnected) => {
            Err(anyhow!("WinRT completion channel disconnected"))
        }
    }
}

fn map_verification(result: UserConsentVerificationResult) -> anyhow::Result<bool> {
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

fn owner_hwnd_if_valid(owner_hwnd: Option<isize>) -> Option<HWND> {
    let raw = owner_hwnd?;
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // SAFETY: IsWindow only inspects the handle value.
    if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        Some(hwnd)
    } else {
        None
    }
}

/// Start the verification prompt owned by `hwnd` via the desktop interop.
fn start_interop_for_window(
    hwnd: HWND,
) -> windows::core::Result<IAsyncOperation<UserConsentVerificationResult>> {
    let interop: IUserConsentVerifierInterop =
        factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
    // SAFETY: `hwnd` was checked with IsWindow by the caller.
    unsafe { interop.RequestVerificationForWindowAsync(hwnd, &HSTRING::from(HELLO_MESSAGE)) }
}

fn hello_available() -> anyhow::Result<bool> {
    let op = UserConsentVerifier::CheckAvailabilityAsync()
        .context("UserConsentVerifier::CheckAvailabilityAsync")?;
    match wait_bounded(&op, HELLO_AVAILABILITY_TIMEOUT).context("await CheckAvailabilityAsync")? {
        WaitOutcome::Done(a) => Ok(a == UserConsentVerifierAvailability::Available),
        WaitOutcome::TimedOut => Ok(false),
    }
}

/// Request Hello verification. `owner_hwnd` is a Win32 HWND passed as `isize`
/// (so it can cross threads). See module docs for the interop / fallback rules.
pub fn request_verification(owner_hwnd: Option<isize>) -> anyhow::Result<bool> {
    if !hello_available()? {
        return Ok(false);
    }

    let op: IAsyncOperation<UserConsentVerificationResult> = match owner_hwnd {
        Some(_) => {
            let Some(hwnd) = owner_hwnd_if_valid(owner_hwnd) else {
                // Caller asked for an owned prompt but the handle is invalid:
                // do not launch an unowned prompt. Fall back to PIN.
                return Ok(false);
            };
            match start_interop_for_window(hwnd) {
                Ok(op) => op,
                // Interop missing (E_NOINTERFACE / pre-22000) or failed: careful
                // fallback = PIN, not the unowned UWP prompt.
                Err(_) => return Ok(false),
            }
        }
        None => UserConsentVerifier::RequestVerificationAsync(&HSTRING::from(HELLO_MESSAGE))
            .context("UserConsentVerifier::RequestVerificationAsync")?,
    };

    match wait_bounded(&op, HELLO_PROMPT_TIMEOUT).context("await Hello verification")? {
        WaitOutcome::Done(result) => map_verification(result),
        WaitOutcome::TimedOut => Ok(false),
    }
}

/// Run [`request_verification`] on a dedicated worker thread so the caller
/// (e.g. the Tauri UI thread / PIN pad) is never blocked. The returned receiver
/// yields exactly one result; the wait inside the worker is bounded by
/// [`HELLO_PROMPT_TIMEOUT`].
pub fn spawn_hello_verification(
    owner_hwnd: Option<isize>,
) -> anyhow::Result<Receiver<anyhow::Result<bool>>> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("away-shield-hello".into())
        .spawn(move || {
            let _ = tx.send(request_verification(owner_hwnd));
        })
        .context("failed to spawn Hello worker thread")?;
    Ok(rx)
}

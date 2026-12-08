//! Persist the Argon2id PIN hash in Windows Credential Manager.
//!
//! Generic credentials are encrypted by the OS with the user's logon secret
//! (DPAPI). We store only the PHC hash string — never the raw PIN.

use crate::unlock::{hash_pin, verify_pin_hash, PinStore};
use anyhow::{anyhow, Context};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

/// Target name shown in Credential Manager for the Away Shield PIN hash.
pub const CREDENTIAL_TARGET: &str = "AwayShield/AppPin";

/// Username field (required by CredWrite; not used for auth).
const CREDENTIAL_USER: &str = "AwayShield";

/// HRESULT_FROM_WIN32(ERROR_NOT_FOUND) — credential missing.
const HRESULT_ERROR_NOT_FOUND: i32 = 0x8007_0490u32 as i32;

#[derive(Debug, Default)]
pub struct WindowsCredentialPinStore;

impl WindowsCredentialPinStore {
    pub fn new() -> Self {
        Self
    }
}

impl PinStore for WindowsCredentialPinStore {
    fn set_pin(&mut self, pin: &str) -> anyhow::Result<()> {
        let encoded = hash_pin(pin)?;
        write_credential(CREDENTIAL_TARGET, encoded.as_bytes())
            .context("CredWrite for Away Shield PIN")?;
        Ok(())
    }

    fn verify_pin(&self, pin: &str) -> anyhow::Result<bool> {
        match read_credential(CREDENTIAL_TARGET)? {
            Some(bytes) => {
                let encoded = String::from_utf8(bytes).context("PIN hash is not valid UTF-8")?;
                verify_pin_hash(pin, &encoded)
            }
            None => Ok(false),
        }
    }

    fn has_pin(&self) -> anyhow::Result<bool> {
        Ok(read_credential(CREDENTIAL_TARGET)?.is_some())
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn write_credential(target: &str, blob: &[u8]) -> anyhow::Result<()> {
    let mut target_w = to_wide_null(target);
    let mut user_w = to_wide_null(CREDENTIAL_USER);
    let mut blob_owned = blob.to_vec();

    let cred = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        Comment: PWSTR::null(),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: u32::try_from(blob_owned.len())
            .map_err(|_| anyhow!("PIN hash too large for Credential Manager"))?,
        CredentialBlob: blob_owned.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: PWSTR::null(),
        UserName: PWSTR(user_w.as_mut_ptr()),
    };

    // SAFETY: pointers stay alive for the duration of CredWriteW; blob/target/user
    // buffers are owned locals.
    unsafe { CredWriteW(&cred, 0) }.context("CredWriteW failed")?;
    Ok(())
}

fn read_credential(target: &str) -> anyhow::Result<Option<Vec<u8>>> {
    let target_w = to_wide_null(target);
    let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();

    // SAFETY: CredReadW allocates; we free with CredFree. Target is NUL-terminated.
    let read = unsafe {
        CredReadW(
            PCWSTR(target_w.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &mut cred_ptr,
        )
    };

    if let Err(err) = read {
        if err.code().0 == HRESULT_ERROR_NOT_FOUND {
            return Ok(None);
        }
        return Err(anyhow!("CredReadW failed: {err}"));
    }

    if cred_ptr.is_null() {
        return Ok(None);
    }

    // SAFETY: CredReadW gave a valid CREDENTIALW; free before return.
    let bytes = unsafe {
        let cred = &*cred_ptr;
        let slice = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
                .to_vec()
        };
        CredFree(cred_ptr as *const _);
        slice
    };
    Ok(Some(bytes))
}

/// Best-effort delete (e.g. settings "clear PIN"). Not used by verify path.
/// Deleting a PIN that was never set succeeds (missing credential is not an error).
#[allow(dead_code)]
pub fn delete_pin_credential() -> anyhow::Result<()> {
    let target_w = to_wide_null(CREDENTIAL_TARGET);
    match unsafe { CredDeleteW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(err) if err.code().0 == HRESULT_ERROR_NOT_FOUND => Ok(()),
        Err(err) => Err(anyhow!("CredDeleteW failed: {err}")),
    }
}

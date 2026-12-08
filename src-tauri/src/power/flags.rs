//! Pure computation of `EXECUTION_STATE` flags (platform-independent so it can be
//! unit-tested on Linux). Values match `Win32::System::Power`.

/// `ES_SYSTEM_REQUIRED` — reset the system idle timer (no sleep).
pub const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
/// `ES_DISPLAY_REQUIRED` — reset the display idle timer (display stays on).
pub const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
/// `ES_CONTINUOUS` — the state persists until the next `ES_CONTINUOUS` call.
pub const ES_CONTINUOUS: u32 = 0x8000_0000;

/// Flags for `SetThreadExecutionState` for the given policy.
///
/// - keep awake off → `ES_CONTINUOUS` only (releases previous requirements)
/// - keep awake on → `ES_CONTINUOUS | ES_SYSTEM_REQUIRED`
/// - plus display on → `… | ES_DISPLAY_REQUIRED`
pub fn execution_state_flags(keep_awake: bool, display_on: bool) -> u32 {
    let mut flags = ES_CONTINUOUS;
    if keep_awake {
        flags |= ES_SYSTEM_REQUIRED;
        if display_on {
            flags |= ES_DISPLAY_REQUIRED;
        }
    }
    flags
}

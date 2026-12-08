//! Platform-independent decision logic for the best-effort idle-input nudge.
//!
//! Kept free of Win32 types so it can be unit-tested on Linux; the Windows
//! worker (`windows_backend.rs`) consults [`idle_nudge_plan`] on every refresh.

use std::time::Duration;

use super::IDLE_NUDGE_AFTER;

/// Relative mouse deltas injected by one nudge: one pixel right, then one pixel
/// left. Each event is non-zero (Windows filters out relative `MOUSEEVENTF_MOVE`
/// events with `dx = dy = 0`, so a zero-delta move would not count as input),
/// and the pair nets to no pointer movement.
pub const IDLE_NUDGE_DELTAS: [(i32, i32); 2] = [(1, 0), (-1, 0)];

/// What the worker should do about the idle-input nudge on a refresh tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleNudgePlan {
    /// Inject [`IDLE_NUDGE_DELTAS`].
    Nudge,
    /// Do nothing this tick.
    Skip,
}

/// Decide whether to send the idle-input nudge.
///
/// Nudge when keep-awake is active and there has been no input for at least
/// [`IDLE_NUDGE_AFTER`]. `display_on` is accepted so callers can pass the
/// full policy, but it deliberately does **not** affect the decision: idle
/// auto-lock must be mitigated while keep-awake is on even when the display is
/// allowed to turn off. `display_on` still controls `ES_DISPLAY_REQUIRED`
/// separately (see [`super::execution_state_flags`]).
pub fn idle_nudge_plan(
    keep_awake: bool,
    display_on: bool,
    idle_for: Option<Duration>,
) -> IdleNudgePlan {
    let _ = display_on;
    if keep_awake && idle_for.is_some_and(|idle| idle >= IDLE_NUDGE_AFTER) {
        IdleNudgePlan::Nudge
    } else {
        IdleNudgePlan::Skip
    }
}

//! Focus-reclaim policy for the locked shield (issue #2).
//!
//! While the shield is locked, keyboard/mouse input only stays inside the
//! overlays while one of our overlay windows is the foreground window. If
//! another window takes the foreground (alt-tab, a notification, an app
//! activating itself, a click on a secondary-monitor sink), keystrokes can
//! reach the app underneath. The mitigation here is the small one from the
//! issue: when an overlay reports losing focus while locked, ask the primary
//! shield (`shield-primary`) to take focus back.
//!
//! The decision ([`focus_reclaim_action`]) is platform-independent so it can be
//! unit-tested on Linux. The wiring lives in `lib.rs` (`on_window_event`).
//! Whether the OS actually hands focus back is a Windows manual-QA item.

use super::{is_overlay_label, PRIMARY_LABEL};

/// What to do after a window reports a focus change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusReclaimAction {
    /// Do nothing.
    None,
    /// Bring the primary shield overlay back to focus.
    RefocusPrimary,
}

/// Decide whether a focus change should reclaim the primary shield.
///
/// - `locked`: current `AppState.locked` value.
/// - `label`: label of the window that reported the focus change.
/// - `focused`: `true` for gained focus, `false` for lost focus
///   (`WindowEvent::Focused(focused)`).
///
/// Rules:
/// - Unlocked → never reclaim (do not steal focus from the user).
/// - Focus gained → nothing to do.
/// - Locked + an overlay (`shield-primary` or `shield-sink-*`) lost focus →
///   refocus the primary shield. Sink focus loss is included because focus can
///   move primary → sink → external app; the sink's blur is then the only
///   signal left.
/// - Locked + a non-overlay window (e.g. `main`) lost focus → ignore.
pub fn focus_reclaim_action(locked: bool, label: &str, focused: bool) -> FocusReclaimAction {
    if locked && !focused && is_overlay_label(label) {
        FocusReclaimAction::RefocusPrimary
    } else {
        FocusReclaimAction::None
    }
}

/// Label of the window that should be re-focused for a given action.
pub fn reclaim_target(action: FocusReclaimAction) -> Option<&'static str> {
    match action {
        FocusReclaimAction::RefocusPrimary => Some(PRIMARY_LABEL),
        FocusReclaimAction::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shield::{sink_label, MAIN_LABEL};

    #[test]
    fn locked_primary_focus_lost_requests_primary_refocus() {
        let action = focus_reclaim_action(true, PRIMARY_LABEL, false);
        assert_eq!(action, FocusReclaimAction::RefocusPrimary);
        assert_eq!(reclaim_target(action), Some("shield-primary"));
    }

    #[test]
    fn locked_secondary_sink_focus_lost_requests_primary_refocus() {
        let action = focus_reclaim_action(true, &sink_label(0), false);
        assert_eq!(action, FocusReclaimAction::RefocusPrimary);
        assert_eq!(reclaim_target(action), Some(PRIMARY_LABEL));
    }

    #[test]
    fn unlocked_overlay_focus_lost_does_not_reclaim() {
        let action = focus_reclaim_action(false, PRIMARY_LABEL, false);
        assert_eq!(action, FocusReclaimAction::None);
        assert_eq!(reclaim_target(action), None);
        assert_eq!(
            focus_reclaim_action(false, &sink_label(1), false),
            FocusReclaimAction::None
        );
    }

    #[test]
    fn focus_gained_never_reclaims() {
        assert_eq!(
            focus_reclaim_action(true, PRIMARY_LABEL, true),
            FocusReclaimAction::None
        );
        assert_eq!(
            focus_reclaim_action(false, PRIMARY_LABEL, true),
            FocusReclaimAction::None
        );
    }

    #[test]
    fn locked_non_overlay_focus_lost_does_not_reclaim() {
        assert_eq!(
            focus_reclaim_action(true, MAIN_LABEL, false),
            FocusReclaimAction::None
        );
        assert_eq!(
            focus_reclaim_action(true, "settings", false),
            FocusReclaimAction::None
        );
    }
}

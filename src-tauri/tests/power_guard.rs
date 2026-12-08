use std::sync::{Arc, Mutex};

use away_shield_lib::power::{
    execution_state_flags, NopPowerBackend, PowerBackend, PowerGuard, ES_CONTINUOUS,
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

#[derive(Default)]
struct RecordingBackend {
    last: Option<(bool, bool)>,
    cleared: bool,
    calls: Vec<&'static str>,
}

impl PowerBackend for RecordingBackend {
    fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()> {
        self.last = Some((keep_awake, display_on));
        self.cleared = false;
        self.calls.push("apply");
        Ok(())
    }

    fn clear(&mut self) -> anyhow::Result<()> {
        self.cleared = true;
        self.calls.push("clear");
        Ok(())
    }
}

#[test]
fn apply_keep_awake_default_does_not_force_display() {
    let mut fake = RecordingBackend::default();
    let mut guard = PowerGuard::new(fake);
    guard.set(true, false).unwrap();
    assert_eq!(guard.backend().last, Some((true, false)));
    guard.clear().unwrap();
    assert!(guard.backend().cleared);
}

#[test]
fn set_display_on_is_forwarded_to_backend() {
    let mut guard = PowerGuard::new(RecordingBackend::default());
    guard.set(true, true).unwrap();
    assert_eq!(guard.backend().last, Some((true, true)));
    assert!(guard.is_active());
}

#[test]
fn set_keep_awake_off_clears_backend() {
    let mut guard = PowerGuard::new(RecordingBackend::default());
    guard.set(true, true).unwrap();
    guard.set(false, false).unwrap();
    assert_eq!(guard.backend().calls, vec!["apply", "clear"]);
    assert!(guard.backend().cleared);
    assert!(!guard.is_active());
}

#[test]
fn clear_when_inactive_does_not_touch_backend() {
    let mut guard = PowerGuard::new(RecordingBackend::default());
    guard.clear().unwrap();
    assert!(guard.backend().calls.is_empty());
}

/// Backend that shares its call log so it can be inspected after the guard drops.
#[derive(Clone, Default)]
struct SharedLogBackend(Arc<Mutex<Vec<&'static str>>>);

impl PowerBackend for SharedLogBackend {
    fn apply(&mut self, _keep_awake: bool, _display_on: bool) -> anyhow::Result<()> {
        self.0.lock().unwrap().push("apply");
        Ok(())
    }

    fn clear(&mut self) -> anyhow::Result<()> {
        self.0.lock().unwrap().push("clear");
        Ok(())
    }
}

#[test]
fn dropping_active_guard_clears_backend() {
    let backend = SharedLogBackend::default();
    let log = backend.0.clone();
    {
        let mut guard = PowerGuard::new(backend.clone());
        guard.set(true, false).unwrap();
    }
    assert_eq!(*log.lock().unwrap(), vec!["apply", "clear"]);
}

#[test]
fn dropping_inactive_guard_does_not_clear_backend() {
    let backend = SharedLogBackend::default();
    let log = backend.0.clone();
    {
        let mut guard = PowerGuard::new(backend.clone());
        guard.set(true, false).unwrap();
        guard.clear().unwrap();
    }
    assert_eq!(*log.lock().unwrap(), vec!["apply", "clear"]);
}

#[test]
fn nop_backend_is_ok_on_any_os() {
    let mut guard = PowerGuard::new(NopPowerBackend);
    guard.set(true, false).unwrap();
    assert!(guard.is_active());
    guard.clear().unwrap();
    assert!(!guard.is_active());
}

#[test]
fn execution_state_flags_match_policy() {
    assert_eq!(execution_state_flags(false, false), ES_CONTINUOUS);
    assert_eq!(execution_state_flags(false, true), ES_CONTINUOUS);
    assert_eq!(
        execution_state_flags(true, false),
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    );
    assert_eq!(
        execution_state_flags(true, true),
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    );
    // Win32 values (winbase.h).
    assert_eq!(ES_SYSTEM_REQUIRED, 0x0000_0001);
    assert_eq!(ES_DISPLAY_REQUIRED, 0x0000_0002);
    assert_eq!(ES_CONTINUOUS, 0x8000_0000);
}

#[test]
fn idle_nudge_requested_while_keep_awake_with_display_off() {
    use away_shield_lib::power::{
        idle_nudge_plan, IdleNudgePlan, IDLE_NUDGE_AFTER, IDLE_NUDGE_DELTAS,
    };
    use std::time::Duration;

    // Default policy: keep-awake ON, display-on OFF, idle >= 60 s → nudge.
    assert_eq!(
        idle_nudge_plan(true, false, Some(IDLE_NUDGE_AFTER)),
        IdleNudgePlan::Nudge
    );
    assert_eq!(
        idle_nudge_plan(true, false, Some(Duration::from_secs(600))),
        IdleNudgePlan::Nudge
    );
    // display_on does not change the decision.
    assert_eq!(
        idle_nudge_plan(true, true, Some(IDLE_NUDGE_AFTER)),
        IdleNudgePlan::Nudge
    );
    // Recent input, unknown idle time, or keep-awake off → no nudge.
    assert_eq!(
        idle_nudge_plan(
            true,
            false,
            Some(IDLE_NUDGE_AFTER - Duration::from_millis(1))
        ),
        IdleNudgePlan::Skip
    );
    assert_eq!(idle_nudge_plan(true, false, None), IdleNudgePlan::Skip);
    assert_eq!(
        idle_nudge_plan(false, false, Some(Duration::from_secs(600))),
        IdleNudgePlan::Skip
    );

    // Deltas are non-zero (Windows drops zero-delta relative moves) and cancel out.
    assert!(IDLE_NUDGE_DELTAS.iter().all(|&(dx, dy)| dx != 0 || dy != 0));
    let (sx, sy) = IDLE_NUDGE_DELTAS
        .iter()
        .fold((0, 0), |(x, y), (dx, dy)| (x + dx, y + dy));
    assert_eq!((sx, sy), (0, 0));
}

use super::clawd_probe::ClawdProbe;
use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Clawd on Desk adapter (preferred source). Delegates to the read-only [`ClawdProbe`].
pub struct ClawdSource;

impl StatusSource for ClawdSource {
    fn name(&self) -> &str {
        "clawd"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        ClawdProbe::from_env().poll()
    }
}

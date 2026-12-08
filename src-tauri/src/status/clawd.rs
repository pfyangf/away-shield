use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Clawd on Desk adapter (preferred source).
pub struct ClawdSource;

impl StatusSource for ClawdSource {
    fn name(&self) -> &str {
        "clawd"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        // TODO probe (Task 3): discover Clawd's local read-only surface and map its JSON.
        Ok(vec![])
    }
}

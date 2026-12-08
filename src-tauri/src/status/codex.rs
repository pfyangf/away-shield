use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Codex fallback adapter.
pub struct CodexSource;

impl StatusSource for CodexSource {
    fn name(&self) -> &str {
        "codex"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        // TODO probe (Task 4): read local Codex session state on Windows/WSL.
        Ok(vec![])
    }
}

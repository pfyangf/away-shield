use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Claude Code fallback adapter.
pub struct ClaudeCodeSource;

impl StatusSource for ClaudeCodeSource {
    fn name(&self) -> &str {
        "claude_code"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        // TODO probe (Task 4): read local Claude Code session/hook state on Windows/WSL.
        Ok(vec![])
    }
}

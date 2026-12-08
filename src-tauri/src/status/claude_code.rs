//! Claude Code fallback adapter (read-only, local files only, never network).
//!
//! **Format — Away Shield normalized fallback file.** No stable on-disk Claude Code live
//! session dump was found on the probed machine (2026-12-08: `~/.claude` has settings and
//! skills but no `sessions/`; `~/.claude.json` is not a session-list snapshot). So this
//! adapter reads a JSON file in the same `sessions[]` shape as the Clawd status snapshot
//! (`tests/fixtures/clawd_status_sample.json`; sample:
//! `tests/fixtures/claude_hook_sample.json`):
//!
//! ```json
//! { "sessions": [ { "id": "...", "agent": "claude-code", "title": "...",
//!                   "status": "running | waiting_permission | completed | ...",
//!                   "approval": "Bash", "startedAt": 1700000000000 } ] }
//! ```
//!
//! A tiny optional writer (e.g. a Claude Code hook script) can produce this file later.
//!
//! **Location:** the env var `AWAY_SHIELD_CLAUDE_STATUS_FILE`. Unset/empty, missing,
//! unreadable, invalid JSON or missing `sessions` array → `Err` (the hub then continues
//! with the other fallbacks or reports `none`). `sessions: []` → `Ok(vec![])`.

use super::fallback_file::read_normalized_fallback_file;
use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Env var pointing at the normalized Claude Code fallback status file.
pub const CLAUDE_STATUS_FILE_ENV: &str = "AWAY_SHIELD_CLAUDE_STATUS_FILE";

/// Claude Code fallback adapter.
pub struct ClaudeCodeSource;

impl StatusSource for ClaudeCodeSource {
    fn name(&self) -> &str {
        "claude_code"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        read_normalized_fallback_file(CLAUDE_STATUS_FILE_ENV)
    }
}

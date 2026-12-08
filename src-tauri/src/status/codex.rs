//! Codex fallback adapter (read-only, local files only, never network).
//!
//! **Format — Away Shield normalized fallback file.** No stable on-disk Codex live session
//! dump was found on the probed machine (2026-12-08: `~/.codex` has hooks and config but no
//! `sessions/` or `history.jsonl`). So this adapter reads a JSON file in the same
//! `sessions[]` shape as the Clawd status snapshot
//! (`tests/fixtures/clawd_status_sample.json`; sample:
//! `tests/fixtures/codex_session_sample.json`):
//!
//! ```json
//! { "sessions": [ { "id": "...", "agent": "codex", "title": "...",
//!                   "status": "running | waiting_approval | completed | ...",
//!                   "approval": "exec_command", "startedAt": 1700000000000 } ] }
//! ```
//!
//! A tiny optional writer (e.g. a Codex hook script) can produce this file later.
//!
//! **Location:** the env var `AWAY_SHIELD_CODEX_STATUS_FILE`. Unset/empty, missing,
//! unreadable, invalid JSON or missing `sessions` array → `Err` (the hub then continues
//! with the other fallbacks or reports `none`). `sessions: []` → `Ok(vec![])`.

use super::fallback_file::read_normalized_fallback_file;
use super::StatusSource;
use crate::domain::session::SessionSummary;

/// Env var pointing at the normalized Codex fallback status file.
pub const CODEX_STATUS_FILE_ENV: &str = "AWAY_SHIELD_CODEX_STATUS_FILE";

/// Codex fallback adapter.
pub struct CodexSource;

impl StatusSource for CodexSource {
    fn name(&self) -> &str {
        "codex"
    }

    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        read_normalized_fallback_file(CODEX_STATUS_FILE_ENV)
    }
}

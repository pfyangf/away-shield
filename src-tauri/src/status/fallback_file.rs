//! Away Shield **normalized fallback file** reader (read-only, local files only).
//!
//! Shared by the Claude Code and Codex fallback adapters. The file is a JSON object with a
//! `sessions[]` array in the same shape as the Clawd status snapshot
//! (`tests/fixtures/clawd_status_sample.json`): each entry may carry
//! `id`, `agent`, `title`, `status`, `approval`, `startedAt` (unknown fields ignored).
//! Mapping into [`SessionSummary`] is delegated to [`sessions_from_clawd_json`] so Clawd
//! and the fallbacks stay consistent.

use std::path::Path;

use anyhow::Context;
use serde_json::Value;

use super::clawd_probe::sessions_from_clawd_json;
use crate::domain::session::SessionSummary;

/// Reads the normalized fallback file named by `env_name`.
///
/// `Err` when the env var is unset/empty, the file cannot be read, the JSON is invalid, or
/// there is no `sessions` array. An empty `sessions: []` is `Ok(vec![])`.
pub(crate) fn read_normalized_fallback_file(env_name: &str) -> anyhow::Result<Vec<SessionSummary>> {
    let path = std::env::var_os(env_name)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("{env_name} is not set"))?;
    let path = Path::new(&path);
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read {env_name}={}", path.display()))?;
    let v: Value = serde_json::from_str(&text)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    sessions_from_clawd_json(&v)
}

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use away_shield_lib::domain::session::{SessionState, SessionSummary};
use away_shield_lib::status::{ClaudeCodeSource, CodexSource, StatusSource};

const CLAUDE_ENV: &str = "AWAY_SHIELD_CLAUDE_STATUS_FILE";
const CODEX_ENV: &str = "AWAY_SHIELD_CODEX_STATUS_FILE";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn claude_fixture() -> PathBuf {
    fixture("claude_hook_sample.json")
}

fn codex_fixture() -> PathBuf {
    fixture("codex_session_sample.json")
}

// Env vars are process-wide shared state; serialize env-touching tests.
static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl EnvGuard {
    fn new() -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let keys = [CLAUDE_ENV, CODEX_ENV];
        let saved = keys.iter().map(|k| (*k, std::env::var_os(k))).collect();
        Self { _lock: lock, saved }
    }
    fn set(&self, key: &str, value: impl AsRef<std::ffi::OsStr>) {
        std::env::set_var(key, value);
    }
    fn unset(&self, key: &str) {
        std::env::remove_var(key);
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

fn session(
    id: &str,
    tool: &str,
    title: &str,
    state: SessionState,
    started: i64,
    approval: Option<&str>,
) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        tool: tool.into(),
        title: Some(title.into()),
        state,
        started_at_ms: Some(started),
        approval_kind: approval.map(str::to_string),
    }
}

fn expected_claude() -> Vec<SessionSummary> {
    vec![
        session(
            "claude-1",
            "Claude Code",
            "add power controller",
            SessionState::Running,
            1700000001000,
            None,
        ),
        session(
            "claude-2",
            "Claude Code",
            "fix wake controller",
            SessionState::WaitingApproval,
            1700000002000,
            Some("Bash"),
        ),
        session(
            "claude-3",
            "Claude Code",
            "write docs",
            SessionState::Completed,
            1700000000000,
            None,
        ),
    ]
}

fn expected_codex() -> Vec<SessionSummary> {
    vec![
        session(
            "codex-1",
            "Codex",
            "refactor parser",
            SessionState::Running,
            1700000003000,
            None,
        ),
        session(
            "codex-2",
            "Codex",
            "apply migration",
            SessionState::WaitingApproval,
            1700000004000,
            Some("exec_command"),
        ),
        session(
            "codex-3",
            "Codex",
            "bump version",
            SessionState::Completed,
            1700000005000,
            None,
        ),
    ]
}

fn temp_file(tag: &str, contents: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "away-shield-fallback-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("status.json");
    std::fs::write(&path, contents).unwrap();
    path
}

#[test]
fn source_names() {
    assert_eq!(ClaudeCodeSource.name(), "claude_code");
    assert_eq!(CodexSource.name(), "codex");
}

// ---------- Claude Code ----------

#[test]
fn claude_fixture_maps_running_waiting_completed() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, claude_fixture());
    let sessions = ClaudeCodeSource.poll().unwrap();
    assert_eq!(sessions, expected_claude());
}

#[test]
fn claude_env_unset_is_error() {
    let env = EnvGuard::new();
    env.unset(CLAUDE_ENV);
    assert!(ClaudeCodeSource.poll().is_err());
}

#[test]
fn claude_env_empty_is_error() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, "");
    assert!(ClaudeCodeSource.poll().is_err());
}

#[test]
fn claude_missing_file_is_error() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, fixture("does_not_exist.json"));
    assert!(ClaudeCodeSource.poll().is_err());
}

#[test]
fn claude_invalid_json_is_error() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, temp_file("claude-bad", "{not json"));
    assert!(ClaudeCodeSource.poll().is_err());
}

#[test]
fn claude_json_without_sessions_is_error() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, temp_file("claude-nosess", r#"{"ok": true}"#));
    assert!(ClaudeCodeSource.poll().is_err());
}

// ---------- Codex ----------

#[test]
fn codex_fixture_maps_running_waiting_completed() {
    let env = EnvGuard::new();
    env.set(CODEX_ENV, codex_fixture());
    let sessions = CodexSource.poll().unwrap();
    assert_eq!(sessions, expected_codex());
}

#[test]
fn codex_env_unset_is_error() {
    let env = EnvGuard::new();
    env.unset(CODEX_ENV);
    assert!(CodexSource.poll().is_err());
}

#[test]
fn codex_env_empty_is_error() {
    let env = EnvGuard::new();
    env.set(CODEX_ENV, "");
    assert!(CodexSource.poll().is_err());
}

#[test]
fn codex_missing_file_is_error() {
    let env = EnvGuard::new();
    env.set(CODEX_ENV, fixture("does_not_exist.json"));
    assert!(CodexSource.poll().is_err());
}

#[test]
fn codex_invalid_json_is_error() {
    let env = EnvGuard::new();
    env.set(CODEX_ENV, temp_file("codex-bad", "nope"));
    assert!(CodexSource.poll().is_err());
}

// ---------- Isolation ----------

#[test]
fn adapters_do_not_read_each_others_file() {
    let env = EnvGuard::new();
    env.set(CLAUDE_ENV, claude_fixture());
    env.unset(CODEX_ENV);
    assert!(ClaudeCodeSource.poll().is_ok());
    assert!(CodexSource.poll().is_err());

    env.unset(CLAUDE_ENV);
    env.set(CODEX_ENV, codex_fixture());
    assert!(ClaudeCodeSource.poll().is_err());
    assert!(CodexSource.poll().is_ok());
}

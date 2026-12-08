use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use away_shield_lib::domain::session::{SessionState, SessionSummary};
use away_shield_lib::status::{sessions_from_clawd_json, ClawdProbe, ClawdSource, StatusSource};
use serde_json::json;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/clawd_status_sample.json")
}

// Env vars and the process-wide HTTP mock are shared state; serialize env-touching tests.
static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl EnvGuard {
    fn new() -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let keys = ["AWAY_SHIELD_CLAWD_STATUS_FILE", "HOME", "USERPROFILE"];
        let saved = keys.iter().map(|k| (*k, std::env::var_os(k))).collect();
        Self { _lock: lock, saved }
    }
    fn set(&self, key: &str, value: impl AsRef<std::ffi::OsStr>) {
        std::env::set_var(key, value);
    }
    /// Point both home-dir candidates at `dir` (Windows uses USERPROFILE, Unix HOME).
    fn set_home(&self, dir: impl AsRef<std::path::Path>) {
        self.set("HOME", dir.as_ref());
        self.set("USERPROFILE", dir.as_ref());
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

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "away-shield-clawd-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Minimal one-shot HTTP/1.1 server on 127.0.0.1 that answers `GET /state` with `body`.
fn mock_state_server(body: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(4) {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            drop(stream);
        }
    });
    port
}

fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

// ---------- Mapper ----------

#[test]
fn fixture_waiting_permission_maps_to_waiting_approval() {
    let text = std::fs::read_to_string(fixture_path()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let sessions = sessions_from_clawd_json(&v).unwrap();
    assert_eq!(
        sessions,
        vec![SessionSummary {
            id: "1".into(),
            tool: "Claude Code".into(),
            title: Some("fix wake controller".into()),
            state: SessionState::WaitingApproval,
            started_at_ms: Some(1700000000000),
            approval_kind: Some("Bash".into()),
        }]
    );
}

#[test]
fn maps_known_statuses_and_humanizes_agents() {
    let v = json!({ "sessions": [
        { "id": "a", "agent": "codex", "status": "running" },
        { "id": "b", "agent": "claude-code", "status": "completed" },
        { "id": "c", "agent": "gemini-cli", "status": "failed" },
        { "id": "d", "agent": "Codex", "status": "idle" },
        { "id": "e", "status": "waiting_approval" },
    ]});
    let s = sessions_from_clawd_json(&v).unwrap();
    let states: Vec<_> = s.iter().map(|x| x.state.clone()).collect();
    assert_eq!(
        states,
        vec![
            SessionState::Running,
            SessionState::Completed,
            SessionState::Failed,
            SessionState::Idle,
            SessionState::WaitingApproval,
        ]
    );
    let tools: Vec<_> = s.iter().map(|x| x.tool.as_str()).collect();
    assert_eq!(
        tools,
        vec!["Codex", "Claude Code", "Gemini Cli", "Codex", "Clawd"]
    );
    assert!(s
        .iter()
        .all(|x| x.title.is_none() && x.approval_kind.is_none()));
}

#[test]
fn unknown_status_falls_back_to_idle() {
    let v = json!({ "sessions": [{ "id": "x", "agent": "codex", "status": "zzz" }] });
    assert_eq!(
        sessions_from_clawd_json(&v).unwrap()[0].state,
        SessionState::Idle
    );
}

#[test]
fn started_at_accepts_rfc3339_and_seconds() {
    let v = json!({ "sessions": [
        { "id": "a", "startedAt": "2023-11-14T22:13:20Z" },
        { "id": "b", "startedAt": "2023-11-14T22:13:20.250Z" },
        { "id": "c", "started_at_ms": 1700000000000i64 },
        { "id": "d", "startedAt": 1700000000i64 }
    ]});
    let s = sessions_from_clawd_json(&v).unwrap();
    let ts: Vec<_> = s.iter().map(|x| x.started_at_ms).collect();
    assert_eq!(
        ts,
        vec![
            Some(1700000000000),
            Some(1700000000250),
            Some(1700000000000),
            Some(1700000000000)
        ]
    );
}

#[test]
fn numeric_ids_become_strings() {
    let v = json!({ "sessions": [{ "id": 7 }] });
    assert_eq!(sessions_from_clawd_json(&v).unwrap()[0].id, "7");
}

#[test]
fn sanitizes_drive_and_home_paths_from_titles() {
    let v = json!({ "sessions": [
        { "id": "1", "title": "fix C:\\Users\\bob\\proj\\main.rs bug" },
        { "id": "2", "title": "edit /home/bob/secret/file.rs now" },
        { "id": "3", "title": "check \\\\Users\\\\bob\\\\x" },
        { "id": "4", "title": "open /Users/bob/code and D:/work/repo" },
        { "id": "5", "title": "refactor wake/sleep controller" },
        { "id": "6", "title": "/home/bob/only" }
    ]});
    let s = sessions_from_clawd_json(&v).unwrap();
    let titles: Vec<_> = s.iter().map(|x| x.title.clone()).collect();
    assert_eq!(
        titles,
        vec![
            Some("fix bug".into()),
            Some("edit now".into()),
            Some("check".into()),
            Some("open and".into()),
            Some("refactor wake/sleep controller".into()),
            None,
        ]
    );
}

#[test]
fn missing_sessions_array_in_mapper_is_error() {
    let v = json!({ "ok": true, "app": "clawd-on-desk", "port": 23333 });
    assert!(sessions_from_clawd_json(&v).is_err());
}

// ---------- Poller: file override ----------

#[test]
fn file_override_reads_fixture() {
    let env = EnvGuard::new();
    env.set("AWAY_SHIELD_CLAWD_STATUS_FILE", fixture_path());
    let sessions = ClawdProbe::from_env().poll().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].state, SessionState::WaitingApproval);
}

#[test]
fn file_override_missing_file_is_error() {
    let env = EnvGuard::new();
    env.set(
        "AWAY_SHIELD_CLAWD_STATUS_FILE",
        temp_dir("missing").join("nope.json"),
    );
    assert!(ClawdProbe::from_env().poll().is_err());
}

#[test]
fn clawd_source_uses_probe() {
    let env = EnvGuard::new();
    env.set("AWAY_SHIELD_CLAWD_STATUS_FILE", fixture_path());
    let src = ClawdSource;
    assert_eq!(src.name(), "clawd");
    let sessions = src.poll().unwrap();
    assert_eq!(sessions[0].id, "1");
}

// ---------- Poller: live runtime.json + GET /state ----------

#[test]
fn live_health_only_state_is_ok_empty() {
    let env = EnvGuard::new();
    env.unset("AWAY_SHIELD_CLAWD_STATUS_FILE");
    let port = mock_state_server(r#"{"ok":true,"app":"clawd-on-desk","port":0}"#);
    let home = temp_dir("health");
    std::fs::create_dir_all(home.join(".clawd")).unwrap();
    std::fs::write(
        home.join(".clawd").join("runtime.json"),
        format!(r#"{{"app":"clawd-on-desk","port":{port}}}"#),
    )
    .unwrap();
    env.set_home(&home);
    let sessions = ClawdProbe::from_env().poll().unwrap();
    assert!(sessions.is_empty());
}

#[test]
fn live_state_with_sessions_is_mapped() {
    let env = EnvGuard::new();
    env.unset("AWAY_SHIELD_CLAWD_STATUS_FILE");
    let port = mock_state_server(
        r#"{"ok":true,"app":"clawd-on-desk","sessions":[{"id":"9","agent":"codex","status":"running","title":"live"}]}"#,
    );
    let home = temp_dir("sessions");
    std::fs::create_dir_all(home.join(".clawd")).unwrap();
    std::fs::write(
        home.join(".clawd").join("runtime.json"),
        format!(r#"{{"app":"clawd-on-desk","port":{port}}}"#),
    )
    .unwrap();
    env.set_home(&home);
    let sessions = ClawdProbe::from_env().poll().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].tool, "Codex");
}

#[test]
fn live_connection_refused_is_error() {
    let env = EnvGuard::new();
    env.unset("AWAY_SHIELD_CLAWD_STATUS_FILE");
    let port = closed_port();
    let home = temp_dir("refused");
    std::fs::create_dir_all(home.join(".clawd")).unwrap();
    std::fs::write(
        home.join(".clawd").join("runtime.json"),
        format!(r#"{{"app":"clawd-on-desk","port":{port}}}"#),
    )
    .unwrap();
    env.set_home(&home);
    assert!(ClawdProbe::from_env().poll().is_err());
}

#[test]
fn live_runtime_missing_is_error() {
    let env = EnvGuard::new();
    env.unset("AWAY_SHIELD_CLAWD_STATUS_FILE");
    env.set_home(temp_dir("noruntime"));
    assert!(ClawdProbe::from_env().poll().is_err());
}

#[test]
fn live_runtime_wrong_app_is_error() {
    let env = EnvGuard::new();
    env.unset("AWAY_SHIELD_CLAWD_STATUS_FILE");
    let home = temp_dir("wrongapp");
    std::fs::create_dir_all(home.join(".clawd")).unwrap();
    std::fs::write(
        home.join(".clawd").join("runtime.json"),
        r#"{"app":"other","port":1}"#,
    )
    .unwrap();
    env.set_home(&home);
    assert!(ClawdProbe::from_env().poll().is_err());
}

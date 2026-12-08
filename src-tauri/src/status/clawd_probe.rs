//! Clawd on Desk discovery probe (read-only).
//!
//! Surface (Clawd on Desk runtime probed on Windows 2026-12-08): the primary read path is
//! the env override `AWAY_SHIELD_CLAWD_STATUS_FILE`, a read-only JSON snapshot in the schema
//! of `tests/fixtures/clawd_status_sample.json` (`sessions[]` with
//! id/agent/title/status/approval/startedAt). Live Clawd today only exposes
//! `~/.clawd/runtime.json` (`app: "clawd-on-desk"`, `port`) plus `GET /state`, which is
//! health-only (`{"ok":true,"app":"clawd-on-desk","port":23333}`); `GET /sessions` is 404.
//! Until Clawd exposes a read-only session-list snapshot, the live check can only tell
//! "Clawd is up" (→ `Ok(vec![])`) from "Clawd is down" (→ `Err`); tests lock Away Shield's
//! expected schema through the file override. Never POST, never invent private APIs.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{anyhow, bail, Context};
use regex::Regex;
use serde_json::Value;

use crate::domain::session::{SessionState, SessionSummary};

/// Env var pointing at a read-only Clawd status JSON snapshot (development / tests).
pub const CLAWD_STATUS_FILE_ENV: &str = "AWAY_SHIELD_CLAWD_STATUS_FILE";

const CLAWD_APP_ID: &str = "clawd-on-desk";
const HTTP_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;

/// Read-only poller for Clawd session summaries.
#[derive(Debug, Clone, Default)]
pub struct ClawdProbe {
    status_file: Option<PathBuf>,
    clawd_dir: Option<PathBuf>,
}

impl ClawdProbe {
    /// Reads configuration from the environment:
    /// `AWAY_SHIELD_CLAWD_STATUS_FILE` (snapshot override) and `%USERPROFILE%` / `$HOME`
    /// (to locate `.clawd/runtime.json` for the live health check).
    pub fn from_env() -> Self {
        let status_file = std::env::var_os(CLAWD_STATUS_FILE_ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let clawd_dir = std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()))
            .map(|base| PathBuf::from(base).join(".clawd"));
        Self {
            status_file,
            clawd_dir,
        }
    }

    /// One read-only poll. See module docs for the resolution order.
    pub fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        if let Some(path) = &self.status_file {
            let text = std::fs::read_to_string(path).with_context(|| {
                format!("cannot read {CLAWD_STATUS_FILE_ENV}={}", path.display())
            })?;
            let v: Value = serde_json::from_str(&text)
                .with_context(|| format!("invalid JSON in {}", path.display()))?;
            return sessions_from_clawd_json(&v);
        }
        self.poll_live()
    }

    fn poll_live(&self) -> anyhow::Result<Vec<SessionSummary>> {
        let dir = self
            .clawd_dir
            .as_ref()
            .ok_or_else(|| anyhow!("cannot locate Clawd dir (USERPROFILE/HOME unset)"))?;
        let runtime_path = dir.join("runtime.json");
        let text = std::fs::read_to_string(&runtime_path)
            .with_context(|| format!("Clawd runtime not found: {}", runtime_path.display()))?;
        let runtime: Value = serde_json::from_str(&text).context("invalid Clawd runtime.json")?;
        if runtime.get("app").and_then(Value::as_str) != Some(CLAWD_APP_ID) {
            bail!("runtime.json is not a {CLAWD_APP_ID} runtime");
        }
        let port = runtime
            .get("port")
            .and_then(Value::as_u64)
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .ok_or_else(|| anyhow!("Clawd runtime.json has no valid port"))?;

        let body = http_get_loopback(port, "/state")?;
        let state: Value = serde_json::from_str(&body).context("invalid JSON from Clawd /state")?;
        if state.get("sessions").is_some_and(Value::is_array) {
            return sessions_from_clawd_json(&state);
        }
        if state.get("ok").and_then(Value::as_bool) == Some(false) {
            bail!("Clawd /state reports not ok");
        }
        // Health-only: Clawd is up but exposes no session dump yet → present, nothing exportable.
        Ok(vec![])
    }
}

/// Minimal read-only HTTP/1.1 GET against 127.0.0.1 (no HTTP client dependency).
fn http_get_loopback(port: u16, path: &str) -> anyhow::Result<String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)
        .with_context(|| format!("cannot connect to Clawd at {addr}"))?;
    stream.set_read_timeout(Some(HTTP_TIMEOUT))?;
    stream.set_write_timeout(Some(HTTP_TIMEOUT))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    )?;
    let mut raw = Vec::new();
    if let Err(e) = stream.take(MAX_RESPONSE_BYTES).read_to_end(&mut raw) {
        // Some servers (and Windows) reset instead of closing gracefully after the body;
        // accept the response if it is already complete.
        if !response_complete(&raw) {
            return Err(e).context("failed reading Clawd response");
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| anyhow!("malformed HTTP response from Clawd"))?;
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line.split_whitespace().nth(1).unwrap_or("");
    if code != "200" {
        bail!("Clawd {path} returned HTTP status {code:?}");
    }
    if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return decode_chunked(body);
    }
    Ok(body.to_string())
}

/// True if `raw` holds a full HTTP response (headers + Content-Length bytes, or final chunk).
fn response_complete(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let lower = head.to_ascii_lowercase();
    if let Some(len) = lower
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        return body.len() >= len;
    }
    if lower.contains("transfer-encoding: chunked") {
        return body.trim_end().ends_with('0') && decode_chunked(body).is_ok();
    }
    false
}

fn decode_chunked(mut body: &str) -> anyhow::Result<String> {
    let mut out = String::new();
    loop {
        let (size_line, rest) = body
            .split_once("\r\n")
            .ok_or_else(|| anyhow!("bad chunked body"))?;
        let size = usize::from_str_radix(size_line.split(';').next().unwrap_or("").trim(), 16)
            .context("bad chunk size")?;
        if size == 0 {
            return Ok(out);
        }
        if rest.len() < size {
            bail!("truncated chunked body");
        }
        out.push_str(&rest[..size]);
        body = rest[size..].strip_prefix("\r\n").unwrap_or(&rest[size..]);
    }
}

/// Maps a Clawd status JSON snapshot (`{"sessions":[...]}`) into session summaries.
///
/// Unknown fields are ignored; titles are sanitized of filesystem paths.
/// Errors if `sessions` is missing or not an array.
pub fn sessions_from_clawd_json(v: &Value) -> anyhow::Result<Vec<SessionSummary>> {
    let sessions = v
        .get("sessions")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("Clawd status JSON has no `sessions` array"))?;
    Ok(sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_object())
        .map(|(i, s)| map_session(i, s))
        .collect())
}

fn map_session(index: usize, s: &Value) -> SessionSummary {
    let id = s
        .get("id")
        .and_then(value_to_string)
        .or_else(|| s.get("sessionId").and_then(value_to_string))
        .unwrap_or_else(|| format!("clawd-{index}"));
    let tool = s
        .get("agent")
        .and_then(Value::as_str)
        .map(humanize_agent)
        .unwrap_or_else(|| "Clawd".to_string());
    let title = s
        .get("title")
        .and_then(Value::as_str)
        .map(sanitize_title)
        .filter(|t| !t.is_empty());
    let state = s
        .get("status")
        .or_else(|| s.get("state"))
        .and_then(Value::as_str)
        .map(map_status)
        .unwrap_or(SessionState::Idle);
    let started_at_ms = s
        .get("startedAt")
        .or_else(|| s.get("started_at_ms"))
        .or_else(|| s.get("started_at"))
        .and_then(parse_timestamp_ms);
    let approval_kind = s
        .get("approval")
        .or_else(|| s.get("approval_kind"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_string);
    SessionSummary {
        id,
        tool,
        title,
        state,
        started_at_ms,
        approval_kind,
    }
}

fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn map_status(status: &str) -> SessionState {
    let norm = status.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match norm.as_str() {
        "waiting_permission"
        | "waiting_approval"
        | "awaiting_approval"
        | "permission_required"
        | "needs_approval" => SessionState::WaitingApproval,
        "running" | "working" | "busy" | "thinking" | "active" => SessionState::Running,
        "completed" | "complete" | "done" | "finished" | "success" => SessionState::Completed,
        "failed" | "error" | "crashed" => SessionState::Failed,
        _ => SessionState::Idle,
    }
}

/// `claude-code` → `Claude Code`, `codex` → `Codex`.
fn humanize_agent(agent: &str) -> String {
    let words: Vec<String> = agent
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        "Clawd".to_string()
    } else {
        words.join(" ")
    }
}

/// Absolute path tokens: Windows drive (`C:\`, `D:/`), UNC (`\\server\...`),
/// and `/`-rooted paths (`/home/...`, `/Users/...`). Relative `a/b` is kept.
fn path_token_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?:^|\s)(?:"(?:[A-Za-z]:[\\/]|\\\\|/)[^"]*"|'(?:[A-Za-z]:[\\/]|\\\\|/)[^']*'|(?:[A-Za-z]:[\\/]|\\\\|/)\S*)"#)
            .expect("valid path regex")
    })
}

/// Strips drive-letter, UNC and `/`-rooted absolute path substrings from a title and
/// collapses the whitespace left behind.
fn sanitize_title(title: &str) -> String {
    let stripped = path_token_regex().replace_all(title, " ");
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_timestamp_ms(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => {
            let n = n.as_f64()?;
            Some(normalize_epoch(n))
        }
        Value::String(s) => {
            let s = s.trim();
            if let Ok(n) = s.parse::<f64>() {
                return Some(normalize_epoch(n));
            }
            parse_rfc3339_ms(s)
        }
        _ => None,
    }
}

/// Values below 1e11 are treated as epoch seconds, otherwise epoch milliseconds.
fn normalize_epoch(n: f64) -> i64 {
    if n.abs() < 1e11 {
        (n * 1000.0).round() as i64
    } else {
        n.round() as i64
    }
}

/// Minimal RFC 3339 parser: `YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)`.
fn parse_rfc3339_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || !(b[10] == b'T' || b[10] == b't' || b[10] == b' ') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut rest = &s[19..];
    let mut millis = 0i64;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        let mut ms = digits.chars().take(3).collect::<String>();
        while ms.len() < 3 {
            ms.push('0');
        }
        millis = ms.parse().ok()?;
        rest = &frac[digits.len()..];
    }
    let offset_min: i64 = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let oh: i64 = rest.get(1..3)?.parse().ok()?;
            let om: i64 = rest.get(4..6)?.parse().ok()?;
            if rest.as_bytes().get(3) != Some(&b':') || rest.len() != 6 {
                return None;
            }
            sign * (oh * 60 + om)
        }
    };
    let days = days_from_civil(y, mo as u32, d as u32);
    let secs = days * 86_400 + h * 3600 + mi * 60 + sec - offset_min * 60;
    Some(secs * 1000 + millis)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

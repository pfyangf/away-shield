use crate::domain::session::SessionSummary;

/// A local, read-only provider of AI session summaries (Clawd, Claude Code, Codex, ...).
pub trait StatusSource: Send + Sync {
    fn name(&self) -> &str;
    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>>;
}

/// Merged result of one status poll.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StatusSnapshot {
    pub source: String,
    pub sessions: Vec<SessionSummary>,
    pub degraded: bool,
}

/// Clawd-first status hub: Clawd is authoritative whenever it answers (even with no
/// sessions); only when Clawd errors do the fallback adapters get polled.
pub struct StatusHub {
    clawd: Box<dyn StatusSource>,
    fallbacks: Vec<Box<dyn StatusSource>>,
}

impl StatusHub {
    pub fn new(clawd: Box<dyn StatusSource>, fallbacks: Vec<Box<dyn StatusSource>>) -> Self {
        Self { clawd, fallbacks }
    }

    pub fn poll_all(&self) -> StatusSnapshot {
        if let Ok(sessions) = self.clawd.poll() {
            return StatusSnapshot {
                source: "clawd".into(),
                sessions,
                degraded: false,
            };
        }

        let mut sessions = Vec::new();
        let mut any_ok = false;
        for fallback in &self.fallbacks {
            if let Ok(found) = fallback.poll() {
                any_ok = true;
                sessions.extend(found);
            }
        }

        StatusSnapshot {
            source: if any_ok { "fallback" } else { "none" }.into(),
            sessions,
            degraded: true,
        }
    }
}

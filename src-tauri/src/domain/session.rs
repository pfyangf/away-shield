#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    WaitingApproval,
    Completed,
    Failed,
    Idle,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub tool: String,
    pub title: Option<String>,
    pub state: SessionState,
    pub started_at_ms: Option<i64>,
    pub approval_kind: Option<String>,
}

/// Picks the center-card session: any WaitingApproval wins; else newest non-terminal.
pub fn focus_session(sessions: &[SessionSummary]) -> Option<&SessionSummary> {
    if let Some(waiting) = sessions
        .iter()
        .filter(|s| s.state == SessionState::WaitingApproval)
        .min_by_key(|s| s.started_at_ms.unwrap_or(i64::MAX))
    {
        return Some(waiting);
    }
    sessions
        .iter()
        .filter(|s| matches!(s.state, SessionState::Running | SessionState::Idle))
        .max_by_key(|s| s.started_at_ms.unwrap_or(0))
}

pub fn running_others_count(sessions: &[SessionSummary], focal_id: &str) -> usize {
    sessions
        .iter()
        .filter(|s| s.id != focal_id && s.state == SessionState::Running)
        .count()
}

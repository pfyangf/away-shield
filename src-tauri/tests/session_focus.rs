use away_shield_lib::domain::session::{SessionState, SessionSummary, focus_session};

fn s(id: &str, state: SessionState, tool: &str, secs_ago: i64) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        tool: tool.into(),
        title: Some(format!("{id}-title")),
        state,
        started_at_ms: Some(1_700_000_000_000 - secs_ago * 1000),
        approval_kind: None,
    }
}

#[test]
fn waiting_approval_wins_over_newer_running() {
    let sessions = vec![
        s("a", SessionState::Running, "Claude Code", 10),
        s("b", SessionState::WaitingApproval, "Codex", 60),
    ];
    let focal = focus_session(&sessions).expect("focal");
    assert_eq!(focal.id, "b");
}

#[test]
fn otherwise_most_recently_started_active_wins() {
    let sessions = vec![
        s("old", SessionState::Running, "Claude Code", 120),
        s("new", SessionState::Running, "Codex", 5),
        s("done", SessionState::Completed, "Codex", 1),
    ];
    let focal = focus_session(&sessions).expect("focal");
    assert_eq!(focal.id, "new");
}

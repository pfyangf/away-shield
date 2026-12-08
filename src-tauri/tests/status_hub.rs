use away_shield_lib::domain::session::{SessionState, SessionSummary};
use away_shield_lib::status::{StatusHub, StatusSource};

struct Fake {
    name: &'static str,
    sessions: Vec<SessionSummary>,
    fail: bool,
}

impl StatusSource for Fake {
    fn name(&self) -> &str {
        self.name
    }
    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        if self.fail {
            anyhow::bail!("{} down", self.name)
        } else {
            Ok(self.sessions.clone())
        }
    }
}

fn sample(id: &str) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        tool: "Claude Code".into(),
        title: Some("t".into()),
        state: SessionState::Running,
        started_at_ms: Some(1),
        approval_kind: None,
    }
}

#[test]
fn prefers_clawd_when_healthy() {
    let hub = StatusHub::new(
        Box::new(Fake {
            name: "clawd",
            sessions: vec![sample("c1")],
            fail: false,
        }),
        vec![Box::new(Fake {
            name: "claude_code",
            sessions: vec![sample("x")],
            fail: false,
        })],
    );
    let snap = hub.poll_all();
    assert_eq!(snap.source, "clawd");
    assert_eq!(snap.sessions[0].id, "c1");
    assert!(!snap.degraded);
}

#[test]
fn falls_back_when_clawd_fails() {
    let hub = StatusHub::new(
        Box::new(Fake {
            name: "clawd",
            sessions: vec![],
            fail: true,
        }),
        vec![
            Box::new(Fake {
                name: "claude_code",
                sessions: vec![sample("cc")],
                fail: false,
            }),
            Box::new(Fake {
                name: "codex",
                sessions: vec![sample("cdx")],
                fail: false,
            }),
        ],
    );
    let snap = hub.poll_all();
    assert!(snap.degraded);
    assert_eq!(snap.source, "fallback");
    assert_eq!(snap.sessions.len(), 2);
}

#[test]
fn empty_clawd_is_still_authority() {
    let hub = StatusHub::new(
        Box::new(Fake {
            name: "clawd",
            sessions: vec![],
            fail: false,
        }),
        vec![Box::new(Fake {
            name: "claude_code",
            sessions: vec![sample("x")],
            fail: false,
        })],
    );
    let snap = hub.poll_all();
    assert_eq!(snap.source, "clawd");
    assert!(snap.sessions.is_empty());
    assert!(!snap.degraded);
}

#[test]
fn none_when_clawd_and_all_fallbacks_fail() {
    let hub = StatusHub::new(
        Box::new(Fake {
            name: "clawd",
            sessions: vec![],
            fail: true,
        }),
        vec![
            Box::new(Fake {
                name: "claude_code",
                sessions: vec![],
                fail: true,
            }),
            Box::new(Fake {
                name: "codex",
                sessions: vec![],
                fail: true,
            }),
        ],
    );
    let snap = hub.poll_all();
    assert_eq!(snap.source, "none");
    assert!(snap.sessions.is_empty());
    assert!(snap.degraded);
}

#[test]
fn fallback_skips_failed_adapters_and_keeps_order() {
    let hub = StatusHub::new(
        Box::new(Fake {
            name: "clawd",
            sessions: vec![],
            fail: true,
        }),
        vec![
            Box::new(Fake {
                name: "claude_code",
                sessions: vec![sample("cc1"), sample("cc2")],
                fail: false,
            }),
            Box::new(Fake {
                name: "broken",
                sessions: vec![sample("nope")],
                fail: true,
            }),
            Box::new(Fake {
                name: "codex",
                sessions: vec![sample("cdx")],
                fail: false,
            }),
        ],
    );
    let snap = hub.poll_all();
    assert_eq!(snap.source, "fallback");
    assert!(snap.degraded);
    let ids: Vec<&str> = snap.sessions.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["cc1", "cc2", "cdx"]);
}

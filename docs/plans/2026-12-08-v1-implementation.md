# Away Shield v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Do **not** use Cursor cloud agents for this repository (standing user preference). Prefer Grok Bot local tooling + `gh`/`git`.

**Goal:** Ship a Windows tray app that locks input behind a frosted multi-monitor overlay, keeps the PC awake, and shows Clawd-first (then Claude Code / Codex) AI session progress with approval reminders.

**Architecture:** Tauri 2 app with a Rust core (`status`, `power`, `unlock`, `shield`) and a small TypeScript webview for the centered status card + PIN UI. Pure domain logic is unit-tested on any host; Win32 power/Hello/overlay paths are `cfg(windows)` and verified on a Windows 10/11 machine.

**Tech Stack:** Rust 1.83+, Tauri 2, TypeScript, Vite, Windows APIs via `windows` crate (`SetThreadExecutionState`, Hello where available, per-monitor topmost windows). No cloud services in v1.

## Global Constraints

- Spec source of truth: `docs/design/v1.md`
- Windows 10/11 only for the shipped binary; unit tests for domain logic must run on Linux CI too
- Status is local-only: no uploads, no reading source-code bodies
- Approvals on the shield are **remind-only** (no Allow/Deny)
- Themes: **Light** and **Dark** only; accents `#4D83FF` / `#65E5F2`
- Default chrome: acrylic frost; keep-awake **ON**; display always-on **OFF**
- Prefer Clawd status; fallback adapters only for **Claude Code** and **Codex**
- Do not copy Slipout branding/assets; do not replace the Windows sign-in lock screen
- While keep-awake is on, aggressively mitigate **idle** Windows auto-lock; document that `Win+L` / MDM still wins
- Repo layout stays tidy: `README.md`, `docs/`, `src/`, `src-tauri/`

## File map (create during tasks)

```
away-shield/
├── README.md
├── package.json
├── src/                          # webview UI
│   ├── main.ts
│   ├── styles.css
│   ├── App.ts
│   └── components/
│       ├── StageCard.ts
│       └── PinPad.ts
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   └── src/
│       ├── lib.rs
│       ├── main.rs
│       ├── domain/
│       │   ├── mod.rs
│       │   ├── session.rs
│       │   └── settings.rs
│       ├── status/
│       │   ├── mod.rs
│       │   ├── hub.rs
│       │   ├── clawd.rs
│       │   ├── claude_code.rs
│       │   └── codex.rs
│       ├── power/
│       │   └── mod.rs
│       ├── unlock/
│       │   └── mod.rs
│       └── shield/
│           └── mod.rs
├── tests/                        # rust integration-style tests if needed
└── docs/
    ├── design/v1.md
    └── plans/2026-12-08-v1-implementation.md
```

---

### Task 1: Scaffold Tauri 2 app + domain session types

**Files:**
- Create: `package.json`, `src/main.ts`, `src/styles.css`, `src/App.ts`, `index.html`, `vite.config.ts`, `tsconfig.json`
- Create: `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/domain/mod.rs`, `src-tauri/src/domain/session.rs`, `src-tauri/src/domain/settings.rs`
- Create: `src-tauri/tests/session_focus.rs`
- Modify: `README.md` (point Planned layout at real folders)

**Interfaces:**
- Produces: `SessionState`, `SessionSummary`, `Settings`, `focus_session(sessions: &[SessionSummary]) -> Option<&SessionSummary>`

- [ ] **Step 1: Write the failing focus-selection test**

Create `src-tauri/tests/session_focus.rs`:

```rust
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cd src-tauri && cargo test --test session_focus`
Expected: FAIL (crate / module not found)

- [ ] **Step 3: Scaffold Tauri + implement domain types**

`src-tauri/src/domain/session.rs`:

```rust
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
```

`settings.rs` defaults: `keep_awake: true`, `display_on: false`, `theme: Dark`, `chrome: Frost`, `hide_titles: false`, hotkey `"Super+Shift+L"`.

Wire `lib.rs` with `pub mod domain;` and library name `away_shield_lib`.

Use `npm create tauri-app` / manual Vite+Tauri 2 scaffold so `npm run tauri build` is reachable on Windows later. Keep the first webview a blank shell that can show JSON later.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd src-tauri && cargo test --test session_focus`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add package.json index.html vite.config.ts tsconfig.json src src-tauri README.md
git commit -m "feat: scaffold Tauri app and session focus rules"
```

---

### Task 2: Status hub with Clawd-first merge

**Files:**
- Create: `src-tauri/src/status/mod.rs`, `hub.rs`, `clawd.rs`, `claude_code.rs`, `codex.rs`
- Create: `src-tauri/tests/status_hub.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `SessionSummary`, `SessionState`
- Produces:
  - `trait StatusSource { fn name(&self) -> &str; fn poll(&self) -> anyhow::Result<Vec<SessionSummary>>; }`
  - `struct StatusHub { ... }`
  - `StatusHub::poll_all(&self) -> StatusSnapshot`
  - `struct StatusSnapshot { source: String, sessions: Vec<SessionSummary>, degraded: bool }`

- [ ] **Step 1: Write failing hub tests**

```rust
use away_shield_lib::domain::session::{SessionState, SessionSummary};
use away_shield_lib::status::{StatusSource, StatusHub};

struct Fake {
    name: &'static str,
    sessions: Vec<SessionSummary>,
    fail: bool,
}

impl StatusSource for Fake {
    fn name(&self) -> &str { self.name }
    fn poll(&self) -> anyhow::Result<Vec<SessionSummary>> {
        if self.fail { anyhow::bail!("{} down", self.name) } else { Ok(self.sessions.clone()) }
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
        Box::new(Fake { name: "clawd", sessions: vec![sample("c1")], fail: false }),
        vec![
            Box::new(Fake { name: "claude_code", sessions: vec![sample("x")], fail: false }),
        ],
    );
    let snap = hub.poll_all();
    assert_eq!(snap.source, "clawd");
    assert_eq!(snap.sessions[0].id, "c1");
    assert!(!snap.degraded);
}

#[test]
fn falls_back_when_clawd_fails() {
    let hub = StatusHub::new(
        Box::new(Fake { name: "clawd", sessions: vec![], fail: true }),
        vec![
            Box::new(Fake { name: "claude_code", sessions: vec![sample("cc")], fail: false }),
            Box::new(Fake { name: "codex", sessions: vec![sample("cdx")], fail: false }),
        ],
    );
    let snap = hub.poll_all();
    assert!(snap.degraded);
    assert_eq!(snap.source, "fallback");
    assert_eq!(snap.sessions.len(), 2);
}
```

- [ ] **Step 2: Run test — expect FAIL**

Run: `cd src-tauri && cargo test --test status_hub`
Expected: FAIL (module missing)

- [ ] **Step 3: Implement hub + stub adapters**

`hub.rs` logic:
1. Poll Clawd source first; on `Ok`, return those sessions with `source = "clawd"`, `degraded = false` (even if empty — empty Clawd still means Clawd is the authority).
2. On Clawd `Err`, poll each fallback, concatenate successful results, `source = "fallback"`, `degraded = true`.
3. If everything fails, return empty sessions, `source = "none"`, `degraded = true`.

Stub `clawd.rs` / `claude_code.rs` / `codex.rs` with `poll` returning `Ok(vec![])` and a clear `TODO probe` comment naming the discovery work in Task 3–4 — stubs must compile; real IO comes next.

- [ ] **Step 4: Run tests — expect PASS**

Run: `cd src-tauri && cargo test --test status_hub`

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/status src-tauri/tests/status_hub.rs src-tauri/src/lib.rs
git commit -m "feat: add Clawd-first status hub"
```

---

### Task 3: Clawd discovery probe (read-only)

**Files:**
- Modify: `src-tauri/src/status/clawd.rs`
- Create: `src-tauri/src/status/clawd_probe.rs`
- Create: `src-tauri/tests/fixtures/clawd_status_sample.json`
- Create: `src-tauri/tests/clawd_probe.rs`

**Interfaces:**
- Consumes: `SessionSummary`
- Produces: `ClawdProbe::from_env() -> Self`, `impl StatusSource for ClawdSource`
- Mapping function: `sessions_from_clawd_json(v: &serde_json::Value) -> anyhow::Result<Vec<SessionSummary>>`

- [ ] **Step 1: Probe how Clawd exposes state on Windows**

On the user’s Windows machine (or docs/issues for Clawd on Desk): identify **one** read-only surface (localhost HTTP, named pipe, or status file). Record the chosen surface in a short comment at the top of `clawd_probe.rs` with the version tested. If multiple exist, prefer the most stable read-only JSON snapshot.

If no public surface exists yet, implement the adapter behind a **file override** for development: env `AWAY_SHIELD_CLAWD_STATUS_FILE` pointing at JSON, and document that live Clawd wiring waits on that discovery — tests still lock the JSON schema Away Shield expects.

- [ ] **Step 2: Write failing mapper test with fixture**

Fixture example:

```json
{
  "sessions": [
    {
      "id": "1",
      "agent": "claude-code",
      "title": "fix wake controller",
      "status": "waiting_permission",
      "approval": "Bash",
      "startedAt": 1700000000000
    }
  ]
}
```

Test that `status: waiting_permission` maps to `SessionState::WaitingApproval`, `approval` → `approval_kind`, titles preserved, unknown fields ignored.

- [ ] **Step 3: Implement mapper + file/HTTP poller**

Sanitize titles: strip substrings matching drive paths (`[A-Za-z]:\\`) and home-like absolute paths before returning summaries.

- [ ] **Step 4: `cargo test --test clawd_probe` PASS**

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: map Clawd status JSON into session summaries"
```

---

### Task 4: Claude Code + Codex fallback adapters

**Files:**
- Modify: `src-tauri/src/status/claude_code.rs`, `codex.rs`
- Create: `src-tauri/tests/fixtures/claude_hook_sample.json`, `codex_session_sample.json`
- Create: `src-tauri/tests/fallback_adapters.rs`

**Interfaces:**
- Produces: `ClaudeCodeSource`, `CodexSource` implementing `StatusSource`
- Each reads only local paths configured via env or well-known user dirs; never network

- [ ] **Step 1: Write failing tests from fixtures**

Map at least: running, waiting approval, completed. If a real on-disk format is unknown, define Away Shield’s **normalized fallback file** format (same shape as Clawd fixture subset) written by a tiny optional watcher script later — but prefer real formats when discovery finds them. Document the chosen format in module docs.

- [ ] **Step 2: Implement adapters**

Merge rules already live in `StatusHub`; adapters only parse.

- [ ] **Step 3: Tests PASS + Commit**

```bash
git commit -am "feat: add Claude Code and Codex status fallbacks"
```

---

### Task 5: Power guard (keep awake + idle lock mitigation)

**Files:**
- Create: `src-tauri/src/power/mod.rs`
- Create: `src-tauri/tests/power_guard.rs`
- Modify: `src-tauri/Cargo.toml` (add `windows` crate with needed features, optional)

**Interfaces:**
- Produces:
  - `trait PowerBackend { fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()>; fn clear(&mut self) -> anyhow::Result<()>; }`
  - `struct PowerGuard<B: PowerBackend> { ... }`
  - `NopPowerBackend` for non-Windows tests
  - `WindowsPowerBackend` behind `cfg(windows)`

- [ ] **Step 1: Write failing unit test with a recording fake backend**

```rust
#[test]
fn apply_keep_awake_default_does_not_force_display() {
    let mut fake = RecordingBackend::default();
    let mut guard = PowerGuard::new(fake);
    guard.set(true, false).unwrap();
    assert_eq!(guard.backend().last, Some((true, false)));
    guard.clear().unwrap();
    assert!(guard.backend().cleared);
}
```

- [ ] **Step 2: Implement `PowerGuard` + `NopPowerBackend`**

- [ ] **Step 3: Implement `WindowsPowerBackend`**

Call `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | optional ES_DISPLAY_REQUIRED)` on apply; restore `ES_CONTINUOUS` on clear. Start a 30s refresh timer while active so the assertion does not go stale.

Add best-effort idle-lock mitigation researched on Win11 (document APIs tried in module docs). If an approach needs admin, **skip it** and document the limitation in README.

- [ ] **Step 4: Tests PASS on Linux via Nop; manual checklist on Windows**

Manual (Windows): lock shield 45+ minutes with keep-awake on, stock idle settings — machine must not sleep; idle lock should not appear (or document residual policy).

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: add power guard for keep-awake and idle-lock mitigation"
```

---

### Task 6: Unlock — app PIN + Windows Hello gate

**Files:**
- Create: `src-tauri/src/unlock/mod.rs`
- Create: `src-tauri/tests/pin_unlock.rs`

**Interfaces:**
- Produces:
  - `PinStore` with `set_pin`, `verify_pin`, `has_pin`
  - `UnlockService::unlock_with_pin(&self, pin: &str) -> Result<bool>`
  - `UnlockService::try_hello(&self) -> Result<bool>` (`cfg(windows)`, else `Ok(false)`)
- PIN secret stored via Windows Credential Manager / DPAPI on Windows; in tests use an in-memory store

- [ ] **Step 1: Failing tests for pin set/verify/wrong pin**

Use Argon2id or `argon2` crate for hashing before DPAPI wrap. Never store raw PIN.

- [ ] **Step 2: Implement memory store + hash verify**

- [ ] **Step 3: Windows credential backend behind cfg; Hello stub that returns false until wired with WebAuthn/UserConsentVerifier**

First Hello integration may be “button triggers system prompt API”; if API wiring slips, keep PIN path production-ready and Hello as progressive enhancement — but Task is not done until either Hello works on a test machine **or** README explicitly lists Hello as deferred with issue link. Prefer shipping Hello for v1 per spec; allocate time to `UserConsentVerifier.RequestVerificationAsync` via `windows` crate.

- [ ] **Step 4: Tests PASS + Commit**

```bash
git commit -am "feat: add PIN unlock and Hello entry point"
```

---

### Task 7: Shield overlay shell (multi-monitor input sink)

**Files:**
- Create: `src-tauri/src/shield/mod.rs`
- Modify: `src-tauri/src/lib.rs` (Tauri commands: `lock`, `unlock`, `get_snapshot`, `get_settings`, `set_settings`)
- Modify: frontend `src/App.ts`, `StageCard.ts`, `PinPad.ts`, `styles.css`

**Interfaces:**
- Produces: Tauri commands
  - `lock() -> Result<()>`
  - `unlock_pin(pin: String) -> Result<bool>`
  - `status_snapshot() -> StatusSnapshot`
  - `settings() / update_settings(Settings)`
- UI props: focal session, others count, hide titles, theme, chrome mode, waiting banner

- [ ] **Step 1: Implement frontend StageCard from mocked snapshot JSON (Vitest or plain TS test if present)**

Center card rules must match `focus_session`. Waiting state uses high-contrast (amber border / stronger background). No Allow/Deny buttons.

- [ ] **Step 2: Implement `lock` command**

Show fullscreen always-on-top webview(s) covering each monitor work area; enable power guard from settings; start status poll interval (1s). Ignore input to desktop by making overlay capture all pointer events; webview handles PIN only.

- [ ] **Step 3: Implement `unlock` paths**

On success: tear down overlays, `power.clear()`, stop poller.

- [ ] **Step 4: Manual Windows test checklist** (attach results in commit message or `docs/design/manual-qa.md`)

1. Hotkey/tray lock covers all monitors  
2. Cannot type into notepad behind overlay  
3. Waiting session appears centered  
4. Hide titles strips title text  
5. PIN unlock works  
6. Light/Dark switch  

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: multi-monitor shield overlay and stage card UI"
```

---

### Task 8: Tray menu, hotkey, polish, README

**Files:**
- Modify: `src-tauri/tauri.conf.json`, `src-tauri/src/lib.rs`
- Modify: `README.md`
- Create: `docs/design/manual-qa.md` if not created in Task 7

**Interfaces:**
- Tray: Lock, Keep awake toggle, Display on toggle, Hide titles, Theme, Quit
- Global shortcut default `Super+Shift+L` (map to Win+Shift+L on Windows)

- [ ] **Step 1: Register tray + shortcut; persist settings to `app_config_dir/settings.json`**

- [ ] **Step 2: README — install, usage, privacy, OS-lock limitations, Clawd optional**

- [ ] **Step 3: Ensure `cargo test` and frontend typecheck pass**

- [ ] **Step 4: Commit + tag `v0.1.0-dev`**

```bash
git commit -am "feat: tray, hotkey, and v1 polish"
git tag v0.1.0-dev
```

---

## Spec coverage checklist

| Spec item | Task |
| --- | --- |
| Centered stage + waiting priority | 1, 7 |
| Acrylic frost default + light/dark | 7, 8 |
| Input blocking overlay | 7 |
| Keep awake / display on | 5, 7, 8 |
| Clawd-first status | 2, 3 |
| Claude Code / Codex fallback | 4 |
| Remind-only approvals | 7 (UI: no buttons) |
| Hello + PIN | 6 |
| Idle auto-lock mitigation | 5 |
| Local-only / title sanitization | 3, 7 |
| Tray + hotkey | 8 |
| Not replacing Windows lock screen | README + unlock copy |

## Self-review notes

- No Allow/Deny scope creep
- Stub adapters never pretend to call the network
- Windows-only backends stay behind `cfg(windows)` so `cargo test` works on Linux CI
- Plan avoids Cursor cloud agents per user constraint

---

## Execution handoff

Plan complete and saved to `docs/plans/2026-12-08-v1-implementation.md`.

Two execution options:

1. **Subagent-driven (recommended)** — one fresh executor per task, review between tasks  
2. **Inline in this chat** — run tasks here with checkpoints  

Which approach?

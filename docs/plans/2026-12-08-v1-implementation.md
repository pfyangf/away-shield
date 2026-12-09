# Away Shield v1 实现计划

> **面向 agent 工作者：** 必需子技能：使用 superpowers:subagent-driven-development（推荐）或 superpowers:executing-plans，逐任务实现本计划。步骤使用复选框（`- [ ]`）语法进行跟踪。本仓库**不要**使用 Cursor cloud agents（用户一贯偏好）。优先使用 Grok Bot 本地工具 + `gh`/`git`。

**目标：** 交付一个 Windows 托盘应用：用一层磨砂多显示器遮罩锁住输入，让 PC 保持唤醒，并显示 Clawd 优先（其次 Claude Code / Codex）的 AI 会话进度及审批提醒。

**架构：** Tauri 2 应用，包含 Rust 核心（`status`、`power`、`unlock`、`shield`）和一个小型 TypeScript webview，用于居中的状态卡片 + PIN UI。纯领域逻辑可在任何主机上进行单元测试；Win32 电源/Hello/遮罩路径位于 `cfg(windows)` 之后，并在 Windows 10/11 机器上验证。

**技术栈：** Rust 1.83+、Tauri 2、TypeScript、Vite、通过 `windows` crate 调用 Windows API（`SetThreadExecutionState`、可用时的 Hello、按显示器的置顶窗口）。v1 不使用云服务。

## 全局约束

- 规格的唯一事实来源：`docs/design/v1.md`
- 发布的二进制文件仅面向 Windows 10/11；领域逻辑的单元测试也必须能在 Linux CI 上运行
- 状态仅限本地：不上传，不读取源代码正文
- 护罩上的审批**仅作提醒**（没有 Allow/Deny）
- 主题：仅 **Light**（浅色）和 **Dark**（深色）；强调色 `#4D83FF` / `#65E5F2`
- 默认外观：亚克力磨砂；保持唤醒**开启**；显示器常亮**关闭**
- 优先使用 Clawd 状态；回退适配器仅针对 **Claude Code** 和 **Codex**
- 不复制 Slipout 的品牌/素材；不替代 Windows 登录锁屏
- 保持唤醒开启时，积极缓解 **空闲** Windows 自动锁定；说明 `Win+L` / MDM 仍然优先
- 仓库结构保持整洁：`README.md`、`docs/`、`src/`、`src-tauri/`

## 文件映射（在任务中创建）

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

### Task 1：搭建 Tauri 2 应用 + 领域会话类型

**文件：**
- 创建：`package.json`、`src/main.ts`、`src/styles.css`、`src/App.ts`、`index.html`、`vite.config.ts`、`tsconfig.json`
- 创建：`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`、`src-tauri/src/main.rs`、`src-tauri/src/lib.rs`
- 创建：`src-tauri/src/domain/mod.rs`、`src-tauri/src/domain/session.rs`、`src-tauri/src/domain/settings.rs`
- 创建：`src-tauri/tests/session_focus.rs`
- 修改：`README.md`（让计划中的目录结构指向真实文件夹）

**接口：**
- 产出：`SessionState`、`SessionSummary`、`Settings`、`focus_session(sessions: &[SessionSummary]) -> Option<&SessionSummary>`

- [ ] **步骤 1：编写会失败的焦点选择测试**

创建 `src-tauri/tests/session_focus.rs`：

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

- [ ] **步骤 2：运行测试，确认它失败**

运行：`cd src-tauri && cargo test --test session_focus`
预期：FAIL（找不到 crate / 模块）

- [ ] **步骤 3：搭建 Tauri + 实现领域类型**

`src-tauri/src/domain/session.rs`：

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

`settings.rs` 默认值：`keep_awake: true`、`display_on: false`、`theme: Dark`、`chrome: Frost`、`hide_titles: false`，快捷键 `"Super+Shift+L"`。

在 `lib.rs` 中接入 `pub mod domain;`，库名设为 `away_shield_lib`。

使用 `npm create tauri-app` / 手动搭建 Vite+Tauri 2，使之后能在 Windows 上执行 `npm run tauri build`。第一个 webview 保持为一个空白外壳，之后可以显示 JSON。

- [ ] **步骤 4：运行测试，确认它们通过**

运行：`cd src-tauri && cargo test --test session_focus`
预期：PASS

- [ ] **步骤 5：提交**

```bash
git add package.json index.html vite.config.ts tsconfig.json src src-tauri README.md
git commit -m "feat: scaffold Tauri app and session focus rules"
```

---

### Task 2：Clawd 优先合并的状态中心

**文件：**
- 创建：`src-tauri/src/status/mod.rs`、`hub.rs`、`clawd.rs`、`claude_code.rs`、`codex.rs`
- 创建：`src-tauri/tests/status_hub.rs`
- 修改：`src-tauri/src/lib.rs`

**接口：**
- 使用：`SessionSummary`、`SessionState`
- 产出：
  - `trait StatusSource { fn name(&self) -> &str; fn poll(&self) -> anyhow::Result<Vec<SessionSummary>>; }`
  - `struct StatusHub { ... }`
  - `StatusHub::poll_all(&self) -> StatusSnapshot`
  - `struct StatusSnapshot { source: String, sessions: Vec<SessionSummary>, degraded: bool }`

- [ ] **步骤 1：编写会失败的中心测试**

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

- [ ] **步骤 2：运行测试 — 预期 FAIL**

运行：`cd src-tauri && cargo test --test status_hub`
预期：FAIL（缺少模块）

- [ ] **步骤 3：实现中心 + 桩适配器**

`hub.rs` 逻辑：
1. 先轮询 Clawd 来源；得到 `Ok` 时，返回这些会话，并设置 `source = "clawd"`、`degraded = false`（即使为空 — Clawd 为空仍意味着 Clawd 是权威来源）。
2. Clawd 返回 `Err` 时，轮询每个回退来源，拼接成功的结果，设置 `source = "fallback"`、`degraded = true`。
3. 如果全部失败，返回空会话，设置 `source = "none"`、`degraded = true`。

用返回 `Ok(vec![])` 的 `poll` 作为 `clawd.rs` / `claude_code.rs` / `codex.rs` 的桩，并写一条清晰的 `TODO probe` 注释，指明 Task 3–4 中的探测工作 — 桩必须能编译；真正的 IO 在下一步。

- [ ] **步骤 4：运行测试 — 预期 PASS**

运行：`cd src-tauri && cargo test --test status_hub`

- [ ] **步骤 5：提交**

```bash
git add src-tauri/src/status src-tauri/tests/status_hub.rs src-tauri/src/lib.rs
git commit -m "feat: add Clawd-first status hub"
```

---

### Task 3：Clawd 发现探测（只读）

**文件：**
- 修改：`src-tauri/src/status/clawd.rs`
- 创建：`src-tauri/src/status/clawd_probe.rs`
- 创建：`src-tauri/tests/fixtures/clawd_status_sample.json`
- 创建：`src-tauri/tests/clawd_probe.rs`

**接口：**
- 使用：`SessionSummary`
- 产出：`ClawdProbe::from_env() -> Self`、`impl StatusSource for ClawdSource`
- 映射函数：`sessions_from_clawd_json(v: &serde_json::Value) -> anyhow::Result<Vec<SessionSummary>>`

- [ ] **步骤 1：探测 Clawd 在 Windows 上如何暴露状态**

在用户的 Windows 机器上（或 Clawd on Desk 的文档/issue 中）：确定**一个**只读接口（localhost HTTP、命名管道或状态文件）。在 `clawd_probe.rs` 顶部用一条简短注释记录所选接口及测试的版本。如果存在多个，优先选择最稳定的只读 JSON 快照。

如果目前还没有公开接口，就为开发实现一个基于**文件覆盖**的适配器：环境变量 `AWAY_SHIELD_CLAWD_STATUS_FILE` 指向 JSON，并记录实时 Clawd 接入要等待这项发现 — 测试仍会锁定 Away Shield 所期望的 JSON 模式。

- [ ] **步骤 2：用 fixture 编写会失败的映射器测试**

Fixture 示例：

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

测试 `status: waiting_permission` 映射为 `SessionState::WaitingApproval`、`approval` → `approval_kind`、标题被保留、未知字段被忽略。

- [ ] **步骤 3：实现映射器 + 文件/HTTP 轮询器**

清理标题：返回摘要之前，去掉匹配盘符路径（`[A-Za-z]:\\`）和类似主目录的绝对路径的子串。

- [ ] **步骤 4：`cargo test --test clawd_probe` PASS**

- [ ] **步骤 5：提交**

```bash
git commit -am "feat: map Clawd status JSON into session summaries"
```

---

### Task 4：Claude Code + Codex 回退适配器

**文件：**
- 修改：`src-tauri/src/status/claude_code.rs`、`codex.rs`
- 创建：`src-tauri/tests/fixtures/claude_hook_sample.json`、`codex_session_sample.json`
- 创建：`src-tauri/tests/fallback_adapters.rs`

**接口：**
- 产出：实现 `StatusSource` 的 `ClaudeCodeSource`、`CodexSource`
- 每个只读取通过环境变量配置的本地路径或众所周知的用户目录；绝不使用网络

- [ ] **步骤 1：根据 fixture 编写会失败的测试**

至少映射：运行中、等待审批、已完成。如果真实的磁盘格式未知，就定义 Away Shield 的**规范化回退文件**格式（与 Clawd fixture 子集形状相同），之后由一个很小的可选监视脚本写入 — 但如果探测发现了真实格式，优先使用真实格式。在模块文档中记录所选格式。

- [ ] **步骤 2：实现适配器**

合并规则已在 `StatusHub` 中；适配器只负责解析。

- [ ] **步骤 3：测试 PASS + 提交**

```bash
git commit -am "feat: add Claude Code and Codex status fallbacks"
```

---

### Task 5：电源守卫（保持唤醒 + 空闲锁定缓解）

**文件：**
- 创建：`src-tauri/src/power/mod.rs`
- 创建：`src-tauri/tests/power_guard.rs`
- 修改：`src-tauri/Cargo.toml`（添加带所需 features 的 `windows` crate，可选）

**接口：**
- 产出：
  - `trait PowerBackend { fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()>; fn clear(&mut self) -> anyhow::Result<()>; }`
  - `struct PowerGuard<B: PowerBackend> { ... }`
  - 用于非 Windows 测试的 `NopPowerBackend`
  - 位于 `cfg(windows)` 之后的 `WindowsPowerBackend`

- [ ] **步骤 1：用一个记录调用的假后端编写会失败的单元测试**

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

- [ ] **步骤 2：实现 `PowerGuard` + `NopPowerBackend`**

- [ ] **步骤 3：实现 `WindowsPowerBackend`**

在 apply 时调用 `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | optional ES_DISPLAY_REQUIRED)`；在 clear 时恢复 `ES_CONTINUOUS`。激活期间启动一个 30s 刷新定时器，使声明不会失效。

添加在 Win11 上调研过的尽力而为的空闲锁定缓解措施（在模块文档中记录尝试过的 API）。如果某种方法需要管理员权限，就**跳过它**，并在 README 中记录这一限制。

- [ ] **步骤 4：通过 Nop 在 Linux 上测试 PASS；在 Windows 上进行手工检查清单**

手工（Windows）：在保持唤醒开启、默认空闲设置下锁定护罩 45 分钟以上 — 机器不得睡眠；空闲锁定不应出现（或记录剩余的策略）。

- [ ] **步骤 5：提交**

```bash
git commit -am "feat: add power guard for keep-awake and idle-lock mitigation"
```

---

### Task 6：解锁 — 应用 PIN + Windows Hello 门槛

**文件：**
- 创建：`src-tauri/src/unlock/mod.rs`
- 创建：`src-tauri/tests/pin_unlock.rs`

**接口：**
- 产出：
  - 带 `set_pin`、`verify_pin`、`has_pin` 的 `PinStore`
  - `UnlockService::unlock_with_pin(&self, pin: &str) -> Result<bool>`
  - `UnlockService::try_hello(&self) -> Result<bool>`（`cfg(windows)`，否则 `Ok(false)`）
- 在 Windows 上，PIN 密钥通过 Windows 凭据管理器 / DPAPI 存储；测试中使用内存存储

- [ ] **步骤 1：为 PIN 设置/验证/错误 PIN 编写会失败的测试**

在 DPAPI 封装之前，使用 Argon2id 或 `argon2` crate 进行哈希。绝不存储原始 PIN。

- [ ] **步骤 2：实现内存存储 + 哈希验证**

- [ ] **步骤 3：位于 cfg 之后的 Windows 凭据后端；在接入 WebAuthn/UserConsentVerifier 之前返回 false 的 Hello 桩**

第一个 Hello 集成可能是“按钮触发系统提示 API”；如果 API 接入延后，保持 PIN 路径可用于生产，并把 Hello 作为渐进增强 — 但在 Hello 能在测试机上工作**或** README 明确列出 Hello 已暂缓并附上 issue 链接之前，本任务不算完成。按规格优先为 v1 交付 Hello；为通过 `windows` crate 调用 `UserConsentVerifier.RequestVerificationAsync` 预留时间。

- [ ] **步骤 4：测试 PASS + 提交**

```bash
git commit -am "feat: add PIN unlock and Hello entry point"
```

---

### Task 7：护罩遮罩外壳（多显示器输入接收）

**文件：**
- 创建：`src-tauri/src/shield/mod.rs`
- 修改：`src-tauri/src/lib.rs`（Tauri 命令：`lock`、`unlock`、`get_snapshot`、`get_settings`、`set_settings`）
- 修改：前端 `src/App.ts`、`StageCard.ts`、`PinPad.ts`、`styles.css`

**接口：**
- 产出：Tauri 命令
  - `lock() -> Result<()>`
  - `unlock_pin(pin: String) -> Result<bool>`
  - `status_snapshot() -> StatusSnapshot`
  - `settings() / update_settings(Settings)`
- UI 属性：焦点会话、其他会话数量、隐藏标题、主题、外观模式、等待横幅

- [ ] **步骤 1：根据模拟的快照 JSON 实现前端 StageCard（如果有 Vitest 或纯 TS 测试则使用）**

中心卡片规则必须与 `focus_session` 一致。等待状态使用高对比度（琥珀色边框 / 更强的背景）。没有 Allow/Deny 按钮。

- [ ] **步骤 2：实现 `lock` 命令**

显示覆盖每台显示器工作区的全屏、始终置顶的 webview；根据设置启用电源守卫；启动状态轮询间隔（1s）。让遮罩捕获所有指针事件，从而忽略对桌面的输入；webview 只处理 PIN。

- [ ] **步骤 3：实现 `unlock` 路径**

成功时：撤除遮罩、`power.clear()`、停止轮询器。

- [ ] **步骤 4：手工 Windows 测试检查清单**（在提交信息或 `docs/design/manual-qa.md` 中附上结果）

1. 快捷键/托盘锁定覆盖所有显示器  
2. 无法在遮罩后面的记事本中输入  
3. 等待中的会话居中显示  
4. 隐藏标题会去掉标题文本  
5. PIN 解锁可用  
6. Light/Dark 切换  

- [ ] **步骤 5：提交**

```bash
git commit -am "feat: multi-monitor shield overlay and stage card UI"
```

---

### Task 8：托盘菜单、快捷键、打磨、README

**文件：**
- 修改：`src-tauri/tauri.conf.json`、`src-tauri/src/lib.rs`
- 修改：`README.md`
- 如果 Task 7 中未创建，则创建 `docs/design/manual-qa.md`

**接口：**
- 托盘：Lock（锁定）、Keep awake（保持唤醒）开关、Display on（显示器常亮）开关、Hide titles（隐藏标题）、Theme（主题）、Quit（退出）
- 全局快捷键默认 `Super+Shift+L`（在 Windows 上对应 Win+Shift+L）

- [ ] **步骤 1：注册托盘 + 快捷键；把设置持久化到 `app_config_dir/settings.json`**

- [ ] **步骤 2：README — 安装、使用、隐私、操作系统锁屏限制、Clawd 可选**

- [ ] **步骤 3：确保 `cargo test` 和前端类型检查通过**

- [ ] **步骤 4：提交 + 打 tag `v0.1.0-dev`**

```bash
git commit -am "feat: tray, hotkey, and v1 polish"
git tag v0.1.0-dev
```

---

## 规格覆盖检查清单

| 规格项 | 任务 |
| --- | --- |
| 居中舞台 + 等待优先 | 1, 7 |
| 默认亚克力磨砂 + 浅色/深色 | 7, 8 |
| 阻止输入的遮罩 | 7 |
| 保持唤醒 / 显示器常亮 | 5, 7, 8 |
| Clawd 优先的状态 | 2, 3 |
| Claude Code / Codex 回退 | 4 |
| 仅提醒的审批 | 7（UI：没有按钮） |
| Hello + PIN | 6 |
| 空闲自动锁定缓解 | 5 |
| 仅本地 / 标题清理 | 3, 7 |
| 托盘 + 快捷键 | 8 |
| 不替代 Windows 锁屏 | README + 解锁文案 |

## 自审说明

- 没有 Allow/Deny 范围蔓延
- 桩适配器从不假装调用网络
- 仅 Windows 的后端位于 `cfg(windows)` 之后，使 `cargo test` 能在 Linux CI 上运行
- 按用户约束，计划避免使用 Cursor cloud agents

---

## 执行交接

计划已完成并保存到 `docs/plans/2026-12-08-v1-implementation.md`。

两种执行方式：

1. **子 agent 驱动（推荐）** — 每个任务使用一个新的执行者，任务之间进行审查  
2. **在本次对话中内联执行** — 在这里带检查点地运行任务  

采用哪种方式？

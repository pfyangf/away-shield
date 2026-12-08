# Away Shield（离席护罩）Design Spec

Date: 2026-12-08  
Repo: https://github.com/pfyangf/away-shield.git  
Status: Draft for user review (not implementation-approved until user confirms this file)

## 1. Problem

People leave a Windows PC while AI coding agents (Claude Code, Codex, Cursor, etc.) keep running. They want to:

- See live progress and “waiting for approval” at a glance without unlocking into the full desktop
- Block accidental keyboard/mouse input
- Keep the machine from sleeping so agents finish
- Soft-hide code on screen in cafés / open offices

[Slipout](https://slipout.app/zh/) solves this on macOS as an **app-level shield**, not the OS lock screen. Away Shield is the Windows counterpart. It is **not** a clone of Slipout’s branding, assets, or copy.

The user already runs [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk) on Windows and can see some live agent sessions. Away Shield complements Clawd: Clawd remains the desktop pet / session hub; Away Shield is the leave-desk shield.

## 2. Goals (v1)

1. Full-screen, always-on-top overlay on all connected displays
2. Centered primary status card showing AI session progress and a high-contrast “waiting for approval” state
3. Block keyboard/mouse input while locked (except unlock paths)
4. Keep the system awake while locked (default on); optional display always-on
5. Prefer reading session summaries from a running local Clawd; if Clawd is absent, fall back to Claude Code + Codex only
6. Unlock via Windows Hello when available, else an app PIN separate from the Windows login password
7. Light and dark themes only (accent: electric blue + ice cyan)
8. Default visual: acrylic / frosted glass over the desktop
9. Local-only status rendering: no cloud upload, no source-code body reads
10. While the shield is active with keep-awake on, **aggressively reduce Windows idle auto-lock** so the user is not forced to unlock twice

## 3. Non-goals (v1)

- Replacing the Windows secure desktop / credential lock screen
- Allow / Deny tool approvals from inside the shield (remind only; user unlocks, then acts in Clawd or the agent UI)
- Remote approval (Telegram / Feishu / phone) in v1
- Bundling or forking Clawd
- Copying Slipout product name, marketing, or visual identity
- Full multi-agent connector matrix beyond Clawd + Claude Code + Codex
- Dynamic wallpaper engine, subscription licensing, or account system

## 4. Product shape

- Independent Windows tray app (working title: 离席护罩 / Away Shield)
- Global hotkey to enter lock (proposed default: `Win+Shift+L`, user-configurable)
- Tray menu: Lock, Unlock settings, Keep awake, Display on, Hide task titles, Theme (Light/Dark), Quit
- Three logical modules:
  1. **Shield layer** — multi-monitor overlay, input sink, visuals, status cards
  2. **Status layer** — Clawd-first session summaries + fallback adapters
  3. **Power & unlock layer** — Hello/PIN, execution-state assertions, idle-lock mitigation

## 5. UI

### 5.1 Lock layout (chosen)

**Centered stage card (option A).**

- One large card in the visual center for the focal session
- If any session is `waiting_approval`, that session **must** own the center card with high-contrast treatment
- Otherwise show the most recently active session
- Secondary line: “N other sessions running” when applicable
- Unlock affordance: Windows Hello hint and/or PIN entry (bottom-right or bottom-center; must remain reachable on every monitor’s primary overlay)

### 5.2 Overlay appearance (chosen default)

**Acrylic frost (option A)** as default: desktop silhouette faintly visible, code unreadable.

Also support (settings, not default):

- Near-opaque wallpaper-style cover (max privacy)
- High-transparency “watch the terminal” mode (private desk only)

Toggle: **Hide task titles** — show tool name + state only; strip project/command snippets.

### 5.3 Themes (chosen)

Only **Light** and **Dark**. Shared accents: electric blue `#4D83FF`, ice cyan `#65E5F2` on near-black / near-white surfaces. No extra named color packs in v1.

## 6. Status data flow

### 6.1 Priority

1. Discover a running local Clawd instance (localhost port, named pipe, or status file — probe at implementation time; do not invent a private API contract in this spec beyond “local, read-only session summary”).
2. Subscribe to or poll a normalized session list.
3. If Clawd is missing or unreadable, enable **fallback adapters** for **Claude Code** and **Codex** only (hooks, logs, or local state that can be read stably on Windows / WSL as discovered during implementation).

### 6.2 Session summary schema (logical)

Each session exposes at most:

- `id`
- `tool` (e.g. Claude Code, Codex, Cursor via Clawd)
- `title` (short; may be hidden)
- `state`: `running` | `waiting_approval` | `completed` | `failed` | `idle`
- `started_at` / elapsed (optional)
- `approval_kind` (optional short label, e.g. Bash) when waiting

**Forbidden:** full prompts, file contents, secrets, raw terminal buffers uploaded anywhere.

### 6.3 Empty / error states

- No sessions: card shows “未检测到 AI 会话”; if Clawd install is detected, offer a non-blocking hint to open Clawd
- Clawd present but unhealthy: toast/log once; try fallback adapters
- Shield still locks input and applies power policy even when status is empty

### 6.4 Approvals

Shield **only highlights** waiting approvals. No Allow/Deny controls in v1. User unlocks, then approves in Clawd or the agent.

## 7. Input locking

- Overlay windows are topmost, per-monitor, cover the full work area (and ideally beyond taskbar via appropriate Win32 styles)
- Mouse clicks and keystrokes do not reach underlying apps
- Exceptions: PIN field, Hello prompt orchestration, accessibility escapes documented in settings (e.g. emergency exit that still requires PIN/Hello — no silent bypass)
- Multi-monitor: locking any screen’s unlock control unlocks **all** monitors

## 8. Unlock

- Prefer **Windows Hello** when hardware/OS supports it
- Else **app PIN**, stored locally (OS-backed secret storage such as Credential Manager / DPAPI), independent from the Windows login password
- Unlock dismisses overlays immediately and restores input
- This unlock does **not** satisfy Windows secure-desktop authentication

## 9. Power and Windows auto-lock (critical)

### 9.1 Goals

Avoid the double-unlock problem: Windows idle lock appearing **on top of** the app shield.

### 9.2 Defaults

- **Keep awake: ON** while shield is active
- **Display always-on: OFF** by default (user enables when they must glance at the panel without the display blanking)

### 9.3 Behavior

While shield is active and keep-awake is on:

1. Continuously assert `SetThreadExecutionState` with system (and when display-on is enabled, display) requirements; refresh on a timer so the assertion does not expire
2. Take additional **best-effort** steps available to a normal user-mode app to reset or prevent **idle-triggered workstation lock** (exact APIs/settings verified during implementation; document what works on Windows 10/11 without admin)
3. On unlock or quit: clear execution-state assertions; do not leave the machine permanently awake
4. Lid close and explicit Sleep/Shutdown remain under OS control

### 9.4 Hard limits (document in UI)

Cannot fully prevent:

- User pressing `Win+L` / Start → Lock
- Machine inactivity limits or lock policies enforced by **Group Policy / MDM**
- Fast User Switch / secure desktop transitions initiated by the OS

If Windows lock still occurs: after the user unlocks Windows, if Away Shield was active, the shield remains until Away Shield unlock — acceptable; primary goal is stopping **idle** double-lock.

## 10. Architecture (implementation-oriented)

Suggested stack (final choice in implementation plan):

- **Tauri 2 + Rust** or **WinUI 3 / WPF** for a light native feel and acrylic; Electron acceptable if delivery speed wins, but prefer smaller idle footprint
- Tray + global hotkey via platform APIs
- Overlay: one layered window per monitor
- Status service process or async task: Clawd probe + adapters
- Settings in local JSON / app config; PIN in Credential Locker

Logical crates/modules:

- `shield-ui` — overlays, themes, cards
- `status-hub` — normalize Clawd + fallbacks
- `power-guard` — execution state + idle-lock mitigation
- `unlock` — Hello + PIN

## 11. Privacy & security

- All status collection and rendering are local
- No network calls required for core lock/status loop (updates/license later are out of v1 scope)
- Filter paths and secrets from titles before display
- “Hide task titles” for public spaces
- Clear statement in settings: this is not a replacement for Windows lock when a security boundary is required

## 12. Success criteria (v1)

1. User can lock with hotkey; all monitors show frost + center card within ~300ms perceived
2. With Clawd running and a waiting approval, center card shows waiting state without unlocking
3. Keyboard/mouse cannot type into the IDE while locked
4. With keep-awake on, machine does not idle-sleep during a 30+ minute agent run on a stock Windows 11 home settings profile
5. On the same stock profile, Windows **idle auto-lock does not appear** during an active shield session with keep-awake on (or residual cases are documented)
6. Hello or PIN unlock restores the desktop in one step
7. With Clawd quit, at least one of Claude Code / Codex still surfaces a running or waiting state via fallback

## 13. Open implementation probes (before coding adapters)

1. How Clawd on Desk exposes live sessions on Windows (port / pipe / file / MCP) — read-only
2. Claude Code / Codex Windows & WSL status surfaces usable without scraping private UI
3. Which user-mode APIs reliably delay workstation idle lock on Win10/11 without admin rights
4. Acrylic/Mica behavior on multi-monitor mixed DPI

## 14. Decisions log

| Topic | Decision |
| --- | --- |
| Priority | Lock-screen visibility of AI progress / approvals |
| Approvals on shield | Remind only; act after unlock |
| Status source | Prefer Clawd; fallback Claude Code + Codex |
| v1 scope | Progress + input block + keep-awake / optional display-on |
| Approach | Independent app + Clawd side-channel (Approach A) |
| Layout | Centered stage card |
| Default chrome | Acrylic frost |
| Themes | Light + Dark only |
| Repo | https://github.com/pfyangf/away-shield.git |
| vs OS lock | App-level shield like Slipout; aggressively prevent Windows **idle** auto-lock while active |
| Cursor cloud agents | Do not use (user standing order) |

## 15. Next step after approval

User reviews this spec. On approval, write an implementation plan (`writing-plans`), then implement in `pfyangf/away-shield` without Cursor cloud agents (local/Grok Bot tooling + GitHub).

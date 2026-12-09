[简体中文](README.md) | English

# Away Shield

Windows leave-desk shield for AI coding sessions.

Lock the keyboard and mouse behind a frosted multi-monitor overlay, keep the machine awake, and glance at live agent progress (approvals included) — without replacing the Windows sign-in lock screen.

Complements [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk): Clawd stays the session pet; Away Shield is the overlay you enable when you step away.

> Status: **v0.1.0-dev** on `feat/v1-implementation` (Tauri 2 + Rust). Windows desktop QA is still pending — see [manual QA](docs/design/manual-qa.md).

## Install (development)

Prerequisites:

- Windows 10 / 11 (shipped target)
- Node.js 20+
- Rust **1.92+** (required by Tauri 2.13+)
- [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS (WebView2 on Windows)

```bash
git clone https://github.com/pfyangf/away-shield.git
cd away-shield
npm install
npm run tauri dev          # run the app (Windows)
npm run build              # webview only
npm run typecheck && npm test
cd src-tauri && cargo test # domain / adapter unit tests (any OS)
```

There is no signed installer yet; use `npm run tauri build` on Windows to produce a local bundle.

## Usage

1. Open the control panel (first launch, or tray → **Open control panel**).
2. Set an **app PIN** (required before lock).
3. Lock via:
   - Control panel **Lock**
   - Tray → **Lock**
   - Global hotkey **Win+Shift+L** (configurable; stored as `Super+Shift+L`)
4. While locked: frosted overlays cover every monitor; the primary shows the stage card + PIN pad. Enter the PIN to unlock.
5. Tray toggles: **Keep awake**, **Display always on**, **Hide task titles**, **Theme** (Dark / Light). Closing the main window hides to the tray; **Quit** exits.

Settings persist to the app config dir as `settings.json` (on Windows: `%APPDATA%\com.pulsar.away-shield\settings.json`).

> **Known limitation (locked input sink):** blocking keyboard/mouse from apps behind the shield relies on the primary overlay holding focus. If another window steals focus, input may leak to the desktop app underneath. Unverified on real Windows hardware (manual QA #2) — tracked in [issue #2](https://github.com/pfyangf/away-shield/issues/2).

## Privacy

- **Local-only.** Away Shield does not send session data, screenshots, or PINs to any network service.
- Status is read from local sources only (optional Clawd HTTP on localhost, or local Claude Code / Codex status files).
- The app PIN is hashed with **Argon2id** and stored in Windows Credential Manager (`AwayShield/AppPin`), never in cleartext in `settings.json`.
- **Hide task titles** strips project/task titles from the overlay card (tool name only).

## Status sources

| Priority | Source | Notes |
| --- | --- | --- |
| 1 | **Clawd on Desk** (optional) | Richest session list when healthy; empty healthy list does **not** fall through |
| 2 | Claude Code | Local fallback when Clawd is unhealthy / missing |
| 3 | Codex | Local fallback |
| — | none | Overlay still locks; card shows “no session” |

Clawd is optional. Without it, configure a Claude Code status file for manual QA (`AWAY_SHIELD_CLAUDE_STATUS_FILE`) or rely on discovered local dumps.

## OS lock limitations

Away Shield is an **app-level** shield, not a replacement for the Windows sign-in lock:

- `Win+L` / Start → Lock always wins.
- Group Policy / MDM inactivity lock (`InactivityTimeoutSecs`) can still lock an idle session; Away Shield does not change it (needs admin).
- Keep-awake uses user-mode APIs only (`SetThreadExecutionState`, `PowerCreateRequest`, session-only screensaver disable, best-effort idle mouse nudge). See the Power section below.
- Modern Standby is not addressed in v1.

## Unlock

- **App PIN** — supported v1 unlock path (Argon2id + Credential Manager on Windows). New PINs must be at least 4 characters; enforced by the backend (`hash_pin`) as well as the UI.
- **Windows Hello** — **deferred** until desktop HWND interop is verified on a real device: [issue #1](https://github.com/pfyangf/away-shield/issues/1). PIN remains the only supported unlock method until that issue closes.

## Docs

| Doc | Description |
| --- | --- |
| [Design v1](docs/design/v1.md) | Product goals, UI, status sources, unlock / power, and non-goals |
| [Implementation plan v1](docs/plans/2026-12-08-v1-implementation.md) | Task-by-task build plan (Tauri 2 + Rust) |
| [Manual QA (Windows)](docs/design/manual-qa.md) | Overlay / tray / hotkey / PIN checklist (**results pending**) |

## Layout

```
away-shield/
├── README.md
├── index.html
├── package.json
├── vite.config.ts
├── docs/design/   # v1.md, manual-qa.md
├── docs/plans/
├── src/           # webview UI (TypeScript)
└── src-tauri/     # Rust core (`away_shield_lib`)
    ├── src/
    │   ├── lib.rs     # commands + tray/hotkey wiring
    │   ├── domain/    # session + settings + settings_store
    │   ├── status/    # Clawd-first hub + fallbacks
    │   ├── power/     # keep-awake + idle-lock mitigation
    │   ├── unlock/    # PIN (+ deferred Hello)
    │   ├── shield/    # multi-monitor overlays
    │   ├── tray.rs
    │   └── hotkey.rs
    └── tests/
```

## Power: keep awake and idle auto-lock

While the shield is active with keep-awake on (default), Away Shield uses only user-mode Windows APIs that need no admin rights:

- `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED [| ES_DISPLAY_REQUIRED])`, re-asserted every 30 s by a dedicated worker thread. Add `ES_DISPLAY_REQUIRED` only when "display always-on" is enabled (default off).
- `PowerCreateRequest` / `PowerSetRequest`: a process-wide backstop with the same meaning (check it with `powercfg /requests`).
- `SystemParametersInfo(SPI_SETSCREENSAVEACTIVE)`: turns off the screen saver for this session only, so a screen saver set to "on resume, display logon screen" cannot lock the PC. The previous setting is restored on unlock or quit. If the process is killed, that session-only change lasts until sign-out.
- `SendInput` relative mouse moves of `+1` px then `-1` px: on the 30 s refresh while keep-awake is active (including with display-on off), if there has been no input for 60 s or more. Non-zero moves are used because Windows ignores zero-delta relative moves; the pair nets to no pointer movement. This is a best-effort attempt to reset the last-input tick behind screensaver / idle sign-in. Side effect: injected input can also reset the display idle timer, so the screen may stay lit longer than the user's display timeout even when "display always-on" is off. Away Shield does not add `ES_DISPLAY_REQUIRED` for this.

Known limits: `Win+L` / Start → Lock always wins. Group Policy / MDM "Interactive logon: Machine inactivity limit" (`InactivityTimeoutSecs`) can still lock an idle session, and changing it needs admin, so Away Shield does not touch it. Modern Standby behaviour is not addressed in v1. These Windows paths have been cross-compiled only and still need the manual Windows check.

## Unlock: app PIN + Windows Hello

Away Shield unlock is **app-level** (it does not replace the Windows sign-in lock screen).

- **App PIN (production-ready v1 unlock path):** hashed with **Argon2id** (`argon2` crate, PHC string). Never stored in cleartext. On Windows the hash is persisted via **Credential Manager** (`CredWrite` / `CredRead`, `CRED_TYPE_GENERIC`, target `AwayShield/AppPin`); Credential Manager encrypts the blob with the user logon secret (DPAPI). Tests and non-Windows builds use an in-memory store.
- **Windows Hello — deferred:** `UnlockService::try_hello_for_window(owner_hwnd)` checks `UserConsentVerifier` availability and requests verification (message: "Unlock Away Shield") through the `windows` crate. When an owner HWND is passed (e.g. the shield overlay), it uses the desktop interop `IUserConsentVerifierInterop::RequestVerificationForWindowAsync` (Windows 11 build 22000+) so the prompt is owned by that window. If the interop is unavailable or fails, or the HWND is invalid, it returns `Ok(false)` and the UI falls back to PIN; it does **not** open an unowned prompt that could land behind the topmost overlays. `try_hello()` (no owner) uses the static UWP-style `RequestVerificationAsync` as best-effort. On non-Windows hosts both return `Ok(false)`.
- **No UI freeze:** Hello waits are bounded (completion handler + timeout: 10 s availability, 120 s prompt; timeout → `Ok(false)`), and `spawn_hello_verification(owner_hwnd)` runs the flow on a worker thread and returns a receiver. UI callers should use the worker path.

### Hello status: deferred

**Windows Hello is deferred for v1** until the desktop HWND interop is verified and the prompt is tested on a real Windows device: [#1 — Windows Hello unlock deferred](https://github.com/pfyangf/away-shield/issues/1). Until that issue is closed, PIN is the only supported unlock method; Hello is a compiled, best-effort entry point (progressive enhancement), not a supported feature.

## License

Not chosen yet.

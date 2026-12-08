# Away Shield

Windows leave-desk shield for AI coding sessions.

Lock the keyboard and mouse, keep the machine awake, and glance at live agent progress (approvals included) through a frosted overlay — without replacing the Windows sign-in lock screen.

Complements [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk): Clawd stays the session pet; Away Shield is the overlay you enable when you step away.

> Status: **in progress**. v1 implementation is underway on the `feat/v1-implementation` branch (Tauri 2 + Rust scaffold and session focus rules landed).

## Docs

| Doc | Description |
| --- | --- |
| [Design v1](docs/design/v1.md) | Product goals, UI, status sources, unlock / power, and non-goals |
| [Implementation plan v1](docs/plans/2026-12-08-v1-implementation.md) | Task-by-task build plan (Tauri 2 + Rust) |
| [Manual QA (Windows)](docs/design/manual-qa.md) | Overlay / PIN / theme checklist (results pending) |

## Layout

```
away-shield/
├── README.md
├── index.html              # webview entry
├── package.json            # npm scripts: dev / build / tauri
├── vite.config.ts
├── tsconfig.json
├── docs/
│   ├── design/v1.md
│   └── plans/
├── src/                    # webview UI (TypeScript)
│   ├── main.ts
│   ├── App.ts
│   ├── StageCard.ts / PinPad.ts / focus.ts
│   └── styles.css
└── src-tauri/              # Rust core (library crate `away_shield_lib`)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/
    ├── icons/
    ├── src/
    │   ├── lib.rs          # Tauri commands: lock / unlock_pin / status / settings
    │   ├── main.rs
    │   ├── domain/         # session + settings types, focus rules
    │   ├── status/         # Clawd-first hub + fallbacks
    │   ├── power/          # keep-awake + idle-lock mitigation
    │   ├── unlock/         # PIN (+ deferred Hello)
    │   └── shield/         # multi-monitor overlay windows
    └── tests/              # Rust integration tests
```

## Development

Prerequisites: Node.js 20+, Rust 1.92+ (required by Tauri 2.13+), and on Linux the [Tauri prerequisites](https://tauri.app/start/prerequisites/). The shipped app targets Windows 10/11.

```bash
npm install
npm run tauri dev     # run the app (Windows)
npm run build         # build the webview
cd src-tauri && cargo test   # domain unit / integration tests (any OS)
```

## Requirements (target)

- Windows 10 / 11
- Optional: [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk) for richest session status
- Fallback targets without Clawd: Claude Code, Codex

## License

Not chosen yet.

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
- **No UI freeze:** Hello waits are bounded (completion handler + timeout: 10 s availability, 120 s prompt; timeout → `Ok(false)`), and `spawn_hello_verification(owner_hwnd)` runs the flow on a worker thread and returns a receiver. UI callers (Task 7) should use the worker path.

### Hello status: deferred

**Windows Hello is deferred for v1** until the desktop HWND interop is verified and the prompt is tested on a real Windows device: [#1 — Windows Hello unlock deferred](https://github.com/pfyangf/away-shield/issues/1). Until that issue is closed, PIN is the only supported unlock method; Hello is a compiled, best-effort entry point (progressive enhancement), not a supported feature. Manual checklist for closing the issue:

1. Enroll Windows Hello (PIN / face / fingerprint) for the current user on Windows 11 (build 22000+).
2. Set an Away Shield app PIN, lock the shield, tap Hello with the overlay HWND passed — the system consent UI should appear **above** the topmost overlays and take focus.
3. Confirm success unlocks all overlays; cancel / unavailable / timeout falls back to the PIN pad without freezing it or crashing.
4. Confirm Credential Manager shows `AwayShield/AppPin` after setting a PIN, and that a wrong PIN is rejected.

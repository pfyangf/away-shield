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
│   └── styles.css
└── src-tauri/              # Rust core (library crate `away_shield_lib`)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/
    ├── icons/
    ├── src/
    │   ├── lib.rs
    │   ├── main.rs
    │   └── domain/         # session + settings types, focus rules
    └── tests/              # Rust integration tests (session_focus)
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

- **App PIN:** hashed with **Argon2id** (`argon2` crate, PHC string). Never stored in cleartext. On Windows the hash is persisted via **Credential Manager** (`CredWrite` / `CredRead`, `CRED_TYPE_GENERIC`, target `AwayShield/AppPin`); Credential Manager encrypts the blob with the user logon secret (DPAPI). Tests and non-Windows builds use an in-memory store.
- **Windows Hello:** `UnlockService::try_hello` calls `UserConsentVerifier::CheckAvailabilityAsync` then `RequestVerificationAsync` (message: "Unlock Away Shield") through the `windows` crate. On non-Windows hosts it returns `Ok(false)`.

### Hello readiness (progressive enhancement)

The Hello call path is compiled into Windows builds, but **this Linux CI environment cannot exercise a real Hello prompt**. Until a Windows 10/11 machine with Hello enrolled confirms the prompt and `Verified` result, treat Hello as **compiled entry-point / progressive enhancement** and rely on the PIN path for unlock. Manual checklist:

1. Enroll Windows Hello (PIN / face / fingerprint) for the current user.
2. Set an Away Shield app PIN, lock the shield, tap Hello — the system consent UI should appear.
3. Confirm success unlocks all overlays; cancel / unavailable falls back to the PIN pad without crashing.
4. Confirm Credential Manager shows `AwayShield/AppPin` after setting a PIN, and that a wrong PIN is rejected.

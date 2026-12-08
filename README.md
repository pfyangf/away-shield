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

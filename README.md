# Away Shield

Windows leave-desk shield for AI coding sessions.

Lock the keyboard and mouse, keep the machine awake, and glance at live agent progress (approvals included) through a frosted overlay — without replacing the Windows sign-in lock screen.

Complements [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk): Clawd stays the session pet; Away Shield is the overlay you enable when you step away.

> Status: **design only**. Implementation has not started.

## Docs

| Doc | Description |
| --- | --- |
| [Design v1](docs/design/v1.md) | Product goals, UI, status sources, unlock / power, and non-goals |
| [Implementation plan v1](docs/plans/2026-12-08-v1-implementation.md) | Task-by-task build plan (Tauri 2 + Rust) |

## Planned layout

```
away-shield/
├── README.md
├── docs/
│   ├── design/v1.md
│   └── plans/
├── src/                 # webview UI (created during implementation)
└── src-tauri/           # Rust core (created during implementation)
```

## Requirements (target)

- Windows 10 / 11
- Optional: [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk) for richest session status
- Fallback targets without Clawd: Claude Code, Codex

## License

Not chosen yet.

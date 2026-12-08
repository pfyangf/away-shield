# Away Shield — Manual QA checklist (Windows)

Date opened: 2026-12-08  
Branch: `feat/v1-implementation`  
Environment for automated work: Linux CI / box (cross-compile only). **All items below are pending** until run on a real Windows 10/11 machine.

## Task 7 — Shield overlay + stage card

| # | Check | Result | Notes |
| --- | --- | --- | --- |
| 1 | Lock (control panel button; later tray/hotkey) covers **all** connected monitors with always-on-top overlays | pending | |
| 2 | Cannot type into Notepad (or IDE) behind the overlay; pointer clicks do not reach desktop apps | pending | |
| 3 | A `waiting_approval` session owns the centered stage card with amber high-contrast treatment | pending | Use Clawd or a fallback status file |
| 4 | **Hide task titles** strips title text (tool name only) | pending | Toggle in control panel before lock |
| 5 | Correct **PIN** unlocks and tears down every monitor overlay; wrong PIN stays locked | pending | Hello deferred — issue #1 |
| 6 | Light / Dark theme switch updates overlay chrome | pending | |
| 7 | Frost chrome default: desktop faintly visible, code unreadable | pending | |
| 8 | Keep-awake on lock; power assertions clear on unlock (`powercfg /requests`) | pending | |
| 9 | Secondary monitors show frost sinks without a second PIN pad (unlock from primary is enough) | pending | |

## How to exercise status without Clawd

```bat
set AWAY_SHIELD_CLAUDE_STATUS_FILE=C:\path\to\claude_hook_sample.json
```

Copy `src-tauri/tests/fixtures/claude_hook_sample.json` (or Clawd sample) and include a `waiting_permission` / `waiting_approval` session.

## Out of scope here

- Tray menu / global hotkey — Task 8
- Windows Hello — deferred ([issue #1](https://github.com/pfyangf/away-shield/issues/1))

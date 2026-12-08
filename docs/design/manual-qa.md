# Away Shield — Manual QA checklist (Windows)

Date opened: 2026-12-08  
Branch: `feat/v1-implementation`  
Environment for automated work: Linux CI / box (cross-compile only). **All items below are pending** until run on a real Windows 10/11 machine.

## Task 7 — Shield overlay + stage card

| # | Check | Result | Notes |
| --- | --- | --- | --- |
| 1 | Lock (control panel button; tray / hotkey) covers **all** connected monitors with always-on-top overlays | pending | |
| 2 | Cannot type into Notepad (or IDE) behind the overlay; pointer clicks do not reach desktop apps | pending | CloseRequested while locked should refuse overlay dismiss. **Known risk ([issue #2](https://github.com/pfyangf/away-shield/issues/2)):** input blocking relies on the primary overlay holding focus; also try alt-tab / notification focus steal / clicking a secondary sink. |
| 3 | A `waiting_approval` session owns the centered stage card with amber high-contrast treatment | pending | Use Clawd or a fallback status file |
| 4 | **Hide task titles** strips title text (tool name only) | pending | Toggle in control panel or tray before lock |
| 5 | Correct **PIN** unlocks and tears down every monitor overlay; wrong PIN stays locked | pending | Hello deferred — issue #1. Lock refused until PIN is set in control panel |
| 6 | Light / Dark theme switch updates overlay chrome | pending | Tray Theme submenu + control panel |
| 7 | Frost chrome default: desktop faintly visible, code unreadable (OS **Acrylic** via Tauri effects) | pending | CSS tint alone is not enough; confirm acrylic on Win10/11. Overlay builders now set `.shadow(false)` so the window shadow cannot suppress Acrylic. |
| 8 | Keep-awake on lock; power assertions clear on unlock (`powercfg /requests`) | pending | Failed lock must not leave keep-awake on |
| 9 | Secondary monitors show frost sinks without a second PIN pad (unlock from primary is enough) | pending | **Accepted for v1**: PIN pad is primary-monitor only; secondary monitors are blank input sinks. Sit at / focus the primary to unlock, or use the keyboard once the primary overlay holds focus. |

### v1 design notes (accepted)

- **Primary-only PIN pad**: sinks stay blank frost. Revisit multi-monitor PIN pads only if manual QA shows unlock is hard from a secondary seat.
- **Async lock/unlock commands**: required on Windows to avoid WebView2 create/close deadlocks from sync IPC.

## Task 8 — Tray, hotkey, settings persistence

| # | Check | Result | Notes |
| --- | --- | --- | --- |
| 10 | Tray icon present; menu shows Lock, Keep awake, Display always on, Hide task titles, Theme, Open control panel, Quit | pending | |
| 11 | Tray **Lock** and hotkey **Win+Shift+L** arm the shield (same PIN gate as control panel) | pending | Without PIN, control panel should surface |
| 12 | Closing the main window hides to tray (does not quit); **Quit** from tray exits and clears power | pending | |
| 13 | Settings survive restart (`%APPDATA%\com.pulsar.away-shield\settings.json`) | pending | |
| 14 | Tray toggles stay in sync with the control panel (`settings-changed`) | pending | |

## How to exercise status without Clawd

```bat
set AWAY_SHIELD_CLAUDE_STATUS_FILE=C:\path\to\claude_hook_sample.json
```

Copy `src-tauri/tests/fixtures/claude_hook_sample.json` (or Clawd sample) and include a `waiting_permission` / `waiting_approval` session.

## Out of scope / deferred

- Windows Hello — deferred ([issue #1](https://github.com/pfyangf/away-shield/issues/1))
- Finishing this checklist on a real Windows device (left pending for device QA)

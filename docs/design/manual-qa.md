# Away Shield — Manual QA checklist (Windows)

Date opened: 2026-12-08  
Branch: `feat/v1-implementation`  
Environment for automated work: Linux CI / box (cross-compile only). **All items below are pending** until run on a real Windows 10/11 machine.

This checklist keeps the original 14 checks (items 1–9 = Task 7, items 10–14 = Task 8). Each item is expanded into **前置条件 / 操作步骤 / 预期结果 / 结果栏** so it can be followed step by step on Windows 10/11. The check wording is unchanged from the original; the steps only spell out how to exercise it.

## 结果栏 / tags

- **结果栏** is left blank for the device run. Fill in exactly one of: **通过** / **不通过** / **阻塞**. Use **阻塞** when the item cannot be judged (e.g. prerequisite missing, or it waits on an open issue) and say why in the notes.
- **[#2]** = depends on [issue #2](https://github.com/pfyangf/away-shield/issues/2) (input blocking relies on the primary overlay holding focus; backend fix in progress). Run the item anyway and record what happens, but it cannot be signed off as 通过 while #2 is open.
- **[Hello #1]** = touches Windows Hello, which is deferred ([issue #1](https://github.com/pfyangf/away-shield/issues/1)). **v1 is accepted with the app PIN**; do not fail an item because Hello is missing.

| # | Dependency / note |
| --- | --- |
| 2 | **[#2]** input interception depends on focus |
| 5 | **[Hello #1]** accept with PIN |
| 9 | Partial **[#2]**: sink click / focus on a secondary monitor can also make input leak (per issue #2); the "no second PIN pad" check itself is not affected |

## Before you start (common setup)

1. **Build / run** on the Windows 10/11 test machine, from the repo root on `feat/v1-implementation` @ `5873ee5` (`v0.1.0-dev`):
   - Dev run: `npm install` then `npm run tauri dev`
   - Or a local bundle: `npm run tauri build`, then start the produced `away-shield.exe`.
   - For env-var tests below, start the app **from the same terminal** where the variables were set.
2. **Hardware**: one run on a single monitor; items 1, 2, 9 need a **second monitor** connected (extend mode, not duplicate).
3. **Background app**: open Notepad (or an IDE) with the cursor in the text area before locking.
4. **PIN**: open the control panel, enter a 4+ digit PIN in "Set app PIN (required before lock)" → **Save PIN**. The overlay PIN pad is numeric (keys `0–9`, `⌫`, `OK`; physical number keys / Enter also work when the overlay has focus).
5. **Admin terminal** for power checks: open PowerShell / cmd **as administrator** (needed for `powercfg /requests`).
6. **Record** Windows version/build (Win10 or Win11), number of monitors and scaling for each run.

### Exercising status without Clawd (status file)

The stage card polls status about once per second, so the file can be edited while locked.

Preferred: point the **Clawd** override at a snapshot (Clawd is authoritative whenever it answers):

```bat
set AWAY_SHIELD_CLAWD_STATUS_FILE=C:\path\to\clawd_status_sample.json
npm run tauri dev
```

(PowerShell: `$env:AWAY_SHIELD_CLAWD_STATUS_FILE="C:\path\to\clawd_status_sample.json"`)

Alternative: the Claude Code fallback file via `AWAY_SHIELD_CLAUDE_STATUS_FILE` (same format; Codex: `AWAY_SHIELD_CODEX_STATUS_FILE`).

- Copy `src-tauri/tests/fixtures/clawd_status_sample.json` or `src-tauri/tests/fixtures/claude_hook_sample.json`. Both already contain a `waiting_permission` session (mapped to `waiting_approval`).
- Caveat: if `AWAY_SHIELD_CLAWD_STATUS_FILE` is unset and Clawd on Desk is **running** (`%USERPROFILE%\.clawd\runtime.json` present and `/state` healthy), Clawd counts as healthy with an **empty** session list, and the fallback file is **not** used. In that case either use the Clawd override above or quit Clawd before the status checks. The card footer `Source: clawd | fallback | none` tells you which source answered.

## Task 7 — Shield overlay + stage card

### 1. Lock (control panel button; tray / hotkey) covers **all** connected monitors with always-on-top overlays

- **前置条件**: App running; PIN set; two monitors in extend mode; Notepad and a few other windows open on both monitors; taskbar visible.
- **操作步骤**:
  1. Lock via control panel **Lock**. Check both monitors. Unlock with the PIN.
  2. Lock via tray → **Lock**. Check both monitors. Unlock.
  3. Lock via **Win+Shift+L**. Check both monitors. Unlock.
- **预期结果**: Each time, every connected monitor is covered by a frost overlay up to the screen edges, including the taskbar area; the overlays stay on top of other windows (no underlying window shows above them); the control panel window is hidden while locked. Note: perceived time to cover (target ~300 ms, design §12) if noticeably slow.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 2. Cannot type into Notepad (or IDE) behind the overlay; pointer clicks do not reach desktop apps — **[#2]**

- **前置条件**: PIN set; Notepad (or IDE) open behind; two monitors if available. Issue #2 status recorded (open / fixed).
- **操作步骤**:
  1. Lock. Type letters on the keyboard; check Notepad afterwards.
  2. Click with the mouse on places where Notepad / desktop icons / taskbar are underneath.
  3. Press **Alt+Tab**, **Win+D**, **Alt+F4**, **Esc**; also trigger a Windows notification/toast if possible.
  4. On a secondary monitor, click the frost sink; then type.
  5. After each focus-steal attempt, type again and check whether the text landed in Notepad / IDE.
- **预期结果**: No keystrokes or clicks reach Notepad / IDE / desktop; overlays are not dismissed (the overlay close request is refused while locked). **Known risk (issue #2):** blocking relies on the primary overlay holding focus; if focus is lost (alt-tab, notification, click on a secondary sink), input may leak. Record each sub-step separately.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注（逐个子步骤记录泄漏情况）：

### 3. A `waiting_approval` session owns the centered stage card with amber high-contrast treatment

- **前置条件**: Status file configured as in "Exercising status without Clawd", containing one `waiting_permission` / `waiting_approval` session and at least one newer `running` session (e.g. `claude_hook_sample.json`); PIN set.
- **操作步骤**:
  1. Start the app from the terminal with the env var set; lock.
  2. Look at the centered card on the primary monitor; check the footer `Source:`.
  3. While locked, edit the status file so the waiting session becomes `running`; wait ~2 s.
- **预期结果**: The waiting session owns the center card even if another session started later; amber treatment (amber border/badge, badge text "Needs approval"), approval kind shown (e.g. "Bash"); "N other sessions running" line when applicable; **no** Allow/Deny buttons. After step 3 the card switches to the most recently active running session. With no sessions, the card shows "未检测到 AI 会话" (badge "No session").
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 4. **Hide task titles** strips title text (tool name only)

- **前置条件**: Status file with a session that has a title (e.g. "fix wake controller", agent `claude-code`); PIN set; "Hide task titles" off.
- **操作步骤**:
  1. Lock with the toggle off: note card title and tool line.
  2. Unlock. Turn on **Hide task titles** (control panel checkbox or tray menu). Lock again.
  3. Unlock. Turn it off again via the other entry point (tray vs control panel) and lock again.
- **预期结果**: Off: card title shows the task title, tool name line below. On: title text is replaced by the tool name (e.g. "Claude Code") and the separate tool line is hidden; state badge / approval kind still shown.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 5. Correct **PIN** unlocks and tears down every monitor overlay; wrong PIN stays locked — **[Hello #1]**

- **前置条件**: Two monitors; start with **no PIN set** if possible (fresh Credential Manager entry `AwayShield/AppPin`), otherwise note that a PIN already exists.
- **操作步骤**:
  1. With no PIN set: try control panel **Lock**, tray **Lock**, **Win+Shift+L**.
  2. In the control panel, try saving a 3-character PIN, then save a 4+ digit PIN.
  3. Lock. On the primary overlay PIN pad (bottom-right), enter a wrong 4+ digit PIN → **OK**.
  4. Enter fewer than 4 digits → **OK**.
  5. Enter the correct PIN → **OK** (or Enter).
- **预期结果**: Step 1: lock refused; control panel shows "Set an app PIN before locking" (tray/hotkey surface the control panel). Step 2: 3-character PIN rejected ("PIN must be at least 4 digits"); 4+ saved. Step 3: "Wrong PIN", all overlays stay. Step 4: "PIN must be at least 4 digits", stays locked. Step 5: all monitor overlays disappear and the desktop/control panel returns. **Hello deferred (issue #1): v1 is accepted with PIN only** — no Hello prompt is expected.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 6. Light / Dark theme switch updates overlay chrome

- **前置条件**: PIN set; default theme Dark.
- **操作步骤**:
  1. Lock with Dark; note overlay chrome. Unlock.
  2. Tray → **Theme** → **Light**. Lock; note overlay chrome. Unlock.
  3. Control panel **Theme** select → **Dark**. Lock; note overlay chrome. Unlock.
- **预期结果**: Overlay chrome (tint, card, PIN pad) switches between dark and light; only Light and Dark are offered; tray and control panel agree on the current theme.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 7. Frost chrome default: desktop faintly visible, code unreadable (OS **Acrylic** via Tauri effects)

- **前置条件**: PIN set; control panel **Chrome** = `frost` (default); a window with readable code/text (IDE or Notepad) open on each monitor; note whether Windows "Transparency effects" is on (Settings → Personalization → Colors).
- **操作步骤**:
  1. Lock. Look at the code/text area behind the overlay on the primary and secondary monitors.
  2. Optionally compare with Chrome = `wallpaper` and `transparent` (set before locking).
- **预期结果**: Frost: desktop silhouettes faintly visible, but code/text behind is unreadable and visibly blurred by **OS Acrylic** — a plain CSS tint without blur does not count. Overlay windows are built with `.shadow(false)` so the window shadow cannot suppress Acrylic. Record Win10 vs Win11 separately.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 8. Keep-awake on lock; power assertions clear on unlock (`powercfg /requests`)

- **前置条件**: Admin PowerShell/cmd open; PIN set; **Keep awake** on (default), **Display always on** off (default).
- **操作步骤**:
  1. Unlocked: run `powercfg /requests` (baseline).
  2. Lock. Run `powercfg /requests`.
  3. Unlock with PIN. Run `powercfg /requests`.
  4. Lock again, turn **Display always on** on (tray or control panel), run `powercfg /requests`; unlock.
  5. Set **Keep awake** off, lock, run `powercfg /requests`; unlock and restore Keep awake on.
- **预期结果**: Step 2: an Away Shield (`away-shield.exe`) request appears under SYSTEM (and EXECUTION as applicable). Step 3: it is gone. Step 4: DISPLAY request added while Display always on is enabled. Step 5: no Away Shield request while Keep awake is off. A failed lock must not leave keep-awake on.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 9. Secondary monitors show frost sinks without a second PIN pad (unlock from primary is enough) — partial **[#2]**

- **前置条件**: Two or more monitors; PIN set.
- **操作步骤**:
  1. Lock. Look at each secondary monitor.
  2. From the primary monitor's PIN pad, enter the correct PIN.
  3. (Observation for #2) Click on a secondary sink and type.
- **预期结果**: Secondary monitors show blank frost sinks with **no** PIN pad and no stage card; unlocking from the primary removes the overlays on **all** monitors. **Accepted for v1**: PIN pad is primary-monitor only; secondary monitors are blank input sinks. Sit at / focus the primary to unlock, or use the keyboard once the primary overlay holds focus. Step 3: if input leaks, record under issue #2.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### v1 design notes (accepted)

- **Primary-only PIN pad**: sinks stay blank frost. Revisit multi-monitor PIN pads only if manual QA shows unlock is hard from a secondary seat.
- **Async lock/unlock commands**: required on Windows to avoid WebView2 create/close deadlocks from sync IPC.

## Task 8 — Tray, hotkey, settings persistence

### 10. Tray icon present; menu shows Lock, Keep awake, Display always on, Hide task titles, Theme, Open control panel, Quit

- **前置条件**: App running (unlocked).
- **操作步骤**:
  1. Find the Away Shield icon in the notification area (may be under the "^" overflow).
  2. Right-click it; list the menu entries in order. Open the **Theme** submenu.
- **预期结果**: Icon present (tooltip "Away Shield"). Menu order: **Lock** — separator — **Keep awake**, **Display always on**, **Hide task titles**, **Theme** (submenu: **Dark**, **Light**) — separator — **Open control panel**, **Quit**. The three toggles and the current theme show check marks matching settings (defaults: Keep awake ✓, Display always on ✗, Hide task titles ✗, Theme Dark ✓).
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 11. Tray **Lock** and hotkey **Win+Shift+L** arm the shield (same PIN gate as control panel)

- **前置条件**: Two sub-cases: (a) no PIN set, (b) PIN set. No other app should own Win+Shift+L.
- **操作步骤**:
  1. (a) Tray → **Lock**; then press **Win+Shift+L**.
  2. Set a PIN.
  3. (b) Tray → **Lock**; unlock. Press **Win+Shift+L**; unlock.
- **预期结果**: (a) No overlays; the control panel is surfaced with the message to set a PIN before locking. (b) Both tray Lock and Win+Shift+L show the overlays on all monitors, same as control panel Lock.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 12. Closing the main window hides to tray (does not quit); **Quit** from tray exits and clears power

- **前置条件**: App running; admin terminal for `powercfg /requests`; PIN set.
- **操作步骤**:
  1. Click the control panel window's **X**. Check the tray icon and Task Manager (Details: `away-shield.exe`).
  2. Tray → **Open control panel** (or left-click the tray icon).
  3. Lock, so keep-awake is active; confirm an Away Shield request with `powercfg /requests`.
  4. Tray → **Quit**. Check Task Manager and `powercfg /requests`.
- **预期结果**: Step 1: window hidden, process still running, tray icon still present. Step 2: control panel shown again. Step 4: process exits, overlays gone, Away Shield power request cleared.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 13. Settings survive restart (`%APPDATA%\com.pulsar.away-shield\settings.json`)

- **前置条件**: App running; PIN set.
- **操作步骤**:
  1. Change settings to non-defaults: Keep awake off, Display always on on, Hide task titles on, Theme Light (tray or control panel).
  2. Open `%APPDATA%\com.pulsar.away-shield\settings.json` in Notepad and check the values.
  3. Tray → **Quit**, start the app again. Check tray marks and control panel.
- **预期结果**: File contains `keep_awake: false`, `display_on: true`, `hide_titles: true`, `theme: "light"` (plus `chrome`, `hotkey`, default hotkey `"Super+Shift+L"`). After restart the tray and control panel show the same values. The PIN still works after restart (stored in Credential Manager, not in this file).
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 14. Tray toggles stay in sync with the control panel (`settings-changed`)

- **前置条件**: App running, unlocked, control panel visible.
- **操作步骤**:
  1. Tray → toggle **Keep awake**, **Display always on**, **Hide task titles**, and **Theme** → Light / Dark one by one; watch the control panel.
  2. Change the same controls in the control panel; open the tray menu and check the marks.
  3. Change a tray toggle, then change a different control in the control panel; check neither change is lost (file in item 13).
- **预期结果**: Control panel checkboxes / Theme select update immediately after tray changes, and tray check marks update after control panel changes; no stale or overwritten values.
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

## Out of scope / deferred

- Windows Hello — deferred ([issue #1](https://github.com/pfyangf/away-shield/issues/1)); v1 unlock is the app PIN.
- Input sink independent of focus — [issue #2](https://github.com/pfyangf/away-shield/issues/2).
- Finishing this checklist on a real Windows device (left pending for device QA)

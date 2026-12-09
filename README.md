简体中文 | [English](README.en.md)

# Away Shield

面向 AI 编程会话的 Windows 离席护罩。

用一层磨砂多显示器遮罩锁住键盘和鼠标，让机器保持唤醒，并能一眼查看实时 agent 进度（包括审批）——同时不替代 Windows 登录锁屏。

与 [Clawd on Desk](https://github.com/rullerzhou-afk/clawd-on-desk) 互补：Clawd 仍是会话桌宠；Away Shield 是你离开座位时启用的遮罩。

> 状态：`feat/v1-implementation` 上的 **v0.1.0-dev**（Tauri 2 + Rust）。Windows 桌面 QA 仍待完成 — 见 [手工 QA](docs/design/manual-qa.md)。

## 安装（开发）

前置条件：

- Windows 10 / 11（发布目标）
- Node.js 20+
- Rust **1.92+**（Tauri 2.13+ 要求）
- 适用于你的操作系统的 [Tauri 前置条件](https://tauri.app/start/prerequisites/)（Windows 上为 WebView2）

```bash
git clone https://github.com/pfyangf/away-shield.git
cd away-shield
npm install
npm run tauri dev          # run the app (Windows)
npm run build              # webview only
npm run typecheck && npm test
cd src-tauri && cargo test # domain / adapter unit tests (any OS)
```

目前还没有已签名的安装程序；在 Windows 上使用 `npm run tauri build` 生成本地安装包。

## 使用

1. 打开控制面板（首次启动，或托盘 → **Open control panel**（打开控制面板））。
2. 设置一个**应用 PIN**（锁定前必须设置）。
3. 通过以下方式锁定：
   - 控制面板 **Lock**（锁定）
   - 托盘 → **Lock**（锁定）
   - 全局快捷键 **Win+Shift+L**（可配置；存储为 `Super+Shift+L`）
4. 锁定期间：磨砂遮罩覆盖每台显示器；主显示器显示舞台卡片 + PIN 键盘。输入 PIN 即可解锁。
5. 托盘开关：**Keep awake**（保持唤醒）、**Display always on**（显示器常亮）、**Hide task titles**（隐藏任务标题）、**Theme**（主题）（Dark（深色）/ Light（浅色））。关闭主窗口会隐藏到托盘；**Quit**（退出）会退出程序。

设置持久化到应用配置目录中的 `settings.json`（在 Windows 上为 `%APPDATA%\com.pulsar.away-shield\settings.json`）。

> **已知限制（锁定时的输入接收）：** 阻止键盘/鼠标到达护罩后面的应用，依赖主遮罩持有焦点。如果另一个窗口抢走焦点，输入可能泄漏到底层的桌面应用。尚未在真实 Windows 硬件上验证（手工 QA #2）— 跟踪于 [issue #2](https://github.com/pfyangf/away-shield/issues/2)。

## 隐私

- **仅本地。** Away Shield 不会把会话数据、截图或 PIN 发送给任何网络服务。
- 状态只从本地来源读取（可选的 localhost 上的 Clawd HTTP，或本地 Claude Code / Codex 状态文件）。
- 应用 PIN 使用 **Argon2id** 哈希，并存储在 Windows 凭据管理器（`AwayShield/AppPin`）中，绝不会以明文写入 `settings.json`。
- **Hide task titles**（隐藏任务标题）会从遮罩卡片中去掉项目/任务标题（只显示工具名称）。

## 状态来源

| 优先级 | 来源 | 说明 |
| --- | --- | --- |
| 1 | **Clawd on Desk**（可选） | 健康时提供最丰富的会话列表；健康但列表为空时**不会**向下回退 |
| 2 | Claude Code | Clawd 不健康 / 缺失时的本地回退 |
| 3 | Codex | 本地回退 |
| — | 无 | 遮罩仍会锁定；卡片显示 “no session” |

Clawd 是可选的。没有它时，可以为手工 QA 配置一个 Claude Code 状态文件（`AWAY_SHIELD_CLAUDE_STATUS_FILE`），或依赖自动发现的本地转储。

## 操作系统锁屏限制

Away Shield 是**应用级**护罩，不替代 Windows 登录锁屏：

- `Win+L` / 开始 → 锁定 始终优先。
- 组策略 / MDM 的不活动锁定（`InactivityTimeoutSecs`）仍可能锁定空闲会话；Away Shield 不会修改它（需要管理员权限）。
- 保持唤醒只使用用户态 API（`SetThreadExecutionState`、`PowerCreateRequest`、仅限当前会话的屏幕保护程序禁用、尽力而为的空闲鼠标微动）。见下文“电源”一节。
- v1 未处理 Modern Standby。

## 解锁

- **应用 PIN** — v1 支持的解锁路径（Windows 上为 Argon2id + 凭据管理器）。新 PIN 必须至少 4 个字符；后端（`hash_pin`）和 UI 都会强制执行。
- **Windows Hello** — 在真实设备上验证桌面 HWND 互操作之前**暂缓**：[issue #1](https://github.com/pfyangf/away-shield/issues/1)。在该 issue 关闭之前，PIN 仍是唯一受支持的解锁方式。

## 文档

| 文档 | 说明 |
| --- | --- |
| [设计 v1](docs/design/v1.md) | 产品目标、UI、状态来源、解锁 / 电源，以及非目标 |
| [实现计划 v1](docs/plans/2026-12-08-v1-implementation.md) | 逐任务的构建计划（Tauri 2 + Rust） |
| [手工 QA（Windows）](docs/design/manual-qa.md) | 遮罩 / 托盘 / 快捷键 / PIN 检查清单（**结果待定**） |

## 目录结构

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

## 电源：保持唤醒与空闲自动锁定

当护罩处于激活状态且保持唤醒开启（默认）时，Away Shield 只使用不需要管理员权限的用户态 Windows API：

- `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED [| ES_DISPLAY_REQUIRED])`，由一个专用工作线程每 30 秒重新声明一次。仅当启用 "display always-on" 时才加入 `ES_DISPLAY_REQUIRED`（默认关闭）。
- `PowerCreateRequest` / `PowerSetRequest`：含义相同的进程级兜底（可用 `powercfg /requests` 查看）。
- `SystemParametersInfo(SPI_SETSCREENSAVEACTIVE)`：仅在本次会话中关闭屏幕保护程序，这样设置为 "on resume, display logon screen" 的屏幕保护程序就无法锁定电脑。解锁或退出时会恢复之前的设置。如果进程被强制终止，这项仅限会话的更改会持续到注销。
- `SendInput` 发送 `+1` px 再 `-1` px 的相对鼠标移动：在保持唤醒激活期间的 30 秒刷新时（即使关闭了显示器常亮也一样），如果已有 60 秒或更久没有输入，就会执行。使用非零移动是因为 Windows 会忽略零位移的相对移动；这一对移动净效果为零，指针不会移动。这是一种尽力而为的尝试，用于重置屏幕保护程序 / 空闲登录背后的上次输入计时。副作用：注入的输入也可能重置显示器空闲计时器，因此即使 "display always-on" 关闭，屏幕保持点亮的时间也可能超过用户设置的显示器超时。Away Shield 不会为此加入 `ES_DISPLAY_REQUIRED`。

已知限制：`Win+L` / 开始 → 锁定 始终优先。组策略 / MDM 的 "Interactive logon: Machine inactivity limit"（`InactivityTimeoutSecs`）仍可能锁定空闲会话，修改它需要管理员权限，因此 Away Shield 不会动它。v1 未处理 Modern Standby 行为。这些 Windows 路径目前只做过交叉编译，仍需要手工 Windows 检查。

## 解锁：应用 PIN + Windows Hello

Away Shield 的解锁是**应用级**的（不替代 Windows 登录锁屏）。

- **应用 PIN（v1 可用于生产的解锁路径）：** 使用 **Argon2id** 哈希（`argon2` crate，PHC 字符串）。绝不以明文存储。在 Windows 上，哈希通过**凭据管理器**持久化（`CredWrite` / `CredRead`，`CRED_TYPE_GENERIC`，目标 `AwayShield/AppPin`）；凭据管理器用用户登录密钥（DPAPI）加密该数据块。测试和非 Windows 构建使用内存存储。
- **Windows Hello — 暂缓：** `UnlockService::try_hello_for_window(owner_hwnd)` 通过 `windows` crate 检查 `UserConsentVerifier` 的可用性并请求验证（消息："Unlock Away Shield"）。传入属主 HWND 时（例如护罩遮罩），它使用桌面互操作 `IUserConsentVerifierInterop::RequestVerificationForWindowAsync`（Windows 11 build 22000+），使提示框由该窗口拥有。如果互操作不可用或失败，或 HWND 无效，它返回 `Ok(false)`，UI 回退到 PIN；它**不会**打开一个无属主的提示框，以免提示框落在置顶遮罩后面。`try_hello()`（无属主）尽力而为地使用静态 UWP 风格的 `RequestVerificationAsync`。在非 Windows 主机上两者都返回 `Ok(false)`。
- **不冻结 UI：** Hello 的等待有上限（完成处理程序 + 超时：可用性检查 10 秒，提示框 120 秒；超时 → `Ok(false)`），`spawn_hello_verification(owner_hwnd)` 在工作线程上运行该流程并返回一个接收端。UI 调用方应使用工作线程路径。

### Hello 状态：暂缓

**v1 暂缓 Windows Hello**，直到桌面 HWND 互操作得到验证、并在真实 Windows 设备上测试过提示框：[#1 — Windows Hello unlock deferred](https://github.com/pfyangf/away-shield/issues/1)。在该 issue 关闭之前，PIN 是唯一受支持的解锁方式；Hello 是一个已编译的、尽力而为的入口（渐进增强），不是受支持的功能。

## 许可证

尚未选择。

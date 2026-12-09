# Away Shield — 手工 QA 检查清单（Windows）

开始日期: 2026-12-08  
分支: `feat/v1-implementation`  
自动化工作的环境: Linux CI / box（仅交叉编译）。在真实的 Windows 10/11 机器上运行之前，**以下所有项目均为待定**。

本检查清单保留了原有的 14 项检查（第 1–9 项 = Task 7，第 10–14 项 = Task 8）。每一项都展开为**前置条件 / 操作步骤 / 预期结果 / 结果栏**，以便在 Windows 10/11 上逐步执行。检查项的措辞与原文保持不变；步骤只是说明如何执行该检查。

## 结果栏 / 标记

- **结果栏**为设备实测留空。只填写以下之一：**通过** / **不通过** / **阻塞**。当该项无法判定时（例如缺少前置条件，或在等待某个未关闭的 issue）使用**阻塞**，并在备注中说明原因。
- **[#2]** = 依赖 [issue #2](https://github.com/pfyangf/away-shield/issues/2)（输入阻止依赖主遮罩持有焦点；后端修复进行中）。仍然执行该项并记录发生的情况，但在 #2 关闭之前，不能签核为通过。
- **[Hello #1]** = 涉及 Windows Hello，而 Windows Hello 已暂缓（[issue #1](https://github.com/pfyangf/away-shield/issues/1)）。**v1 以应用 PIN 验收**；不要因为缺少 Hello 而判定某项不通过。

| # | 依赖 / 说明 |
| --- | --- |
| 2 | **[#2]** 输入拦截依赖焦点 |
| 5 | **[Hello #1]** 以 PIN 验收 |
| 9 | 部分 **[#2]**：在副显示器上点击接收层 / 获取焦点也可能导致输入泄漏（见 issue #2）；“没有第二个 PIN 键盘”这项检查本身不受影响 |

## 开始之前（通用准备）

1. 在 Windows 10/11 测试机上**构建 / 运行**，在 `feat/v1-implementation` @ `5873ee5`（`v0.1.0-dev`）的仓库根目录下：
   - 开发运行：`npm install`，然后 `npm run tauri dev`
   - 或本地安装包：`npm run tauri build`，然后启动生成的 `away-shield.exe`。
   - 对于下文的环境变量测试，请**从设置了这些变量的同一个终端**启动应用。
2. **硬件**：在单显示器上运行一次；第 1、2、9 项需要连接**第二台显示器**（扩展模式，不是复制模式）。
3. **后台应用**：锁定前打开记事本（或 IDE），光标放在文本区域中。
4. **PIN**：打开控制面板，在 "Set app PIN (required before lock)"（设置应用 PIN（锁定前必须设置））中输入 4 位以上的 PIN → **Save PIN**（保存 PIN）。遮罩上的 PIN 键盘是数字键盘（按键 `0–9`、`⌫`、`OK`；当遮罩持有焦点时，物理数字键 / Enter 也可用）。
5. **用于电源检查的管理员终端**：以管理员身份打开 PowerShell / cmd（`powercfg /requests` 需要）。
6. **记录**每次运行时的 Windows 版本/内部版本号（Win10 或 Win11）、显示器数量以及每台显示器的缩放比例。

### 在没有 Clawd 的情况下演练状态（状态文件）

舞台卡片大约每秒轮询一次状态，因此可以在锁定期间编辑该文件。

首选：把 **Clawd** 覆盖（override）变量指向一个快照（只要 Clawd 能响应，它就是权威来源）：

```bat
set AWAY_SHIELD_CLAWD_STATUS_FILE=C:\path\to\clawd_status_sample.json
npm run tauri dev
```

（PowerShell: `$env:AWAY_SHIELD_CLAWD_STATUS_FILE="C:\path\to\clawd_status_sample.json"`）

备选：通过 `AWAY_SHIELD_CLAUDE_STATUS_FILE` 使用 Claude Code 回退文件（格式相同；Codex：`AWAY_SHIELD_CODEX_STATUS_FILE`）。

- 复制 `src-tauri/tests/fixtures/clawd_status_sample.json` 或 `src-tauri/tests/fixtures/claude_hook_sample.json`。两者都已包含一个 `waiting_permission` 会话（映射为 `waiting_approval`）。
- 注意：如果未设置 `AWAY_SHIELD_CLAWD_STATUS_FILE` 且 Clawd on Desk **正在运行**（存在 `%USERPROFILE%\.clawd\runtime.json` 且 `/state` 健康），Clawd 会被视为健康但会话列表为**空**，此时**不会**使用回退文件。在这种情况下，要么使用上面的 Clawd 覆盖（override）变量，要么在进行状态检查前退出 Clawd。卡片页脚 `Source: clawd | fallback | none` 会告诉你是哪个来源响应的。

## Task 7 — 护罩遮罩 + 舞台卡片

### 1. 锁定（控制面板按钮；托盘 / 快捷键）用始终置顶的遮罩覆盖**所有**已连接的显示器

- **前置条件**: 应用正在运行；已设置 PIN；两台显示器处于扩展模式；两台显示器上都打开了记事本和若干其他窗口；任务栏可见。
- **操作步骤**:
  1. 通过控制面板 **Lock**（锁定）锁定。检查两台显示器。用 PIN 解锁。
  2. 通过托盘 → **Lock**（锁定）锁定。检查两台显示器。解锁。
  3. 通过 **Win+Shift+L** 锁定。检查两台显示器。解锁。
- **预期结果**: 每次，每台已连接的显示器都被磨砂遮罩覆盖直到屏幕边缘，包括任务栏区域；遮罩保持在其他窗口之上（没有底层窗口显示在遮罩上方）；锁定期间控制面板窗口被隐藏。注意：如果明显偏慢，记录覆盖所需的感知时间（目标约 300 ms，设计 §12）。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 2. 无法在遮罩后面的记事本（或 IDE）中输入；鼠标点击不会到达桌面应用 — **[#2]**

- **前置条件**: 已设置 PIN；后面打开了记事本（或 IDE）；如有条件使用两台显示器。记录 issue #2 的状态（open（未关闭） / 已修复）。
- **操作步骤**:
  1. 锁定。在键盘上输入字母；之后检查记事本。
  2. 用鼠标点击下方是记事本 / 桌面图标 / 任务栏的位置。
  3. 按下 **Alt+Tab**、**Win+D**、**Alt+F4**、**Esc**；如有可能，也触发一次 Windows 通知/toast。
  4. 在副显示器上，点击磨砂接收层；然后输入。
  5. 每次尝试抢夺焦点之后，再次输入，检查文本是否落入记事本 / IDE。
- **预期结果**: 没有按键或点击到达记事本 / IDE / 桌面；遮罩不会被撤除（锁定期间遮罩的关闭请求会被拒绝）。**已知风险（issue #2）：** 阻止输入依赖主遮罩持有焦点；如果失去焦点（alt-tab、通知、点击副显示器接收层），输入可能泄漏。每个子步骤分别记录。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注（逐个子步骤记录泄漏情况）：

### 3. `waiting_approval` 会话以琥珀色高对比度处理占据居中的舞台卡片

- **前置条件**: 状态文件按“在没有 Clawd 的情况下演练状态（状态文件）”一节配置，其中包含一个 `waiting_permission` / `waiting_approval` 会话和至少一个更新的 `running` 会话（例如 `claude_hook_sample.json`）；已设置 PIN。
- **操作步骤**:
  1. 从设置了环境变量的终端启动应用；锁定。
  2. 查看主显示器上的居中卡片；检查页脚 `Source:`。
  3. 锁定期间，编辑状态文件，使等待中的会话变为 `running`；等待约 2 秒。
- **预期结果**: 即使另一个会话启动得更晚，等待中的会话也占据中心卡片；琥珀色处理（琥珀色边框/徽标，徽标文本 "Needs approval"），显示审批类型（例如 "Bash"）；适用时显示 "N other sessions running" 行；**没有** Allow/Deny 按钮。第 3 步之后，卡片切换到最近活跃的运行中会话。没有会话时，卡片显示“未检测到 AI 会话”（徽标 "No session"）。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 4. **Hide task titles**（隐藏任务标题）去掉标题文本（只显示工具名称）

- **前置条件**: 状态文件中有一个带标题的会话（例如 "fix wake controller"，agent `claude-code`）；已设置 PIN；"Hide task titles" 关闭。
- **操作步骤**:
  1. 在开关关闭的情况下锁定：记下卡片标题和工具行。
  2. 解锁。打开 **Hide task titles**（控制面板复选框或托盘菜单）。再次锁定。
  3. 解锁。通过另一个入口（托盘 vs 控制面板）再次关闭它，并再次锁定。
- **预期结果**: 关闭：卡片标题显示任务标题，下方是工具名称行。开启：标题文本被工具名称（例如 "Claude Code"）取代，单独的工具行被隐藏；状态徽标 / 审批类型仍然显示。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 5. 正确的 **PIN** 解锁并撤除每台显示器的遮罩；错误的 PIN 保持锁定 — **[Hello #1]**

- **前置条件**: 两台显示器；如有可能，从**未设置 PIN** 的状态开始（全新的凭据管理器条目 `AwayShield/AppPin`），否则注明已存在 PIN。
- **操作步骤**:
  1. 未设置 PIN 时：尝试控制面板 **Lock**、托盘 **Lock**、**Win+Shift+L**。
  2. 在控制面板中，尝试保存一个 3 个字符的 PIN，然后保存一个 4 位以上的 PIN。
  3. 锁定。在主遮罩的 PIN 键盘（右下角）上输入一个错误的 4 位以上 PIN → **OK**。
  4. 输入少于 4 位 → **OK**。
  5. 输入正确的 PIN → **OK**（或 Enter）。
- **预期结果**: 第 1 步：拒绝锁定；控制面板显示 "Set an app PIN before locking"（托盘/快捷键会调出控制面板）。第 2 步：3 个字符的 PIN 被拒绝（"PIN must be at least 4 digits"）；4 位以上可保存。第 3 步："Wrong PIN"，所有遮罩保持不变。第 4 步："PIN must be at least 4 digits"，保持锁定。第 5 步：所有显示器的遮罩消失，桌面/控制面板恢复。**Hello 已暂缓（issue #1）：v1 仅以 PIN 验收** — 不应出现 Hello 提示框。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 6. Light / Dark 主题切换会更新遮罩外观

- **前置条件**: 已设置 PIN；默认主题 Dark。
- **操作步骤**:
  1. 以 Dark 锁定；记下遮罩外观。解锁。
  2. 托盘 → **Theme** → **Light**。锁定；记下遮罩外观。解锁。
  3. 控制面板 **Theme** 下拉选择 → **Dark**。锁定；记下遮罩外观。解锁。
- **预期结果**: 遮罩外观（色调、卡片、PIN 键盘）在深色和浅色之间切换；只提供 Light 和 Dark；托盘和控制面板对当前主题的显示一致。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 7. 磨砂外观默认效果：桌面隐约可见，代码无法辨认（通过 Tauri effects 使用操作系统 **Acrylic**）

- **前置条件**: 已设置 PIN；控制面板 **Chrome** = `frost`（默认）；每台显示器上打开一个有可读代码/文本的窗口（IDE 或记事本）；记下 Windows "Transparency effects"（透明效果）是否开启（设置 → 个性化 → 颜色）。
- **操作步骤**:
  1. 锁定。查看主显示器和副显示器上遮罩后面的代码/文本区域。
  2. 可选：与 Chrome = `wallpaper` 和 `transparent` 比较（在锁定前设置）。
- **预期结果**: 磨砂：桌面轮廓隐约可见，但后面的代码/文本无法辨认，并且被**操作系统 Acrylic** 明显模糊 — 没有模糊效果的纯 CSS 色调不算通过。遮罩窗口以 `.shadow(false)` 构建，因此窗口阴影不会抑制 Acrylic。Win10 与 Win11 分别记录。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 8. 锁定时保持唤醒；解锁时清除电源声明（`powercfg /requests`）

- **前置条件**: 打开管理员 PowerShell/cmd；已设置 PIN；**Keep awake** 开启（默认），**Display always on** 关闭（默认）。
- **操作步骤**:
  1. 未锁定：运行 `powercfg /requests`（基线）。
  2. 锁定。运行 `powercfg /requests`。
  3. 用 PIN 解锁。运行 `powercfg /requests`。
  4. 再次锁定，打开 **Display always on**（托盘或控制面板），运行 `powercfg /requests`；解锁。
  5. 关闭 **Keep awake**，锁定，运行 `powercfg /requests`；解锁并恢复 Keep awake 为开启。
- **预期结果**: 第 2 步：在 SYSTEM 下（以及适用时在 EXECUTION 下）出现一条 Away Shield（`away-shield.exe`）请求。第 3 步：该请求消失。第 4 步：启用 Display always on 时新增 DISPLAY 请求。第 5 步：Keep awake 关闭时没有 Away Shield 请求。锁定失败时不得留下保持唤醒开启的状态。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 9. 副显示器显示磨砂接收层，没有第二个 PIN 键盘（从主显示器解锁即可）— 部分 **[#2]**

- **前置条件**: 两台或更多显示器；已设置 PIN。
- **操作步骤**:
  1. 锁定。查看每台副显示器。
  2. 在主显示器的 PIN 键盘上输入正确的 PIN。
  3. （针对 #2 的观察）点击副显示器的接收层并输入。
- **预期结果**: 副显示器显示空白的磨砂接收层，**没有** PIN 键盘，也没有舞台卡片；从主显示器解锁会移除**所有**显示器上的遮罩。**v1 已接受**：PIN 键盘仅在主显示器上；副显示器是空白的输入接收层。要解锁，请坐到 / 聚焦到主显示器，或在主遮罩持有焦点后使用键盘。第 3 步：如果输入泄漏，记录到 issue #2 下。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### v1 设计说明（已接受）

- **仅主显示器的 PIN 键盘**：接收层保持为空白磨砂。只有当手工 QA 显示从副显示器座位难以解锁时，才重新考虑多显示器 PIN 键盘。
- **异步锁定/解锁命令**：在 Windows 上必需，以避免同步 IPC 导致 WebView2 创建/关闭死锁。

## Task 8 — 托盘、快捷键、设置持久化

### 10. 存在托盘图标；菜单显示 Lock、Keep awake、Display always on、Hide task titles、Theme、Open control panel、Quit

- **前置条件**: 应用正在运行（未锁定）。
- **操作步骤**:
  1. 在通知区域找到 Away Shield 图标（可能在 "^" 溢出区中）。
  2. 右键点击它；按顺序列出菜单项。打开 **Theme** 子菜单。
- **预期结果**: 图标存在（工具提示 "Away Shield"）。菜单顺序：**Lock** — 分隔线 — **Keep awake**、**Display always on**、**Hide task titles**、**Theme**（子菜单：**Dark**、**Light**）— 分隔线 — **Open control panel**、**Quit**。三个开关和当前主题显示的勾选标记与设置一致（默认：Keep awake ✓、Display always on ✗、Hide task titles ✗、Theme Dark ✓）。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 11. 托盘 **Lock** 和快捷键 **Win+Shift+L** 启用护罩（与控制面板相同的 PIN 门槛）

- **前置条件**: 两种子情况：(a) 未设置 PIN，(b) 已设置 PIN。不应有其他应用占用 Win+Shift+L。
- **操作步骤**:
  1. (a) 托盘 → **Lock**；然后按 **Win+Shift+L**。
  2. 设置一个 PIN。
  3. (b) 托盘 → **Lock**；解锁。按 **Win+Shift+L**；解锁。
- **预期结果**: (a) 没有遮罩；控制面板被调出，并显示锁定前需设置 PIN 的消息。 (b) 托盘 Lock 和 Win+Shift+L 都会在所有显示器上显示遮罩，与控制面板 Lock 相同。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 12. 关闭主窗口会隐藏到托盘（不会退出）；从托盘 **Quit** 会退出并清除电源

- **前置条件**: 应用正在运行；用于 `powercfg /requests` 的管理员终端；已设置 PIN。
- **操作步骤**:
  1. 点击控制面板窗口的 **X**。检查托盘图标和任务管理器（详细信息：`away-shield.exe`）。
  2. 托盘 → **Open control panel**（或左键点击托盘图标）。
  3. 锁定，使保持唤醒处于激活状态；用 `powercfg /requests` 确认存在 Away Shield 请求。
  4. 托盘 → **Quit**。检查任务管理器和 `powercfg /requests`。
- **预期结果**: 第 1 步：窗口隐藏，进程仍在运行，托盘图标仍然存在。第 2 步：控制面板再次显示。第 4 步：进程退出，遮罩消失，Away Shield 电源请求被清除。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 13. 设置在重启后保留（`%APPDATA%\com.pulsar.away-shield\settings.json`）

- **前置条件**: 应用正在运行；已设置 PIN。
- **操作步骤**:
  1. 把设置改为非默认值：Keep awake 关闭、Display always on 开启、Hide task titles 开启、Theme Light（托盘或控制面板）。
  2. 用记事本打开 `%APPDATA%\com.pulsar.away-shield\settings.json` 并检查这些值。
  3. 托盘 → **Quit**，再次启动应用。检查托盘勾选标记和控制面板。
- **预期结果**: 文件包含 `keep_awake: false`、`display_on: true`、`hide_titles: true`、`theme: "light"`（以及 `chrome`、`hotkey`，默认快捷键 `"Super+Shift+L"`）。重启后托盘和控制面板显示相同的值。重启后 PIN 仍然可用（存储在凭据管理器中，而不是这个文件中）。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

### 14. 托盘开关与控制面板保持同步（`settings-changed`）

- **前置条件**: 应用正在运行，未锁定，控制面板可见。
- **操作步骤**:
  1. 托盘 → 逐个切换 **Keep awake**、**Display always on**、**Hide task titles**，以及 **Theme** → Light / Dark；观察控制面板。
  2. 在控制面板中更改相同的控件；打开托盘菜单并检查勾选标记。
  3. 更改一个托盘开关，然后在控制面板中更改另一个不同的控件；检查两个更改都没有丢失（第 13 项中的文件）。
- **预期结果**: 托盘更改后，控制面板复选框 / Theme 下拉选择立即更新；控制面板更改后，托盘勾选标记也会更新；没有过期或被覆盖的值。
- **结果栏**: ☐ 通过　☐ 不通过　☐ 阻塞　备注：

## 不在范围内 / 暂缓

- Windows Hello — 已暂缓（[issue #1](https://github.com/pfyangf/away-shield/issues/1)）；v1 解锁使用应用 PIN。
- 不依赖焦点的输入接收 — [issue #2](https://github.com/pfyangf/away-shield/issues/2)。
- 在真实 Windows 设备上完成本检查清单（留待设备 QA，仍为待定）

/**
 * Away Shield webview shell.
 *
 * - `main`: unlocked control panel (Lock, settings, set PIN)
 * - `shield-primary`: flip clock + stage card + PIN pad while locked
 * - `shield-sink-*`: same chrome without PIN
 *
 * PIN policy: lock requires a PIN already set from the control panel.
 * The overlay only unlocks via unlock_pin — it never calls set_pin.
 */

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import {
  normalizeSettings,
  type StatusSnapshot,
  type UiSettings,
} from "./focus.ts";
import { mountFlipClock } from "./FlipClock.ts";
import { destroyPinPad, focusPinPad, renderPinPad } from "./PinPad.ts";
import {
  detectRole,
  mockSettings,
  mockSnapshot,
  mockSystemStatus,
  parsePreviewQuery,
  type PreviewQuery,
} from "./preview.ts";
import { renderStageCard } from "./StageCard.ts";
import {
  renderSystemStatus,
  type SystemStatus,
} from "./systemStatus.ts";
import { applyLockBackground, resolveWallpaperUrl } from "./Wallpaper.ts";

const POLL_MS = 1000;
const STATUS_POLL_MS = 20_000;

/** Paint the filled portion of a range input (see .slider-row styles). */
function syncRangeFill(input: HTMLInputElement): void {
  const min = Number(input.min || 0);
  const max = Number(input.max || 100);
  const value = Number(input.value);
  const pct = max > min ? ((value - min) / (max - min)) * 100 : 0;
  input.style.setProperty(
    "--range-fill-pct",
    `${Math.max(0, Math.min(100, pct)).toFixed(2)}%`,
  );
}

function applyChrome(settings: UiSettings): void {
  const root = document.documentElement;
  root.dataset.theme = settings.theme;
  root.dataset.chrome = settings.chrome;
}

async function loadSettings(preview: PreviewQuery): Promise<UiSettings> {
  try {
    const raw = await invoke<UiSettings>("settings");
    const merged = normalizeSettings(raw);
    if (preview.theme) merged.theme = preview.theme;
    if (preview.expanded != null) merged.pin_pad_expanded = preview.expanded;
    return merged;
  } catch {
    return mockSettings(preview);
  }
}

async function loadSnapshot(preview: PreviewQuery): Promise<StatusSnapshot> {
  try {
    return await invoke<StatusSnapshot>("status_snapshot");
  } catch {
    return mockSnapshot(preview);
  }
}

async function loadSystemStatus(preview: PreviewQuery): Promise<SystemStatus> {
  try {
    return await invoke<SystemStatus>("get_system_status");
  } catch {
    return mockSystemStatus(preview);
  }
}

export async function mountApp(root: HTMLElement): Promise<void> {
  root.innerHTML = "";
  const preview = parsePreviewQuery();
  let label = "main";
  try {
    label = getCurrentWindow().label;
  } catch {
    // Non-Tauri (unit / browser preview)
  }
  const role = detectRole(label, preview);
  root.className = `shell shell--${role}`;

  let settings = await loadSettings(preview);
  applyChrome(settings);

  if (role === "sink") {
    await mountLockSurface(root, settings, preview, { pin: false });
    return;
  }

  if (role === "primary") {
    await mountLockSurface(root, settings, preview, { pin: true });
    return;
  }

  await mountMain(root, settings, preview);
}

async function mountLockSurface(
  root: HTMLElement,
  settings: UiSettings,
  preview: PreviewQuery,
  opts: { pin: boolean },
): Promise<void> {
  await applyLockBackground(root, settings);

  const layout = document.createElement("div");
  layout.className = "lock-layout";

  const sysHost = document.createElement("div");
  sysHost.className = "sys-status";
  sysHost.hidden = true;

  const stack = document.createElement("div");
  stack.className = "lock-stack";

  const clockHost = document.createElement("div");
  const cardHost = document.createElement("div");
  cardHost.className = "lock-layout__card";

  stack.appendChild(clockHost);
  stack.appendChild(cardHost);

  let pinHost: HTMLElement | null = null;
  if (opts.pin) {
    pinHost = document.createElement("div");
    pinHost.className = "lock-layout__pin";
    stack.appendChild(pinHost);
  }

  layout.appendChild(sysHost);
  layout.appendChild(stack);
  root.appendChild(layout);

  const stopClock = mountFlipClock(clockHost);

  // The on-screen keypad starts collapsed on every lock and opens only when
  // the keyboard icon is clicked. The expansion lives only for this lock
  // session: the saved pin_pad_expanded setting is neither read nor written,
  // so a pad left open last time does not reopen on the next lock.
  let padExpanded = false;

  const refreshCard = async () => {
    try {
      const snap = await loadSnapshot(preview);
      renderStageCard(cardHost, snap, settings, {
        sink: !opts.pin,
        // Compact card while the on-screen pad is open in this lock session.
        compact: padExpanded,
      });
    } catch {
      renderStageCard(
        cardHost,
        { source: "none", sessions: [], degraded: true },
        settings,
        { sink: !opts.pin },
      );
    }
  };

  const refreshStatus = async () => {
    try {
      const st = await loadSystemStatus(preview);
      renderSystemStatus(sysHost, st);
    } catch {
      renderSystemStatus(sysHost, mockSystemStatus(preview));
    }
  };

  await refreshCard();
  await refreshStatus();

  const cardTimer = window.setInterval(() => {
    void refreshCard();
  }, POLL_MS);
  const statusTimer = window.setInterval(() => {
    void refreshStatus();
  }, STATUS_POLL_MS);

  const onPadExpandedChange = (expanded: boolean) => {
    padExpanded = expanded;
    stack.classList.toggle("lock-stack--expanded", expanded);
    void refreshCard();
  };

  if (opts.pin && pinHost) {
    const demoError = preview.demo === "error";
    stack.classList.toggle("lock-stack--expanded", padExpanded);
    destroyPinPad(pinHost);
    renderPinPad(pinHost, {
      expanded: padExpanded,
      demoError,
      onExpandedChange: onPadExpandedChange,
      onSubmit: async (pin) => {
        if (preview.demo === "error") return "mismatch";
        try {
          const ok = await invoke<boolean>("unlock_pin", { pin });
          if (ok) {
            window.clearInterval(cardTimer);
            window.clearInterval(statusTimer);
            stopClock();
            return "ok";
          }
          return "mismatch";
        } catch {
          // Browser preview: treat "0000" as success for local smoke.
          if (pin === "0000") return "ok";
          return "mismatch";
        }
      },
    });
  }

  try {
    await listen<UiSettings>("settings-changed", (ev) => {
      settings = normalizeSettings(ev.payload);
      if (preview.theme) settings.theme = preview.theme;
      applyChrome(settings);
      void applyLockBackground(root, settings);
      void refreshCard();
    });
  } catch {
    // ignore outside Tauri
  }

  try {
    await listen<SystemStatus>("system-status-changed", (ev) => {
      renderSystemStatus(sysHost, ev.payload);
    });
  } catch {
    // ignore outside Tauri
  }

  if (opts.pin && pinHost) {
    // Ask the overlay window for focus and put keyboard focus on the PIN pad,
    // so physical-keyboard / numeric-keypad digits reach the page right away.
    // (If the OS refuses to activate the window, a click on the lock screen
    // activates it and refocuses the pad.)
    const claimFocus = () => {
      try {
        void getCurrentWindow()
          .setFocus()
          .catch(() => {});
      } catch {
        // Non-Tauri (browser preview)
      }
      focusPinPad(pinHost);
    };
    claimFocus();
    window.setTimeout(claimFocus, 300);
    window.addEventListener("focus", () => focusPinPad(pinHost));
  }

  // Keep disposer referenced so GC does not drop timers unexpectedly in long sessions.
  (root as HTMLElement & { __lockCleanup?: () => void }).__lockCleanup = () => {
    window.clearInterval(cardTimer);
    window.clearInterval(statusTimer);
    stopClock();
    if (pinHost) destroyPinPad(pinHost);
  };
}

async function mountMain(
  root: HTMLElement,
  settings: UiSettings,
  preview: PreviewQuery,
): Promise<void> {
  const frame = document.createElement("div");
  frame.className = "settings-frame";

  const top = document.createElement("div");
  top.className = "settings-top";
  top.innerHTML = `
    <div class="settings-brand">
      <h1>Away Shield</h1>
      <span>控制面板</span>
    </div>
  `;
  const lockBtn = document.createElement("button");
  lockBtn.type = "button";
  lockBtn.className = "btn-lock";
  lockBtn.textContent = "锁定";
  top.appendChild(lockBtn);
  frame.appendChild(top);

  const body = document.createElement("div");
  body.className = "settings-body";

  const nav = document.createElement("nav");
  nav.className = "settings-nav";
  const panes: { id: string; label: string }[] = [
    { id: "power", label: "锁定与电源" },
    { id: "look", label: "外观" },
    { id: "pin", label: "PIN" },
    { id: "bg", label: "背景" },
  ];
  const initialPane =
    preview.pane && panes.some((p) => p.id === preview.pane)
      ? preview.pane
      : "power";

  const content = document.createElement("div");
  content.className = "settings-content";

  const paneHosts = new Map<string, HTMLElement>();
  let activePane = initialPane;

  const showPane = (id: string) => {
    activePane = id;
    for (const btn of Array.from(nav.querySelectorAll(".nav-item"))) {
      btn.classList.toggle(
        "active",
        (btn as HTMLElement).dataset.pane === id,
      );
    }
    for (const [pid, el] of paneHosts) {
      el.classList.toggle("active", pid === id);
    }
  };

  for (const p of panes) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "nav-item" + (p.id === initialPane ? " active" : "");
    btn.dataset.pane = p.id;
    btn.textContent = p.label;
    btn.addEventListener("click", () => showPane(p.id));
    nav.appendChild(btn);

    const pane = document.createElement("div");
    pane.className = "settings-pane" + (p.id === initialPane ? " active" : "");
    pane.dataset.pane = p.id;
    paneHosts.set(p.id, pane);
    content.appendChild(pane);
  }

  body.appendChild(nav);
  body.appendChild(content);
  frame.appendChild(body);
  root.appendChild(frame);

  const statusLine = document.createElement("div");
  statusLine.className = "settings-toast";
  statusLine.hidden = true;
  frame.appendChild(statusLine);
  const setToast = (msg: string) => {
    statusLine.hidden = !msg;
    statusLine.textContent = msg;
  };

  let pinConfigured = false;
  try {
    pinConfigured = await invoke<boolean>("has_pin");
  } catch {
    pinConfigured = false;
  }

  // No app PIN yet: locking stays refused, but instead of a toast we take the
  // user straight to the PIN pane where the PIN can be set.
  const goToPinSetup = () => {
    setToast("");
    showPane("pin");
  };
  // Backend message when arm_lock refuses because no PIN is set
  // (button path: thrown by `lock`; tray / hotkey path: "lock-failed" event).
  const isNoPinLockError = (err: unknown) =>
    String(err).includes("Set an app PIN in the control panel before locking");

  lockBtn.addEventListener("click", async () => {
    if (!pinConfigured) {
      goToPinSetup();
      return;
    }
    lockBtn.disabled = true;
    try {
      await invoke("lock");
    } catch (err) {
      if (isNoPinLockError(err)) {
        goToPinSetup();
      } else {
        setToast(`锁定失败：${String(err)}`);
      }
      lockBtn.disabled = false;
    }
  });

  const syncLockButton = async () => {
    try {
      lockBtn.disabled = await invoke<boolean>("is_locked");
    } catch {
      lockBtn.disabled = false;
    }
  };
  try {
    await listen<boolean>("shield-locked", (ev) => {
      lockBtn.disabled = ev.payload;
    });
    await listen<string>("lock-failed", (ev) => {
      if (isNoPinLockError(ev.payload)) {
        goToPinSetup();
      } else {
        setToast(`锁定失败：${ev.payload}`);
      }
      lockBtn.disabled = false;
    });
  } catch {
    // ignore
  }
  window.addEventListener("focus", () => {
    void syncLockButton();
  });

  // ---- shared settings push ----
  const boolRefs = new Map<string, HTMLInputElement>();
  let themeSeg: HTMLElement | null = null;
  let chromeSeg: HTMLElement | null = null;
  let blurInput: HTMLInputElement | null = null;
  let dimInput: HTMLInputElement | null = null;
  let blurVal: HTMLElement | null = null;
  let dimVal: HTMLElement | null = null;
  let bgPreview: HTMLElement | null = null;

  const refreshBgPreview = () => {
    if (!bgPreview) return;
    const blur = settings.wallpaper_blur ?? 16;
    const dim = settings.wallpaper_dim ?? 48;
    const has = !!settings.wallpaper_path;
    if (!has) {
      bgPreview.className = "bg-preview empty";
      bgPreview.innerHTML = `<span>未选择 · 使用磨砂默认</span>`;
      return;
    }
    bgPreview.className = "bg-preview";
    const sample = settings.wallpaper_path === "demo:sample";
    bgPreview.innerHTML = `
      <div class="thumb${sample ? " thumb--sample" : ""}" style="filter:blur(${Math.max(2, blur / 2)}px);${sample ? "" : ""}"></div>
      <div class="veil" style="background:rgba(0,0,0,${dim / 100})"></div>
      <div class="caption">预览 · 模糊 ${blur} · 暗度 ${dim}%</div>
    `;
    if (!sample && settings.wallpaper_path) {
      void resolveWallpaperUrl(settings.wallpaper_path).then((url) => {
        const thumb = bgPreview?.querySelector<HTMLElement>(".thumb");
        if (thumb && url && url !== "demo:sample") {
          thumb.style.backgroundImage = `url('${url.replace(/'/g, "\\'")}')`;
          thumb.style.backgroundSize = "cover";
          thumb.style.backgroundPosition = "center";
        }
      });
    }
  };

  const refreshControls = () => {
    applyChrome(settings);
    for (const [key, input] of boolRefs) {
      if (key === "keep_awake") input.checked = settings.keep_awake;
      else if (key === "display_on") input.checked = settings.display_on;
      else if (key === "hide_titles") input.checked = settings.hide_titles;
    }
    if (themeSeg) {
      for (const btn of Array.from(themeSeg.querySelectorAll("button"))) {
        btn.classList.toggle("active", btn.getAttribute("data-v") === settings.theme);
      }
    }
    if (chromeSeg) {
      for (const btn of Array.from(chromeSeg.querySelectorAll("button"))) {
        btn.classList.toggle("active", btn.getAttribute("data-v") === settings.chrome);
      }
    }
    if (blurInput) {
      blurInput.value = String(settings.wallpaper_blur ?? 16);
      syncRangeFill(blurInput);
      if (blurVal) blurVal.textContent = String(settings.wallpaper_blur ?? 16);
    }
    if (dimInput) {
      dimInput.value = String(settings.wallpaper_dim ?? 48);
      syncRangeFill(dimInput);
      if (dimVal) dimVal.textContent = `${settings.wallpaper_dim ?? 48}%`;
    }
    refreshBgPreview();
  };

  const pushSettings = async (edit: (next: UiSettings) => void) => {
    let base = settings;
    try {
      base = normalizeSettings(await invoke<UiSettings>("settings"));
    } catch {
      // local
    }
    const next = normalizeSettings({ ...base });
    edit(next);
    settings = next;
    refreshControls();
    try {
      await invoke("update_settings", { next });
    } catch (err) {
      setToast(`设置保存失败：${String(err)}`);
    }
  };

  // ---- power pane ----
  {
    const pane = paneHosts.get("power")!;
    pane.innerHTML = `
      <h2 class="pane-title">锁定与电源</h2>
      <p class="pane-desc">锁定前需已设置 PIN。托盘与热键会同步这些开关。</p>
    `;
    const addSwitch = (key: "keep_awake" | "display_on", label: string, help: string) => {
      const field = document.createElement("div");
      field.className = "field";
      field.innerHTML = `<div class="field-text"><div class="field-label">${label}</div><div class="field-help">${help}</div></div>`;
      const sw = document.createElement("label");
      sw.className = "switch";
      const input = document.createElement("input");
      input.type = "checkbox";
      input.checked = settings[key];
      boolRefs.set(key, input);
      input.addEventListener("change", () => {
        const checked = input.checked;
        void pushSettings((n) => {
          n[key] = checked;
        });
      });
      sw.appendChild(input);
      sw.appendChild(document.createElement("span"));
      field.appendChild(sw);
      powerGroup.appendChild(field);
    };
    const powerGroup = document.createElement("div");
    powerGroup.className = "settings-group";
    addSwitch("keep_awake", "保持唤醒", "锁定期间阻止系统休眠");
    addSwitch("display_on", "显示器常亮", "额外保持屏幕不熄灭（更耗电）");

    const hotkeyField = document.createElement("div");
    hotkeyField.className = "field";
    hotkeyField.innerHTML = `
      <div class="field-text">
        <div class="field-label">锁定热键</div>
        <div class="field-help">全局快捷键（当前只读展示）</div>
      </div>
      <div class="hotkey-pill">Win + Shift + L</div>
    `;
    powerGroup.appendChild(hotkeyField);
    pane.appendChild(powerGroup);
    const callout = document.createElement("div");
    callout.className = "callout";
    callout.textContent = "Windows Hello 解锁已延后（issue #1）。v1 以应用 PIN 解锁。";
    pane.appendChild(callout);
  }

  // ---- look pane ----
  {
    const pane = paneHosts.get("look")!;
    pane.innerHTML = `
      <h2 class="pane-title">外观</h2>
      <p class="pane-desc">主题与磨砂风格；未自定义背景时使用这些默认。</p>
    `;
    const lookGroup = document.createElement("div");
    lookGroup.className = "settings-group";
    const themeField = document.createElement("div");
    themeField.className = "field";
    themeField.innerHTML = `<div class="field-text"><div class="field-label">主题</div><div class="field-help">浅色 / 暗色</div></div>`;
    themeSeg = document.createElement("div");
    themeSeg.className = "seg";
    for (const [v, label] of [["light", "浅色"], ["dark", "暗色"]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.dataset.v = v;
      b.textContent = label;
      if (settings.theme === v) b.classList.add("active");
      b.addEventListener("click", () => {
        void pushSettings((n) => {
          n.theme = v;
        });
      });
      themeSeg.appendChild(b);
    }
    themeField.appendChild(themeSeg);
    lookGroup.appendChild(themeField);

    const chromeField = document.createElement("div");
    chromeField.className = "field";
    chromeField.innerHTML = `<div class="field-text"><div class="field-label">遮罩样式</div><div class="field-help">默认亚克力磨砂</div></div>`;
    chromeSeg = document.createElement("div");
    chromeSeg.className = "seg";
    for (const [v, label] of [
      ["frost", "磨砂"],
      ["wallpaper", "壁纸感"],
      ["transparent", "透明"],
    ] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.dataset.v = v;
      b.textContent = label;
      if (settings.chrome === v) b.classList.add("active");
      b.addEventListener("click", () => {
        void pushSettings((n) => {
          n.chrome = v;
        });
      });
      chromeSeg.appendChild(b);
    }
    chromeField.appendChild(chromeSeg);
    lookGroup.appendChild(chromeField);

    const hideField = document.createElement("div");
    hideField.className = "field";
    hideField.innerHTML = `<div class="field-text"><div class="field-label">隐藏任务标题</div><div class="field-help">状态卡不显示具体任务名</div></div>`;
    const sw = document.createElement("label");
    sw.className = "switch";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = settings.hide_titles;
    boolRefs.set("hide_titles", input);
    input.addEventListener("change", () => {
      const checked = input.checked;
      void pushSettings((n) => {
        n.hide_titles = checked;
      });
    });
    sw.appendChild(input);
    sw.appendChild(document.createElement("span"));
    hideField.appendChild(sw);
    lookGroup.appendChild(hideField);
    pane.appendChild(lookGroup);
  }

  // ---- pin pane ----
  {
    const pane = paneHosts.get("pin")!;
    pane.innerHTML = `
      <h2 class="pane-title">PIN</h2>
      <p class="pane-desc">应用 PIN，与 Windows 登录密码分离。至少 4 位数字。</p>
    `;
    const form = document.createElement("div");
    form.className = "pin-form";
    const currentPinInput = document.createElement("input");
    currentPinInput.type = "password";
    currentPinInput.inputMode = "numeric";
    currentPinInput.placeholder = "当前 PIN（修改时填写）";
    currentPinInput.hidden = !pinConfigured;
    const pinInput = document.createElement("input");
    pinInput.type = "password";
    pinInput.inputMode = "numeric";
    pinInput.placeholder = pinConfigured ? "新 PIN（至少 4 位）" : "PIN（至少 4 位）";
    const saveBtn = document.createElement("button");
    saveBtn.type = "button";
    saveBtn.className = "btn-secondary";
    saveBtn.textContent = pinConfigured ? "更改 PIN" : "保存 PIN";
    saveBtn.addEventListener("click", async () => {
      const pin = pinInput.value;
      if (pin.length < 4) {
        setToast("PIN 至少 4 位数字");
        return;
      }
      try {
        const payload: { pin: string; currentPin?: string } = { pin };
        if (pinConfigured) payload.currentPin = currentPinInput.value;
        await invoke("set_pin", payload);
        pinConfigured = true;
        currentPinInput.hidden = false;
        currentPinInput.value = "";
        pinInput.value = "";
        pinInput.placeholder = "新 PIN（至少 4 位）";
        saveBtn.textContent = "更改 PIN";
        setToast("PIN 已保存，可以锁定了");
      } catch (err) {
        setToast(`PIN 保存失败：${String(err)}`);
      }
    });
    form.appendChild(currentPinInput);
    form.appendChild(pinInput);
    form.appendChild(saveBtn);
    pane.appendChild(form);
    const callout = document.createElement("div");
    callout.className = "callout";
    callout.textContent =
      "锁屏软键盘默认收起；展开状态可记住，但首次仍为收起。";
    pane.appendChild(callout);
  }

  // ---- bg pane ----
  {
    const pane = paneHosts.get("bg")!;
    pane.innerHTML = `
      <h2 class="pane-title">背景</h2>
      <p class="pane-desc">可选自定义锁屏背景图；副屏同步同一张。未选择时沿用磨砂默认。</p>
    `;
    bgPreview = document.createElement("div");
    pane.appendChild(bgPreview);

    const actions = document.createElement("div");
    actions.className = "bg-actions";
    const pickBtn = document.createElement("button");
    pickBtn.type = "button";
    pickBtn.className = "btn-secondary";
    pickBtn.textContent = "选择图片…";
    pickBtn.addEventListener("click", async () => {
      try {
        const next = await invoke<UiSettings>("pick_lock_wallpaper");
        settings = normalizeSettings(next);
        refreshControls();
        setToast("背景已更新");
      } catch (err) {
        // Browser demo fallback
        if (String(err).includes("Tauri") || String(err).includes("invoke")) {
          settings = normalizeSettings({
            ...settings,
            wallpaper_path: "demo:sample",
          });
          refreshControls();
          setToast("预览：已套用示例背景（后端未接通）");
          return;
        }
        setToast(`选择背景失败：${String(err)}`);
      }
    });
    const clearBtn = document.createElement("button");
    clearBtn.type = "button";
    clearBtn.className = "btn-ghost";
    clearBtn.textContent = "移除";
    clearBtn.addEventListener("click", async () => {
      try {
        const next = await invoke<UiSettings>("clear_lock_wallpaper");
        settings = normalizeSettings(next);
        refreshControls();
        setToast("已移除背景");
      } catch {
        settings = normalizeSettings({ ...settings, wallpaper_path: null });
        refreshControls();
        setToast("预览：已清除背景（后端未接通）");
      }
    });
    actions.appendChild(pickBtn);
    actions.appendChild(clearBtn);
    pane.appendChild(actions);

    const blurRow = document.createElement("div");
    blurRow.className = "slider-row";
    blurRow.innerHTML = `<span>模糊</span>`;
    blurInput = document.createElement("input");
    blurInput.type = "range";
    blurInput.min = "0";
    blurInput.max = "100";
    blurInput.value = String(settings.wallpaper_blur ?? 16);
    syncRangeFill(blurInput);
    blurVal = document.createElement("span");
    blurVal.className = "val";
    blurVal.textContent = blurInput.value;
    blurRow.appendChild(blurInput);
    blurRow.appendChild(blurVal);
    pane.appendChild(blurRow);

    const dimRow = document.createElement("div");
    dimRow.className = "slider-row";
    dimRow.innerHTML = `<span>暗度</span>`;
    dimInput = document.createElement("input");
    dimInput.type = "range";
    dimInput.min = "0";
    dimInput.max = "100";
    dimInput.value = String(settings.wallpaper_dim ?? 48);
    syncRangeFill(dimInput);
    dimVal = document.createElement("span");
    dimVal.className = "val";
    dimVal.textContent = `${dimInput.value}%`;
    dimRow.appendChild(dimInput);
    dimRow.appendChild(dimVal);
    pane.appendChild(dimRow);

    let sliderTimer: number | null = null;
    const onSlider = () => {
      const blur = Number(blurInput!.value);
      const dim = Number(dimInput!.value);
      syncRangeFill(blurInput!);
      syncRangeFill(dimInput!);
      settings = normalizeSettings({
        ...settings,
        wallpaper_blur: blur,
        wallpaper_dim: dim,
      });
      if (blurVal) blurVal.textContent = String(blur);
      if (dimVal) dimVal.textContent = `${dim}%`;
      refreshBgPreview();
      if (sliderTimer != null) window.clearTimeout(sliderTimer);
      sliderTimer = window.setTimeout(() => {
        void pushSettings((n) => {
          n.wallpaper_blur = blur;
          n.wallpaper_dim = dim;
        });
      }, 200);
    };
    blurInput.addEventListener("input", onSlider);
    dimInput.addEventListener("input", onSlider);

    const callout = document.createElement("div");
    callout.className = "callout";
    callout.textContent =
      "建议保留一定暗度与模糊，确保翻页时钟、状态卡与 PIN 区对比度足够。";
    pane.appendChild(callout);
  }

  refreshControls();
  showPane(activePane);

  try {
    await listen<UiSettings>("settings-changed", (ev) => {
      settings = normalizeSettings(ev.payload);
      if (preview.theme) settings.theme = preview.theme;
      refreshControls();
    });
  } catch {
    // ignore
  }
  window.addEventListener("focus", () => {
    void loadSettings(preview)
      .then((latest) => {
        settings = latest;
        refreshControls();
      })
      .catch(() => {});
  });
}

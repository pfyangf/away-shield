/**
 * Away Shield webview shell.
 *
 * - `main`: unlocked control panel (Lock, settings, set PIN)
 * - `shield-primary`: stage card + PIN pad while locked
 * - `shield-sink-*`: blank frost input sink
 *
 * PIN policy: lock requires a PIN already set from the control panel.
 * The overlay only unlocks via unlock_pin — it never calls set_pin.
 */

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import {
  type StatusSnapshot,
  type UiSettings,
} from "./focus.ts";
import { destroyPinPad, renderPinPad } from "./PinPad.ts";
import { renderStageCard } from "./StageCard.ts";

const POLL_MS = 1000;

type Role = "main" | "primary" | "sink";

function detectRole(label: string): Role {
  if (label === "shield-primary") return "primary";
  if (label.startsWith("shield-sink-")) return "sink";
  return "main";
}

function applyChrome(settings: UiSettings): void {
  const root = document.documentElement;
  root.dataset.theme = settings.theme;
  root.dataset.chrome = settings.chrome;
}

async function loadSettings(): Promise<UiSettings> {
  return invoke<UiSettings>("settings");
}

async function loadSnapshot(): Promise<StatusSnapshot> {
  return invoke<StatusSnapshot>("status_snapshot");
}

export async function mountApp(root: HTMLElement): Promise<void> {
  root.innerHTML = "";
  let label = "main";
  try {
    label = getCurrentWindow().label;
  } catch {
    // Non-Tauri (unit / browser preview): treat as main.
  }
  const role = detectRole(label);
  root.className = `shell shell--${role}`;

  let settings: UiSettings;
  try {
    settings = await loadSettings();
  } catch {
    settings = {
      keep_awake: true,
      display_on: false,
      theme: "dark",
      chrome: "frost",
      hide_titles: false,
      hotkey: "Super+Shift+L",
    };
  }
  applyChrome(settings);

  if (role === "sink") {
    const frost = document.createElement("div");
    frost.className = "frost-sink";
    frost.setAttribute("aria-hidden", "true");
    root.appendChild(frost);
    return;
  }

  if (role === "primary") {
    await mountPrimary(root, settings);
    return;
  }

  await mountMain(root, settings);
}

async function mountPrimary(
  root: HTMLElement,
  settings: UiSettings,
): Promise<void> {
  const layout = document.createElement("div");
  layout.className = "lock-layout";

  const cardHost = document.createElement("div");
  cardHost.className = "lock-layout__card";

  const pinHost = document.createElement("div");
  pinHost.className = "lock-layout__pin";

  layout.appendChild(cardHost);
  layout.appendChild(pinHost);
  root.appendChild(layout);

  const refreshCard = async () => {
    try {
      const snap = await loadSnapshot();
      renderStageCard(cardHost, snap, settings);
    } catch {
      renderStageCard(
        cardHost,
        { source: "none", sessions: [], degraded: true },
        settings,
      );
    }
  };

  await refreshCard();
  const timer = window.setInterval(() => {
    void refreshCard();
  }, POLL_MS);

  // Overlay unlock only — never set_pin here (backend also rejects while locked).
  destroyPinPad(pinHost);
  renderPinPad(pinHost, {
    onSubmit: async (pin) => {
      try {
        const ok = await invoke<boolean>("unlock_pin", { pin });
        if (ok) {
          window.clearInterval(timer);
          return "ok";
        }
        return "mismatch";
      } catch {
        return "error";
      }
    },
  });

  try {
    await listen<UiSettings>("settings-changed", (ev) => {
      settings = ev.payload;
      applyChrome(settings);
      void refreshCard();
    });
  } catch {
    // ignore outside Tauri
  }
}

async function mountMain(
  root: HTMLElement,
  settings: UiSettings,
): Promise<void> {
  const panel = document.createElement("div");
  panel.className = "control-panel";

  const title = document.createElement("h1");
  title.textContent = "Away Shield";
  panel.appendChild(title);

  const subtitle = document.createElement("p");
  subtitle.className = "control-panel__sub";
  subtitle.textContent =
    "Lock the desk, keep agents awake, glance at session status.";
  panel.appendChild(subtitle);

  let pinConfigured = false;
  try {
    pinConfigured = await invoke<boolean>("has_pin");
  } catch {
    pinConfigured = false;
  }

  const lockBtn = document.createElement("button");
  lockBtn.type = "button";
  lockBtn.className = "control-panel__lock";
  lockBtn.textContent = "Lock";
  lockBtn.addEventListener("click", async () => {
    if (!pinConfigured) {
      subtitle.textContent = "Set an app PIN before locking";
      return;
    }
    lockBtn.disabled = true;
    try {
      await invoke("lock");
    } catch (err) {
      subtitle.textContent = `Lock failed: ${String(err)}`;
      lockBtn.disabled = false;
    }
  });
  panel.appendChild(lockBtn);

  // `main` is only hidden while locked, so the Lock button would otherwise
  // stay disabled after unlock. Re-enable it when the shield reports unlocked,
  // and re-sync on focus in case the event was missed.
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
      subtitle.textContent = `Lock failed: ${ev.payload}`;
      lockBtn.disabled = false;
    });
  } catch {
    // ignore outside Tauri
  }
  window.addEventListener("focus", () => {
    void syncLockButton();
  });

  const toggles = document.createElement("div");
  toggles.className = "control-panel__toggles";

  // Refs so tray / hotkey changes (`settings-changed`) can refresh the panel.
  const boolInputs = new Map<
    "keep_awake" | "display_on" | "hide_titles",
    HTMLInputElement
  >();

  const addBoolToggle = (
    key: "keep_awake" | "display_on" | "hide_titles",
    label: string,
  ) => {
    const row = document.createElement("label");
    row.className = "control-panel__row";
    const span = document.createElement("span");
    span.textContent = label;
    row.appendChild(span);
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = settings[key];
    boolInputs.set(key, input);
    input.addEventListener("change", async () => {
      const checked = input.checked;
      await pushSettings((next) => {
        next[key] = checked;
      });
    });
    row.appendChild(input);
    toggles.appendChild(row);
  };

  addBoolToggle("keep_awake", "Keep awake");
  addBoolToggle("display_on", "Display always on");
  addBoolToggle("hide_titles", "Hide task titles");

  // Theme select
  const themeRow = document.createElement("label");
  themeRow.className = "control-panel__row";
  themeRow.appendChild(document.createTextNode("Theme"));
  const themeSelect = document.createElement("select");
  for (const t of ["dark", "light"] as const) {
    const opt = document.createElement("option");
    opt.value = t;
    opt.textContent = t === "dark" ? "Dark" : "Light";
    if (settings.theme === t) opt.selected = true;
    themeSelect.appendChild(opt);
  }
  themeSelect.addEventListener("change", async () => {
    const theme = themeSelect.value as UiSettings["theme"];
    await pushSettings((next) => {
      next.theme = theme;
    });
  });
  themeRow.appendChild(themeSelect);
  toggles.appendChild(themeRow);

  // Chrome select
  const chromeRow = document.createElement("label");
  chromeRow.className = "control-panel__row";
  chromeRow.appendChild(document.createTextNode("Chrome"));
  const chromeSelect = document.createElement("select");
  for (const c of ["frost", "wallpaper", "transparent"] as const) {
    const opt = document.createElement("option");
    opt.value = c;
    opt.textContent = c;
    if (settings.chrome === c) opt.selected = true;
    chromeSelect.appendChild(opt);
  }
  chromeSelect.addEventListener("change", async () => {
    const chrome = chromeSelect.value as UiSettings["chrome"];
    await pushSettings((next) => {
      next.chrome = chrome;
    });
  });
  chromeRow.appendChild(chromeSelect);
  toggles.appendChild(chromeRow);

  panel.appendChild(toggles);

  const refreshControls = () => {
    for (const [key, input] of boolInputs) {
      input.checked = settings[key];
    }
    themeSelect.value = settings.theme;
    chromeSelect.value = settings.chrome;
    applyChrome(settings);
  };

  // Send only the edited field on top of the latest backend settings, so a
  // tray toggle made since this panel last synced is not overwritten.
  const pushSettings = async (edit: (next: UiSettings) => void) => {
    let base = settings;
    try {
      base = await loadSettings();
    } catch {
      // Non-Tauri / IPC failure: fall back to the local copy.
    }
    const next: UiSettings = { ...base };
    edit(next);
    settings = next;
    refreshControls();
    try {
      await invoke("update_settings", { next });
    } catch (err) {
      subtitle.textContent = `Settings failed: ${String(err)}`;
    }
  };

  // Tray menu toggles emit `settings-changed`; keep the panel in sync.
  try {
    await listen<UiSettings>("settings-changed", (ev) => {
      settings = { ...ev.payload };
      refreshControls();
    });
  } catch {
    // ignore outside Tauri
  }
  // Re-sync when the panel regains focus in case an event was missed.
  window.addEventListener("focus", () => {
    void loadSettings()
      .then((latest) => {
        settings = latest;
        refreshControls();
      })
      .catch(() => {});
  });

  const pinSection = document.createElement("div");
  pinSection.className = "control-panel__pin";
  const pinLabel = document.createElement("div");
  pinLabel.textContent = pinConfigured
    ? "Change app PIN"
    : "Set app PIN (required before lock)";
  pinSection.appendChild(pinLabel);

  const currentPinInput = document.createElement("input");
  currentPinInput.type = "password";
  currentPinInput.inputMode = "numeric";
  currentPinInput.placeholder = "Current PIN";
  currentPinInput.hidden = !pinConfigured;
  pinSection.appendChild(currentPinInput);

  const pinInput = document.createElement("input");
  pinInput.type = "password";
  pinInput.inputMode = "numeric";
  pinInput.placeholder = pinConfigured
    ? "New PIN (4+ digits)"
    : "PIN (4+ digits)";
  pinSection.appendChild(pinInput);

  const pinBtn = document.createElement("button");
  pinBtn.type = "button";
  pinBtn.textContent = pinConfigured ? "Change PIN" : "Save PIN";
  pinBtn.addEventListener("click", async () => {
    const pin = pinInput.value;
    if (pin.length < 4) {
      subtitle.textContent = "PIN must be at least 4 digits";
      return;
    }
    try {
      // Tauri 2 command arguments default to camelCase (`current_pin` -> `currentPin`).
      const payload: { pin: string; currentPin?: string } = { pin };
      if (pinConfigured) {
        payload.currentPin = currentPinInput.value;
      }
      await invoke("set_pin", payload);
      pinConfigured = true;
      pinLabel.textContent = "Change app PIN";
      pinBtn.textContent = "Change PIN";
      pinInput.placeholder = "New PIN (4+ digits)";
      currentPinInput.hidden = false;
      currentPinInput.value = "";
      pinInput.value = "";
      subtitle.textContent = "PIN saved — you can lock now";
    } catch (err) {
      subtitle.textContent = `PIN save failed: ${String(err)}`;
    }
  });
  pinSection.appendChild(pinBtn);
  panel.appendChild(pinSection);

  const note = document.createElement("p");
  note.className = "control-panel__note";
  note.textContent =
    "Windows Hello unlock is deferred (see issue #1). PIN is the supported unlock path. Use tray or Win+Shift+L to lock. Secondary monitors are frost sinks; enter PIN on the primary (v1).";
  panel.appendChild(note);

  root.appendChild(panel);
}

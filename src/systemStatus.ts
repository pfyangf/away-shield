import { iconBattery, iconWifi } from "./icons.ts";

/**
 * Matches Rust `system_status::SystemStatus` (plus legacy design-note aliases).
 *
 * Backend contract:
 *   battery: { present, percent, charging } | null
 *   network: { connected: bool | null, wifi: bool, signal: number | null }
 */
export interface SystemStatus {
  battery?: {
    present?: boolean;
    percent?: number | null;
    charging?: boolean;
    /** Legacy design-note alias. */
    state?: "ok" | "none" | "unknown";
  } | null;
  network?: {
    connected?: boolean | null;
    wifi?: boolean | string | null;
    signal?: number | null;
    /** Legacy design-note aliases. */
    link?: "online" | "offline" | "unknown";
    wifi_signal?: number | null;
  } | null;
}

export type WifiVisual =
  | { kind: "hidden" }
  | { kind: "off" }
  | { kind: "unknown" }
  | { kind: "connected"; bars: 0 | 1 | 2 | 3; signalKnown: boolean };

export type BatteryVisual =
  | { kind: "hidden" }
  | { kind: "ok"; percent: number; charging: boolean; low: boolean };

export function wifiBars(signal: number | null | undefined): 0 | 1 | 2 | 3 {
  if (signal == null || !Number.isFinite(signal)) return 3;
  if (signal <= 33) return 1;
  if (signal <= 66) return 2;
  return 3;
}

export function resolveWifi(status: SystemStatus | null | undefined): WifiVisual {
  const net = status?.network;
  if (!net) return { kind: "unknown" };

  // Prefer explicit design-note `link` if present, else backend `connected`.
  const connected: boolean | null =
    net.link === "online"
      ? true
      : net.link === "offline"
        ? false
        : net.link === "unknown"
          ? null
          : net.connected === true
            ? true
            : net.connected === false
              ? false
              : net.connected === null
                ? null
                : null;

  const signal =
    typeof net.signal === "number"
      ? net.signal
      : typeof net.wifi_signal === "number"
        ? net.wifi_signal
        : null;

  // Confirmed offline → slashed.
  if (connected === false) return { kind: "off" };

  // Connectivity unknown → muted icon, never slash (read-failure ≠ offline).
  if (connected === null) return { kind: "unknown" };

  // Online (ethernet or wifi). Signal may still be unreadable.
  const signalKnown = signal != null && Number.isFinite(signal);
  return {
    kind: "connected",
    bars: signalKnown ? wifiBars(signal) : 3,
    signalKnown,
  };
}

export function resolveBattery(
  status: SystemStatus | null | undefined,
): BatteryVisual {
  const bat = status?.battery;
  if (bat == null) return { kind: "hidden" };
  if (bat.state === "none" || bat.state === "unknown") return { kind: "hidden" };
  if (bat.present === false) return { kind: "hidden" };
  const percent = bat.percent;
  if (percent == null || !Number.isFinite(percent) || percent < 0 || percent > 100) {
    return { kind: "hidden" };
  }
  const charging = !!bat.charging;
  return {
    kind: "ok",
    percent: Math.round(percent),
    charging,
    low: percent <= 20 && !charging,
  };
}

export function renderSystemStatus(
  host: HTMLElement,
  status: SystemStatus | null | undefined,
): void {
  const wifi = resolveWifi(status);
  const battery = resolveBattery(status);

  const showWifi = wifi.kind !== "hidden";
  const showBat = battery.kind !== "hidden";
  if (!showWifi && !showBat) {
    host.hidden = true;
    host.innerHTML = "";
    return;
  }
  host.hidden = false;
  host.className = "sys-status";
  host.setAttribute("role", "group");
  host.setAttribute("aria-label", "系统状态");

  const parts: string[] = [];

  if (showWifi) {
    if (wifi.kind === "off") {
      parts.push(
        `<span class="sys-item sys-item--muted" role="img" title="未联网" aria-label="未联网">${iconWifi({ bars: 3, slashed: true })}</span>`,
      );
    } else if (wifi.kind === "unknown") {
      parts.push(
        `<span class="sys-item sys-item--muted" role="img" title="网络状态未知" aria-label="网络状态未知">${iconWifi({ bars: 3, muted: true })}</span>`,
      );
    } else {
      const label = wifi.signalKnown
        ? `Wi‑Fi 已连接，信号${wifi.bars === 1 ? "弱" : wifi.bars === 2 ? "中" : "强"}`
        : "已联网";
      parts.push(
        `<span class="sys-item" role="img" title="${label}" aria-label="${label}">${iconWifi({ bars: wifi.bars })}</span>`,
      );
    }
  }

  if (battery.kind === "ok") {
    const label = battery.charging
      ? `电池 ${battery.percent}%，正在充电`
      : `电池 ${battery.percent}%`;
    const style = battery.low ? ' style="color:var(--bat-low,#ff6b6b)"' : "";
    parts.push(
      `<span class="sys-item${battery.low ? " sys-item--low" : ""}" role="img" title="${label}" aria-label="${label}"${style}>${iconBattery({ percent: battery.percent, charging: battery.charging, low: battery.low })}<span class="sys-pct" aria-hidden="true">${battery.percent}%</span></span>`,
    );
  }

  host.innerHTML = parts.join("");
}

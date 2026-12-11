import type { StatusSnapshot } from "./focus.ts";
import { DEFAULT_SETTINGS, normalizeSettings, type UiSettings } from "./focus.ts";
import type { SystemStatus } from "./systemStatus.ts";

export type Role = "main" | "primary" | "sink";

export interface PreviewQuery {
  role: Role | null;
  demo: string | null;
  theme: "light" | "dark" | null;
  pane: string | null;
  status: string | null;
  expanded: boolean | null;
  wallpaper: boolean;
}

export function parsePreviewQuery(
  search = typeof location !== "undefined" ? location.search : "",
): PreviewQuery {
  const q = new URLSearchParams(search);
  const roleRaw = q.get("role") ?? q.get("label");
  let role: Role | null = null;
  if (roleRaw === "main" || roleRaw === "primary" || roleRaw === "sink") role = roleRaw;
  else if (roleRaw === "shield-primary") role = "primary";
  else if (roleRaw?.startsWith("shield-sink")) role = "sink";

  const themeRaw = q.get("theme");
  const theme =
    themeRaw === "light" || themeRaw === "dark" ? themeRaw : null;

  const expandedRaw = q.get("expanded");
  const expanded =
    expandedRaw === "1" || expandedRaw === "true"
      ? true
      : expandedRaw === "0" || expandedRaw === "false"
        ? false
        : null;

  return {
    role,
    demo: q.get("demo"),
    theme,
    pane: q.get("pane"),
    status: q.get("status"),
    expanded,
    wallpaper: q.get("wallpaper") === "1" || q.get("demo") === "bg",
  };
}

export function detectRole(label: string, preview: PreviewQuery): Role {
  if (preview.role) return preview.role;
  if (label === "shield-primary") return "primary";
  if (label.startsWith("shield-sink-")) return "sink";
  return "main";
}

export function mockSettings(preview: PreviewQuery): UiSettings {
  const base = normalizeSettings({
    ...DEFAULT_SETTINGS,
    theme: preview.theme ?? "dark",
    pin_pad_expanded:
      preview.expanded ??
      (preview.demo === "expanded" ? true : false),
  });
  if (preview.wallpaper || preview.demo === "bg") {
    // CSS gradient fallback via special marker consumed by Wallpaper.
    base.wallpaper_path = "demo:sample";
    base.wallpaper_blur = 18;
    base.wallpaper_dim = 45;
  }
  return base;
}

export function mockSnapshot(preview: PreviewQuery): StatusSnapshot {
  if (preview.demo === "empty") {
    return { source: "none", sessions: [], degraded: true };
  }
  if (preview.demo === "running" || preview.demo === "bg" || preview.role === "sink") {
    return {
      source: "claude_code",
      degraded: false,
      sessions: [
        {
          id: "1",
          tool: "claude_code",
          title: "整理文档索引",
          state: "running",
          started_at_ms: Date.now() - 60_000,
        },
      ],
    };
  }
  return {
    source: "clawd",
    degraded: false,
    sessions: [
      {
        id: "w",
        tool: "clawd",
        title: "重构认证中间件",
        state: "waiting_approval",
        started_at_ms: Date.now() - 120_000,
        approval_kind: "shell",
      },
      {
        id: "r",
        tool: "claude",
        title: "其他任务",
        state: "running",
        started_at_ms: Date.now() - 30_000,
      },
    ],
  };
}

export function mockSystemStatus(preview: PreviewQuery): SystemStatus {
  const key = preview.status ?? preview.demo ?? "default";
  switch (key) {
    case "charging":
    case "v-charging":
      return {
        battery: { present: true, percent: 64, charging: true },
        network: { connected: true, wifi: true, signal: 55 },
      };
    case "low":
    case "v-low":
      return {
        battery: { present: true, percent: 12, charging: false },
        network: { connected: true, wifi: true, signal: 80 },
      };
    case "nobat":
    case "v-nobat":
      return {
        battery: null,
        network: { connected: true, wifi: true, signal: 90 },
      };
    case "weak":
    case "v-weak":
      return {
        battery: { present: true, percent: 82, charging: false },
        network: { connected: true, wifi: true, signal: 20 },
      };
    case "off":
    case "v-off":
      return {
        battery: { present: true, percent: 82, charging: false },
        network: { connected: false, wifi: false, signal: null },
      };
    case "unknown":
    case "v-unknown":
      return {
        battery: { present: true, percent: 82, charging: false },
        network: { connected: null, wifi: null, signal: null },
      };
    case "none":
      return { battery: null, network: null };
    case "bg":
      return {
        battery: { present: true, percent: 64, charging: true },
        network: { connected: true, wifi: true, signal: 55 },
      };
    default:
      return {
        battery: { present: true, percent: 82, charging: false },
        network: { connected: true, wifi: true, signal: 90 },
      };
  }
}

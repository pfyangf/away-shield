/** Mirrors Rust `domain::session::focus_session` / `running_others_count`. */

export type SessionState =
  | "running"
  | "waiting_approval"
  | "completed"
  | "failed"
  | "idle";

export interface SessionSummary {
  id: string;
  tool: string;
  title?: string | null;
  state: SessionState;
  started_at_ms?: number | null;
  approval_kind?: string | null;
}

export interface StatusSnapshot {
  source: string;
  sessions: SessionSummary[];
  degraded: boolean;
}

export interface UiSettings {
  keep_awake: boolean;
  display_on: boolean;
  theme: "light" | "dark";
  chrome: "frost" | "wallpaper" | "transparent";
  hide_titles: boolean;
  hotkey: string;
  /** Absolute path to lock wallpaper, or null/undefined when unset. */
  wallpaper_path?: string | null;
  /** Blur strength 0–100 (applied as CSS px). Default 16. */
  wallpaper_blur?: number;
  /** Dim overlay 0–100. Default 48. */
  wallpaper_dim?: number;
  /** Remember soft PIN pad expanded. Default false. */
  pin_pad_expanded?: boolean;
}

export const DEFAULT_SETTINGS: UiSettings = {
  keep_awake: true,
  display_on: false,
  theme: "dark",
  chrome: "frost",
  hide_titles: false,
  hotkey: "Super+Shift+L",
  wallpaper_path: null,
  wallpaper_blur: 16,
  wallpaper_dim: 48,
  pin_pad_expanded: false,
};

export function normalizeSettings(raw: Partial<UiSettings> | null | undefined): UiSettings {
  const s = { ...DEFAULT_SETTINGS, ...(raw ?? {}) };
  s.wallpaper_blur =
    typeof s.wallpaper_blur === "number" && Number.isFinite(s.wallpaper_blur)
      ? Math.max(0, Math.min(100, Math.round(s.wallpaper_blur)))
      : 16;
  s.wallpaper_dim =
    typeof s.wallpaper_dim === "number" && Number.isFinite(s.wallpaper_dim)
      ? Math.max(0, Math.min(100, Math.round(s.wallpaper_dim)))
      : 48;
  s.pin_pad_expanded = !!s.pin_pad_expanded;
  if (s.wallpaper_path === "") s.wallpaper_path = null;
  return s;
}

/** Any waiting_approval wins (oldest started); else newest running/idle. */
export function focusSession(
  sessions: SessionSummary[],
): SessionSummary | undefined {
  const waiting = sessions
    .filter((s) => s.state === "waiting_approval")
    .sort(
      (a, b) =>
        (a.started_at_ms ?? Number.MAX_SAFE_INTEGER) -
        (b.started_at_ms ?? Number.MAX_SAFE_INTEGER),
    );
  if (waiting[0]) return waiting[0];

  const active = sessions
    .filter((s) => s.state === "running" || s.state === "idle")
    .sort(
      (a, b) => (b.started_at_ms ?? 0) - (a.started_at_ms ?? 0),
    );
  return active[0];
}

export function runningOthersCount(
  sessions: SessionSummary[],
  focalId: string,
): number {
  return sessions.filter(
    (s) => s.id !== focalId && s.state === "running",
  ).length;
}

export function displayTitle(
  session: SessionSummary | undefined,
  hideTitles: boolean,
): string {
  if (!session) return "未检测到 AI 会话";
  if (hideTitles) return session.tool;
  return session.title?.trim() || session.tool;
}

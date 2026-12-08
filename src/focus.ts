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

import {
  displayTitle,
  focusSession,
  runningOthersCount,
  type SessionSummary,
  type StatusSnapshot,
  type UiSettings,
} from "./focus.ts";

export interface StageCardModel {
  focal: SessionSummary | undefined;
  others: number;
  titleText: string;
  waiting: boolean;
  empty: boolean;
  source: string;
  degraded: boolean;
  stateLabel: string;
  approvalKind: string | null;
}

export function buildStageCardModel(
  snapshot: StatusSnapshot,
  settings: Pick<UiSettings, "hide_titles">,
): StageCardModel {
  const focal = focusSession(snapshot.sessions);
  const others = focal
    ? runningOthersCount(snapshot.sessions, focal.id)
    : snapshot.sessions.filter((s) => s.state === "running").length;
  const waiting = focal?.state === "waiting_approval";
  return {
    focal,
    others,
    titleText: displayTitle(focal, settings.hide_titles),
    waiting: !!waiting,
    empty: !focal,
    source: snapshot.source,
    degraded: snapshot.degraded,
    stateLabel: focal ? stateLabel(focal.state) : "idle",
    approvalKind: focal?.approval_kind ?? null,
  };
}

function stateLabel(state: SessionSummary["state"]): string {
  switch (state) {
    case "waiting_approval":
      return "Waiting for approval";
    case "running":
      return "Running";
    case "idle":
      return "Idle";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    default:
      return state;
  }
}

/** Render the centered stage card. No Allow/Deny controls. */
export function renderStageCard(
  host: HTMLElement,
  snapshot: StatusSnapshot,
  settings: Pick<UiSettings, "hide_titles">,
): StageCardModel {
  const model = buildStageCardModel(snapshot, settings);
  host.innerHTML = "";
  host.className = "stage-card" + (model.waiting ? " stage-card--waiting" : "");

  const badge = document.createElement("div");
  badge.className = "stage-card__badge";
  badge.textContent = model.waiting
    ? "Needs approval"
    : model.empty
      ? "No session"
      : model.stateLabel;
  host.appendChild(badge);

  const title = document.createElement("h1");
  title.className = "stage-card__title";
  title.textContent = model.titleText;
  host.appendChild(title);

  if (model.focal && !settings.hide_titles) {
    const tool = document.createElement("div");
    tool.className = "stage-card__tool";
    tool.textContent = model.focal.tool;
    host.appendChild(tool);
  }

  if (model.waiting && model.approvalKind) {
    const kind = document.createElement("div");
    kind.className = "stage-card__approval";
    kind.textContent = model.approvalKind;
    host.appendChild(kind);
  }

  if (model.others > 0) {
    const others = document.createElement("div");
    others.className = "stage-card__others";
    others.textContent = `${model.others} other session${model.others === 1 ? "" : "s"} running`;
    host.appendChild(others);
  }

  const meta = document.createElement("div");
  meta.className = "stage-card__meta";
  meta.textContent = model.degraded
    ? `Source: ${model.source} (degraded)`
    : `Source: ${model.source}`;
  host.appendChild(meta);

  // Remind-only: never add Allow/Deny.
  return model;
}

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

export interface StageCardOptions {
  /** Secondary monitor: append unlock reminder in meta. */
  sink?: boolean;
  /** Compact padding when soft keyboard is expanded. */
  compact?: boolean;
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
    stateLabel: focal ? stateLabel(focal.state) : "空闲",
    approvalKind: focal?.approval_kind ?? null,
  };
}

function stateLabel(state: SessionSummary["state"]): string {
  switch (state) {
    case "waiting_approval":
      return "需要审批";
    case "running":
      return "运行中";
    case "idle":
      return "空闲";
    case "completed":
      return "已完成";
    case "failed":
      return "失败";
    default:
      return state;
  }
}

/** Render the centered stage card. No Allow/Deny controls. */
export function renderStageCard(
  host: HTMLElement,
  snapshot: StatusSnapshot,
  settings: Pick<UiSettings, "hide_titles">,
  options: StageCardOptions = {},
): StageCardModel {
  const model = buildStageCardModel(snapshot, settings);
  host.innerHTML = "";
  host.className =
    "stage-card" +
    (model.waiting ? " stage-card--waiting" : "") +
    (options.compact ? " stage-card--compact" : "");

  const badge = document.createElement("div");
  badge.className =
    "stage-card__badge" + (model.waiting ? " waiting" : "");
  badge.textContent = model.waiting
    ? "需要审批"
    : model.empty
      ? "无会话"
      : model.stateLabel;
  host.appendChild(badge);

  const title = document.createElement("h1");
  title.className = "stage-card__title";
  title.textContent = model.titleText;
  host.appendChild(title);

  const compact = !!options.compact && !options.sink;
  const showTool = !!model.focal && !settings.hide_titles;
  const sourceText = model.degraded
    ? `来源：${model.source}（降级）`
    : `来源：${model.source}`;

  if (compact) {
    // Expanded keypad: design 04 merges tool + approval kind on one line,
    // and source + other-session count on the next ("另有 N 个会话").
    const detail: string[] = [];
    if (showTool && model.focal) detail.push(model.focal.tool);
    if (model.waiting && model.approvalKind) detail.push(model.approvalKind);
    if (detail.length > 0) {
      const line = document.createElement("div");
      line.className = "stage-card__tool";
      line.textContent = detail.join(" · ");
      host.appendChild(line);
    }

    const meta = document.createElement("div");
    meta.className = "stage-card__meta";
    meta.textContent =
      model.others > 0
        ? `${sourceText} · 另有 ${model.others} 个会话`
        : sourceText;
    host.appendChild(meta);
    return model;
  }

  if (showTool && model.focal) {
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
    others.textContent = `另有 ${model.others} 个会话在运行`;
    host.appendChild(others);
  }

  const meta = document.createElement("div");
  meta.className = "stage-card__meta";
  meta.textContent = options.sink
    ? `${sourceText} · 请在主屏解锁`
    : sourceText;
  host.appendChild(meta);

  return model;
}

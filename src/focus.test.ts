import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  buildStageCardModel,
} from "./StageCard.ts";
import {
  displayTitle,
  focusSession,
  runningOthersCount,
  type SessionSummary,
  type StatusSnapshot,
} from "./focus.ts";

function s(
  id: string,
  state: SessionSummary["state"],
  tool: string,
  started: number,
  title?: string,
): SessionSummary {
  return {
    id,
    tool,
    title: title ?? null,
    state,
    started_at_ms: started,
    approval_kind: state === "waiting_approval" ? "Bash" : null,
  };
}

describe("focusSession", () => {
  it("prefers waiting_approval over newer running", () => {
    const sessions = [
      s("a", "running", "claude", 200),
      s("b", "waiting_approval", "codex", 100),
    ];
    const focal = focusSession(sessions);
    assert.equal(focal?.id, "b");
  });

  it("picks newest running when none waiting", () => {
    const sessions = [
      s("a", "running", "claude", 100),
      s("b", "running", "codex", 300),
      s("c", "completed", "claude", 400),
    ];
    assert.equal(focusSession(sessions)?.id, "b");
  });
});

describe("StageCard waiting rendering model", () => {
  it("marks waiting with high-contrast flag and strips title when hidden", () => {
    const snapshot: StatusSnapshot = {
      source: "clawd",
      degraded: false,
      sessions: [
        s("w", "waiting_approval", "Claude Code", 1, "secret project"),
        s("r", "running", "Codex", 2, "other"),
      ],
    };
    const shown = buildStageCardModel(snapshot, { hide_titles: false });
    assert.equal(shown.waiting, true);
    assert.equal(shown.titleText, "secret project");
    assert.equal(shown.others, 1);
    assert.equal(shown.approvalKind, "Bash");

    const hidden = buildStageCardModel(snapshot, { hide_titles: true });
    assert.equal(hidden.titleText, "Claude Code");
    assert.equal(displayTitle(hidden.focal, true), "Claude Code");
    assert.equal(runningOthersCount(snapshot.sessions, "w"), 1);
  });
});

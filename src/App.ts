/**
 * Blank shell for the first overlay webview.
 * Later tasks mount the centered status card (StageCard) and PIN pad here.
 */

export interface ShellSnapshot {
  source: "none" | "clawd" | "fallback";
  sessions: unknown[];
}

export function mountApp(root: HTMLElement, snapshot?: ShellSnapshot): void {
  root.innerHTML = "";
  root.className = "shell";

  if (!snapshot) {
    return;
  }

  const pre = document.createElement("pre");
  pre.className = "shell-json";
  pre.textContent = JSON.stringify(snapshot, null, 2);
  root.appendChild(pre);
}

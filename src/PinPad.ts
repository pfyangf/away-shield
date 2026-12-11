import {
  iconAlert,
  iconBackspace,
  iconEnter,
  iconKeyboard,
  iconLock,
} from "./icons.ts";

export interface PinPadOptions {
  /** Unlock-only. Overlay never sets a PIN (see App + set_pin command policy). */
  onSubmit: (pin: string) => Promise<"ok" | "mismatch" | "error">;
  /**
   * Soft pad starts expanded when true. Default false. The lock screen always
   * passes false: every lock starts with the pad collapsed (see App.ts).
   */
  expanded?: boolean;
  /** Persist expand preference (best-effort). */
  onExpandedChange?: (expanded: boolean) => void;
  /** Force first paint into error cooldown (browser demo). */
  demoError?: boolean;
}

const COOLDOWN_BASE_MS = 3000;
const CIRC = 2 * Math.PI * 12.5; // r=12.5

type HostExt = HTMLElement & {
  __pinKeyHandler?: (ev: KeyboardEvent) => void;
  __pinCleanup?: () => void;
  /** Give the PIN pad keyboard focus (called by the lock surface). */
  __pinFocus?: () => void;
};

const FULLWIDTH_ZERO = 0xff10;

/**
 * Map a keydown to a PIN action. Uses ev.key first, then ev.code, so the
 * numeric keypad and IME-processed keys ("Process" / keyCode 229) still work:
 * - main row "0"–"9" (ev.key), or ev.code Digit0–Digit9 when ev.key is not a
 *   character (Process / Unidentified / Dead) and Shift is not held
 * - numeric keypad: ev.code Numpad0–Numpad9 (NumLock on or off)
 * - Backspace, Enter (main) and NumpadEnter
 * Full-width digits (０–９, some IMEs) are accepted too.
 */
export function pinActionFromKey(
  ev: Pick<KeyboardEvent, "key" | "code" | "shiftKey">,
): { type: "digit"; digit: string } | { type: "backspace" } | { type: "enter" } | null {
  const key = ev.key ?? "";
  const code = ev.code ?? "";
  if (key.length === 1 && key >= "0" && key <= "9") {
    return { type: "digit", digit: key };
  }
  if (key.length === 1) {
    const fw = key.charCodeAt(0) - FULLWIDTH_ZERO;
    if (fw >= 0 && fw <= 9) return { type: "digit", digit: String(fw) };
  }
  const numpad = /^Numpad([0-9])$/.exec(code);
  if (numpad) return { type: "digit", digit: numpad[1] };
  const row = /^Digit([0-9])$/.exec(code);
  if (
    row &&
    !ev.shiftKey &&
    (key === "Process" || key === "Unidentified" || key === "Dead" || key === "")
  ) {
    return { type: "digit", digit: row[1] };
  }
  if (key === "Backspace" || code === "Backspace") return { type: "backspace" };
  if (key === "Enter" || code === "Enter" || code === "NumpadEnter") {
    return { type: "enter" };
  }
  return null;
}

/** Focus the PIN pad inside a lock-surface host, if one is mounted. */
export function focusPinPad(host: HTMLElement | null | undefined): void {
  (host as HostExt | null | undefined)?.__pinFocus?.();
}

/** Numeric PIN pad: collapsed by default, icon-first, with error cooldown. */
export function renderPinPad(host: HTMLElement, options: PinPadOptions): void {
  destroyPinPad(host);
  const h = host as HostExt;
  host.className = "unlock-zone";

  let buffer = "";
  let expanded = !!options.expanded;
  let cooldownUntil = 0;
  let failCount = 0;
  let demoFrozen = false;
  let cooldownTimer: number | null = null;
  let cooldownRaf: number | null = null;

  const head = document.createElement("div");
  head.className = "unlock-head";

  const lockMark = document.createElement("span");
  lockMark.className = "lock-mark";
  lockMark.setAttribute("role", "img");
  lockMark.title = "已锁定，请输入 PIN";
  lockMark.setAttribute("aria-label", "已锁定，请输入 PIN");
  lockMark.innerHTML = iconLock();
  head.appendChild(lockMark);

  const dots = document.createElement("div");
  dots.className = "unlock-dots";
  dots.setAttribute("aria-label", "PIN 输入");
  head.appendChild(dots);

  const sep = document.createElement("span");
  sep.className = "unlock-sep";
  sep.hidden = true;
  head.appendChild(sep);

  const status = document.createElement("span");
  status.className = "unlock-status unlock-status--error";
  status.setAttribute("role", "alert");
  status.hidden = true;
  head.appendChild(status);

  const cooldown = document.createElement("div");
  cooldown.className = "cooldown";
  cooldown.hidden = true;

  const cooldownBar = document.createElement("div");
  cooldownBar.className = "cooldown-bar";
  cooldownBar.setAttribute("aria-hidden", "true");
  cooldownBar.hidden = true;
  cooldownBar.innerHTML = "<span></span>";

  const actions = document.createElement("div");
  actions.className = "unlock-actions";

  const toggleBtn = document.createElement("button");
  toggleBtn.type = "button";
  toggleBtn.className = "icon-btn";
  toggleBtn.innerHTML = iconKeyboard();
  actions.appendChild(toggleBtn);

  const keys = document.createElement("div");
  keys.className = "pin-keys";
  keys.hidden = true;

  // PIN slots drawn as elements (not text glyphs): empty slots are short
  // underlines, entered slots show a solid dot. Filled left to right.
  const MIN_SLOTS = 4;
  const MAX_PIN = 12;
  dots.setAttribute("role", "img");
  const refreshDots = () => {
    const filled = Math.min(buffer.length, MAX_PIN);
    const total = Math.max(MIN_SLOTS, filled);
    dots.textContent = "";
    for (let i = 0; i < total; i++) {
      const slot = document.createElement("span");
      slot.className =
        "pin-slot" + (i < filled ? " pin-slot--filled" : "");
      slot.setAttribute("aria-hidden", "true");
      dots.appendChild(slot);
    }
    const label = `PIN 输入，已输入 ${filled} 位`;
    dots.setAttribute("aria-label", label);
    dots.title = label;
  };

  const inCooldown = () => Date.now() < cooldownUntil;

  const clearErrorVisual = () => {
    host.classList.remove("unlock-zone--error");
    status.hidden = true;
    status.innerHTML = "";
    sep.hidden = true;
    cooldown.hidden = true;
    cooldownBar.hidden = true;
    cooldown.innerHTML = "";
    toggleBtn.disabled = false;
  };

  const paintCooldown = (totalMs: number) => {
    const leftMs = Math.max(0, cooldownUntil - Date.now());
    const secs = demoFrozen ? 3 : Math.ceil(leftMs / 1000);
    const progress = demoFrozen
      ? 0.35
      : totalMs <= 0
        ? 1
        : 1 - leftMs / totalMs;
    const offset = CIRC * (1 - progress);
    cooldown.hidden = false;
    cooldownBar.hidden = false;
    cooldown.setAttribute("role", "timer");
    cooldown.setAttribute("aria-label", `请等待 ${secs} 秒后再试`);
    cooldown.title = `请等待 ${secs} 秒后再试`;
    cooldown.innerHTML = `<span class="cooldown-ring" aria-hidden="true"><svg viewBox="0 0 30 30"><circle cx="15" cy="15" r="12.5" fill="none" stroke="rgba(255,255,255,0.14)" stroke-width="3"/><circle cx="15" cy="15" r="12.5" fill="none" stroke="#ff7b7b" stroke-width="3" stroke-linecap="round" stroke-dasharray="${CIRC.toFixed(1)}" stroke-dashoffset="${offset.toFixed(1)}"/></svg><span class="num">${secs}</span></span>`;
    const bar = cooldownBar.querySelector("span");
    if (bar) bar.style.width = `${Math.round(progress * 100)}%`;
  };

  const endCooldown = () => {
    if (cooldownTimer != null) {
      window.clearTimeout(cooldownTimer);
      cooldownTimer = null;
    }
    if (cooldownRaf != null) {
      window.clearInterval(cooldownRaf);
      cooldownRaf = null;
    }
    cooldownUntil = 0;
    clearErrorVisual();
    refreshDots();
  };

  const startCooldown = (ms: number) => {
    host.classList.add("unlock-zone--error");
    sep.hidden = false;
    status.hidden = false;
    status.innerHTML = `${iconAlert()}<span>PIN 错误</span>`;
    toggleBtn.disabled = true;
    if (expanded) {
      // Keep pad visible but block submit via inCooldown checks.
    }
    const total = ms;
    cooldownUntil = Date.now() + ms;
    paintCooldown(total);
    if (cooldownRaf != null) window.clearInterval(cooldownRaf);
    cooldownRaf = window.setInterval(() => {
      if (!inCooldown()) {
        endCooldown();
        return;
      }
      paintCooldown(total);
    }, 100);
    if (cooldownTimer != null) window.clearTimeout(cooldownTimer);
    cooldownTimer = window.setTimeout(() => endCooldown(), ms + 20);
  };

  const setExpanded = (next: boolean, notify = true) => {
    expanded = next;
    keys.hidden = !expanded;
    toggleBtn.classList.toggle("icon-btn--on", expanded);
    toggleBtn.setAttribute("aria-expanded", expanded ? "true" : "false");
    toggleBtn.title = expanded ? "隐藏数字键盘" : "显示数字键盘";
    toggleBtn.setAttribute(
      "aria-label",
      expanded ? "隐藏数字键盘" : "显示数字键盘",
    );
    host.classList.toggle("unlock-zone--expanded", expanded);
    if (notify) options.onExpandedChange?.(expanded);
  };

  toggleBtn.addEventListener("click", () => {
    if (inCooldown()) return;
    setExpanded(!expanded);
  });

  const push = (ch: string) => {
    if (inCooldown()) return;
    if (buffer.length >= 12) return;
    buffer += ch;
    refreshDots();
    if (!status.hidden && !inCooldown()) clearErrorVisual();
  };

  const backspace = () => {
    if (inCooldown()) return;
    buffer = buffer.slice(0, -1);
    refreshDots();
  };

  const submit = async () => {
    if (inCooldown()) return;
    if (buffer.length < 4) {
      // Soft hint via title only — keep icon-first UI.
      dots.title = "PIN 至少 4 位";
      return;
    }
    dots.title = "";
    try {
      const result = await options.onSubmit(buffer);
      if (result === "ok") {
        buffer = "";
        refreshDots();
        clearErrorVisual();
        return;
      }
      buffer = "";
      refreshDots();
      failCount += 1;
      const ms = COOLDOWN_BASE_MS * Math.min(failCount, 3);
      startCooldown(ms);
      if (result === "error") {
        // same visual as mismatch
      }
    } catch {
      buffer = "";
      refreshDots();
      failCount += 1;
      startCooldown(COOLDOWN_BASE_MS * Math.min(failCount, 3));
    }
  };

  for (const label of ["1", "2", "3", "4", "5", "6", "7", "8", "9", "back", "0", "ok"]) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pin-key";
    if (label === "back") {
      btn.classList.add("pin-key--muted");
      btn.title = "退格";
      btn.setAttribute("aria-label", "退格");
      btn.innerHTML = iconBackspace();
      btn.addEventListener("click", () => backspace());
    } else if (label === "ok") {
      btn.classList.add("pin-key--ok");
      btn.title = "确认解锁";
      btn.setAttribute("aria-label", "确认解锁");
      btn.innerHTML = iconEnter();
      btn.addEventListener("click", () => void submit());
    } else {
      btn.textContent = label;
      btn.addEventListener("click", () => push(label));
    }
    keys.appendChild(btn);
  }

  // Keyboard sink: an invisible, readonly text field that holds focus while the
  // lock screen is up. Key events then target a real editable element instead of
  // <body> or a <button>, which is more reliable inside WebView2 and gives an
  // IME a composition target. readonly keeps OS touch keyboards away; the
  // keydown handler below does the actual input.
  const capture = document.createElement("input");
  capture.type = "text";
  capture.className = "pin-capture";
  capture.readOnly = true;
  capture.tabIndex = -1;
  capture.autocomplete = "off";
  capture.setAttribute("aria-hidden", "true");
  capture.setAttribute("inputmode", "none");

  const focusCapture = () => {
    try {
      window.focus();
    } catch {
      // ignore
    }
    try {
      capture.focus({ preventScroll: true });
    } catch {
      capture.focus();
    }
  };

  host.appendChild(head);
  host.appendChild(cooldown);
  host.appendChild(cooldownBar);
  host.appendChild(actions);
  host.appendChild(keys);
  host.appendChild(capture);

  refreshDots();
  setExpanded(expanded, false);

  let lastEnterAt = 0;
  const onKey = (ev: KeyboardEvent) => {
    if (ev.ctrlKey || ev.altKey || ev.metaKey) return;
    // Keys aimed at an editable field that is not our sink keep their default.
    const target = ev.target as HTMLElement | null;
    if (
      target &&
      target !== capture &&
      (target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target.isContentEditable)
    ) {
      return;
    }
    const action = pinActionFromKey(ev);
    if (!action) return;
    ev.preventDefault();
    if (action.type === "digit") {
      push(action.digit);
    } else if (action.type === "backspace") {
      backspace();
    } else {
      // Enter pressed while an on-screen key has focus also "clicks" that
      // button; ignore the duplicate keydown some engines then deliver.
      const now = Date.now();
      if (ev.repeat && now - lastEnterAt < 250) return;
      lastEnterAt = now;
      void submit();
    }
  };
  // Capture phase: nothing between the target and window can swallow the key.
  window.addEventListener("keydown", onKey, true);
  h.__pinKeyHandler = onKey;

  // Focus the sink once the pad is mounted, again on the next frames (the
  // window may still be activating), and whenever the user clicks anywhere on
  // the lock screen, so physical-keyboard typing works with the pad collapsed.
  focusCapture();
  const raf = window.requestAnimationFrame(() => focusCapture());
  // Retry shortly after mount: the overlay window may still be activating.
  const focusTimers = [60, 250, 800].map((ms) =>
    window.setTimeout(() => focusCapture(), ms),
  );
  const onPointerUp = () => {
    // Runs after the click landed on the button; take focus back from it.
    window.setTimeout(() => focusCapture(), 0);
  };
  const onWindowFocus = () => focusCapture();
  window.addEventListener("pointerup", onPointerUp, true);
  window.addEventListener("focus", onWindowFocus);
  document.addEventListener("visibilitychange", onWindowFocus);
  h.__pinFocus = focusCapture;

  h.__pinCleanup = () => {
    if (cooldownTimer != null) window.clearTimeout(cooldownTimer);
    if (cooldownRaf != null) window.clearInterval(cooldownRaf);
    window.cancelAnimationFrame(raf);
    for (const t of focusTimers) window.clearTimeout(t);
    window.removeEventListener("pointerup", onPointerUp, true);
    window.removeEventListener("focus", onWindowFocus);
    document.removeEventListener("visibilitychange", onWindowFocus);
  };

  if (options.demoError) {
    // Browser / screenshot preview: freeze error UI at "3" without
    // letting headless virtual time clear the state mid-capture.
    failCount = 1;
    demoFrozen = true;
    startCooldown(60 * 60 * 1000);
  }
}

export function destroyPinPad(host: HTMLElement): void {
  const h = host as HostExt;
  if (h.__pinKeyHandler) {
    window.removeEventListener("keydown", h.__pinKeyHandler, true);
    delete h.__pinKeyHandler;
  }
  delete h.__pinFocus;
  h.__pinCleanup?.();
  delete h.__pinCleanup;
  host.innerHTML = "";
}

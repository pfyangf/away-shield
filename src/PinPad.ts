export interface PinPadOptions {
  mode: "unlock" | "set";
  hasPin: boolean;
  onSubmit: (pin: string) => Promise<"ok" | "mismatch" | "error">;
  onSetPin?: (pin: string) => Promise<"ok" | "error">;
}

/** Numeric PIN pad for unlock (and first-time set when no PIN exists). */
export function renderPinPad(host: HTMLElement, options: PinPadOptions): void {
  host.innerHTML = "";
  host.className = "pin-pad";

  let buffer = "";
  const status = document.createElement("div");
  status.className = "pin-pad__status";
  status.textContent = options.hasPin
    ? "Enter PIN to unlock"
    : "Set an app PIN";

  const dots = document.createElement("div");
  dots.className = "pin-pad__dots";
  const refreshDots = () => {
    dots.textContent = buffer.length === 0 ? "····" : "•".repeat(Math.min(buffer.length, 12));
  };
  refreshDots();

  const keys = document.createElement("div");
  keys.className = "pin-pad__keys";

  const push = (ch: string) => {
    if (buffer.length >= 12) return;
    buffer += ch;
    refreshDots();
    status.textContent = options.hasPin ? "Enter PIN to unlock" : "Set an app PIN";
    status.classList.remove("pin-pad__status--error");
  };

  const backspace = () => {
    buffer = buffer.slice(0, -1);
    refreshDots();
  };

  const submit = async () => {
    if (buffer.length < 4) {
      status.textContent = "PIN must be at least 4 digits";
      status.classList.add("pin-pad__status--error");
      return;
    }
    status.textContent = "Checking…";
    try {
      if (!options.hasPin && options.onSetPin) {
        const setResult = await options.onSetPin(buffer);
        if (setResult !== "ok") {
          status.textContent = "Could not save PIN";
          status.classList.add("pin-pad__status--error");
          return;
        }
        // After setting, also unlock/clear lock path via onSubmit with same PIN.
      }
      const result = await options.onSubmit(buffer);
      if (result === "ok") {
        status.textContent = "Unlocked";
        buffer = "";
        refreshDots();
        return;
      }
      if (result === "mismatch") {
        status.textContent = "Wrong PIN";
        status.classList.add("pin-pad__status--error");
        buffer = "";
        refreshDots();
        return;
      }
      status.textContent = "Unlock failed";
      status.classList.add("pin-pad__status--error");
    } catch {
      status.textContent = "Unlock failed";
      status.classList.add("pin-pad__status--error");
    }
  };

  for (const label of ["1", "2", "3", "4", "5", "6", "7", "8", "9", "⌫", "0", "OK"]) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pin-pad__key";
    btn.textContent = label;
    btn.addEventListener("click", () => {
      if (label === "⌫") backspace();
      else if (label === "OK") void submit();
      else push(label);
    });
    keys.appendChild(btn);
  }

  host.appendChild(status);
  host.appendChild(dots);
  host.appendChild(keys);

  // Keyboard support when the overlay has focus.
  const onKey = (ev: KeyboardEvent) => {
    if (ev.key >= "0" && ev.key <= "9") {
      push(ev.key);
      ev.preventDefault();
    } else if (ev.key === "Backspace") {
      backspace();
      ev.preventDefault();
    } else if (ev.key === "Enter") {
      void submit();
      ev.preventDefault();
    }
  };
  window.addEventListener("keydown", onKey);
  (host as HTMLElement & { __pinKeyHandler?: (ev: KeyboardEvent) => void }).__pinKeyHandler = onKey;
}

export function destroyPinPad(host: HTMLElement): void {
  const h = host as HTMLElement & { __pinKeyHandler?: (ev: KeyboardEvent) => void };
  if (h.__pinKeyHandler) {
    window.removeEventListener("keydown", h.__pinKeyHandler);
    delete h.__pinKeyHandler;
  }
  host.innerHTML = "";
}

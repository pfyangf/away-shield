const WEEKDAYS = [
  "星期日",
  "星期一",
  "星期二",
  "星期三",
  "星期四",
  "星期五",
  "星期六",
];

export function formatZhDate(d: Date): string {
  return `${d.getMonth() + 1}月${d.getDate()}日 ${WEEKDAYS[d.getDay()]}`;
}

export function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** Flip-style hour/minute clock (no seconds). Returns a stop() disposer. */
export function mountFlipClock(host: HTMLElement, now: () => Date = () => new Date()): () => void {
  host.className = "flip-clock";
  host.innerHTML = `
    <div class="flip-row">
      <div class="flip-card"><div class="flip-digit" data-part="hh">00</div></div>
      <div class="flip-colon">:</div>
      <div class="flip-card"><div class="flip-digit" data-part="mm">00</div></div>
    </div>
    <div class="flip-date" data-part="date"></div>
  `;
  const hh = host.querySelector<HTMLElement>('[data-part="hh"]')!;
  const mm = host.querySelector<HTMLElement>('[data-part="mm"]')!;
  const dateEl = host.querySelector<HTMLElement>('[data-part="date"]')!;

  const tick = () => {
    const d = now();
    hh.textContent = pad2(d.getHours());
    mm.textContent = pad2(d.getMinutes());
    dateEl.textContent = formatZhDate(d);
  };
  tick();
  const id = window.setInterval(tick, 1000);
  return () => window.clearInterval(id);
}

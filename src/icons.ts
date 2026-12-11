/** Inline SVG icons for the lock screen (stroke = currentColor). */

const SVG_ATTR =
  'viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"';

function svg(cls: string, body: string): string {
  return `<svg class="ico ${cls}" ${SVG_ATTR}>${body}</svg>`;
}

export function iconLock(): string {
  return svg(
    "ico--lock",
    `<rect x="4.5" y="10.5" width="15" height="10" rx="2.5"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/><circle cx="12" cy="15" r="1.3" fill="currentColor" stroke="none"/><path d="M12 16.2v1.8"/>`,
  );
}

export function iconKeyboard(): string {
  return svg(
    "ico--kbd",
    `<rect x="2.5" y="5.5" width="19" height="13" rx="2.5"/><path d="M6 9h.01M9.5 9h.01M13 9h.01M16.5 9h.01M6 12.5h.01M9.5 12.5h.01M13 12.5h.01M16.5 12.5h.01M8 15.8h8" stroke-width="2.2"/>`,
  );
}

export function iconBackspace(): string {
  return svg(
    "ico--key",
    `<path d="M8.5 5.5h11a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-11l-6-6.5z"/><path d="M12 9.5l5 5M17 9.5l-5 5"/>`,
  );
}

export function iconEnter(): string {
  return svg(
    "ico--key",
    `<path d="M19.5 5.5v6.5a3 3 0 0 1-3 3H5"/><path d="M9 11l-4 4 4 4"/>`,
  );
}

export function iconAlert(): string {
  return svg(
    "ico--alert",
    `<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5"/><path d="M12 16.5h.01" stroke-width="2.4"/>`,
  );
}

/** Wi-Fi arcs; `bars` 0–3 (0 = center only). */
export function iconWifi(opts: {
  bars?: 0 | 1 | 2 | 3;
  slashed?: boolean;
  muted?: boolean;
} = {}): string {
  const bars = opts.bars ?? 3;
  const arcs: string[] = [
    `<circle cx="12" cy="18.6" r="1.25" fill="currentColor" stroke="none"/>`,
  ];
  if (bars >= 1) arcs.push(`<path d="M8.6 15.2a4.8 4.8 0 0 1 6.8 0"/>`);
  if (bars >= 2) arcs.push(`<path d="M5.4 12a9.3 9.3 0 0 1 13.2 0"/>`);
  if (bars >= 3) arcs.push(`<path d="M2.2 8.8a13.8 13.8 0 0 1 19.6 0"/>`);
  const body = opts.slashed
    ? `<g opacity="0.55">${arcs.join("")}</g><path d="M3.5 3.5l17 17" stroke-width="2"/>`
    : arcs.join("");
  const wrap = opts.muted && !opts.slashed ? `<g opacity="0.45">${body}</g>` : body;
  return svg("ico--wifi", wrap);
}

export function iconBattery(opts: {
  percent: number;
  charging?: boolean;
  low?: boolean;
}): string {
  const pct = Math.max(0, Math.min(100, opts.percent));
  const fillW = (12.79 * pct) / 100;
  const bolt = opts.charging
    ? `<path d="M12.6 4.2L7.8 12.4h3.6l-1 7.4 4.8-8.4h-3.6z" fill="#0b1020" stroke="#0b1020" stroke-width="2.6" stroke-linejoin="round"/><path d="M12.6 4.2L7.8 12.4h3.6l-1 7.4 4.8-8.4h-3.6z" fill="currentColor" stroke="currentColor" stroke-width="0.6" stroke-linejoin="round"/>`
    : "";
  return svg(
    "ico--bat",
    `<rect x="2" y="7" width="18" height="10" rx="2.6" opacity="0.9"/><path d="M22 10.3v3.4" stroke-width="2.2"/><rect x="3.2" y="8.2" width="${fillW.toFixed(2)}" height="7.6" rx="1.4" fill="currentColor" stroke="none"/>${bolt}`,
  );
}

import type { UiSettings } from "./focus.ts";

import { convertFileSrc } from "@tauri-apps/api/core";

export async function resolveWallpaperUrl(
  path: string | null | undefined,
): Promise<string | null> {
  if (!path) return null;
  if (path === "demo:sample") return "demo:sample";
  try {
    return convertFileSrc(path);
  } catch {
    // browser preview / convert unavailable
  }
  // Fallbacks for browser preview of absolute or asset paths.
  if (path.startsWith("http") || path.startsWith("data:") || path.startsWith("blob:")) {
    return path;
  }
  if (path.startsWith("asset://") || path.startsWith("file://")) return path;
  return null;
}

/** Apply lock-screen wallpaper layer (or clear to default frost). */
export async function applyLockBackground(
  root: HTMLElement,
  settings: Pick<UiSettings, "wallpaper_path" | "wallpaper_blur" | "wallpaper_dim" | "chrome">,
): Promise<void> {
  let layer = root.querySelector<HTMLElement>(".lock-bg");
  if (!layer) {
    layer = document.createElement("div");
    layer.className = "lock-bg";
    layer.setAttribute("aria-hidden", "true");
    root.prepend(layer);
  }

  const blur = settings.wallpaper_blur ?? 16;
  const dim = (settings.wallpaper_dim ?? 48) / 100;
  const url = await resolveWallpaperUrl(settings.wallpaper_path);

  if (url) {
    root.dataset.lockBg = "photo";
    const photoClass = url === "demo:sample" ? "bg-photo bg-photo--sample" : "bg-photo";
    const photoStyle =
      url === "demo:sample" ? "" : ` style="background-image:url('${cssUrl(url)}')"`;
    layer.innerHTML = `
      <div class="bg-blur-host" style="--bg-blur:${blur}px">
        <div class="${photoClass}"${photoStyle}></div>
      </div>
      <div class="bg-dim" style="--bg-dim:${dim}"></div>
    `;
  } else {
    root.dataset.lockBg = "frost";
    layer.innerHTML = `<div class="frost-veil"></div>`;
  }
}

function cssUrl(url: string): string {
  return url.replace(/\\/g, "\\\\").replace(/'/g, "\\'");
}

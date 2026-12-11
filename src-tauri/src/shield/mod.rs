//! Multi-monitor shield overlay windows (input sink + stage UI host).
//!
//! On `lock`, one always-on-top, undecorated, transparent webview is created per
//! connected monitor, sized to the full monitor rectangle (not just the work
//! area) so the taskbar is covered when the platform allows it. The primary
//! monitor gets label [`PRIMARY_LABEL`]; others get `shield-sink-{i}`.
//!
//! Callers must invoke [`show_overlays`] / [`hide_overlays`] from **async** Tauri
//! commands (or off the sync IPC path) so Windows WebView2 window creation does
//! not deadlock.
//!
//! Linux / CI: the same Tauri APIs are used. Acrylic/backdrop effects are
//! unsupported on Linux and fail open (tint-only CSS). If monitor enumeration
//! fails or returns empty, a single primary overlay is created as a best-effort
//! stub. Real input-blocking QA is Windows-only (see `docs/design/manual-qa.md`).

use crate::domain::settings::{Chrome, Theme};

pub mod focus;
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// Window label for the primary overlay (stage card + PIN).
pub const PRIMARY_LABEL: &str = "shield-primary";

/// Window label prefix for secondary frost sinks.
pub const SINK_PREFIX: &str = "shield-sink-";

/// Label of the tray / control window created by `tauri.conf.json`.
pub const MAIN_LABEL: &str = "main";

pub fn sink_label(index: usize) -> String {
    format!("{SINK_PREFIX}{index}")
}

pub fn is_overlay_label(label: &str) -> bool {
    label == PRIMARY_LABEL || label.starts_with(SINK_PREFIX)
}

/// Tear down every shield overlay window. Idempotent.
pub fn hide_overlays<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let labels: Vec<String> = app
        .webview_windows()
        .into_keys()
        .filter(|l| is_overlay_label(l))
        .collect();
    for label in labels {
        if let Some(w) = app.get_webview_window(&label) {
            // `destroy()` skips `CloseRequested`, so the locked close-guard in
            // `lib.rs` cannot veto teardown (unlock / failed-lock rollback).
            w.destroy().map_err(|e| format!("destroy {label}: {e}"))?;
        }
    }
    Ok(())
}

/// Create per-monitor overlay windows. Returns the labels that were created.
///
/// Hides the main control window while overlays are up. On failure after any
/// window was created, callers must roll back via [`hide_overlays`] (and power).
pub fn show_overlays<R: Runtime>(
    app: &AppHandle<R>,
    chrome: Chrome,
    theme: Theme,
) -> Result<Vec<String>, String> {
    hide_overlays(app)?;

    let monitors = match app.available_monitors() {
        Ok(m) if !m.is_empty() => m,
        Ok(_) | Err(_) => Vec::new(),
    };

    let primary = app.primary_monitor().ok().flatten();

    let mut labels = Vec::new();

    if monitors.is_empty() {
        // Graceful stub: single primary overlay (Linux/CI without displays).
        let label = PRIMARY_LABEL.to_string();
        build_overlay(app, &label, None, true, chrome, theme)?;
        labels.push(label);
    } else {
        let mut primary_assigned = false;
        for (i, monitor) in monitors.iter().enumerate() {
            let is_primary = if let Some(ref p) = primary {
                !primary_assigned
                    && p.position() == monitor.position()
                    && p.size() == monitor.size()
            } else {
                !primary_assigned && i == 0
            };
            if is_primary {
                primary_assigned = true;
            }
            let label = if is_primary {
                PRIMARY_LABEL.to_string()
            } else if !primary_assigned && i == monitors.len() - 1 {
                // Ensure a primary exists even if primary_monitor() did not match.
                primary_assigned = true;
                PRIMARY_LABEL.to_string()
            } else {
                sink_label(i)
            };
            if let Err(err) = build_overlay(app, &label, Some(monitor), is_primary || label == PRIMARY_LABEL, chrome, theme)
            {
                let _ = hide_overlays(app);
                return Err(err);
            }
            labels.push(label);
        }
        if !primary_assigned {
            let _ = hide_overlays(app);
            return Err("no primary monitor overlay could be assigned".to_string());
        }
    }

    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        let _ = main.hide();
    }

    Ok(labels)
}

fn frost_effect_color(theme: Theme) -> Color {
    match theme {
        Theme::Dark => Color(8, 12, 22, 140),
        Theme::Light => Color(230, 236, 248, 150),
    }
}

fn apply_chrome_effects<R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'_, R, M>,
    chrome: Chrome,
    theme: Theme,
) -> WebviewWindowBuilder<'_, R, M> {
    match chrome {
        Chrome::Frost => {
            // OS acrylic blur (Windows). Linux: unsupported, builder is a no-op /
            // ignored by the platform; CSS tint remains as fallback.
            builder.effects(
                EffectsBuilder::new()
                    .effect(Effect::Acrylic)
                    .color(frost_effect_color(theme))
                    .build(),
            )
        }
        Chrome::Transparent => builder.effects(
            EffectsBuilder::new()
                .effect(Effect::Blur)
                .color(Color(0, 0, 0, 40))
                .build(),
        ),
        Chrome::Wallpaper => builder,
    }
}

fn build_overlay<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    monitor: Option<&tauri::Monitor>,
    focused: bool,
    chrome: Chrome,
    theme: Theme,
) -> Result<(), String> {
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("Away Shield")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .transparent(true)
        // tao defaults the decoration shadow on; on Windows that can suppress
        // window effects (Acrylic), leaving only the light CSS veil.
        .shadow(false)
        .visible(true)
        .focused(focused)
        .background_color(tauri::window::Color(0, 0, 0, 0));

    builder = apply_chrome_effects(builder, chrome, theme);

    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let scale = if scale == 0.0 { 1.0 } else { scale };
        let pos = monitor.position();
        let size = monitor.size();
        let x = f64::from(pos.x) / scale;
        let y = f64::from(pos.y) / scale;
        let w = f64::from(size.width) / scale;
        let h = f64::from(size.height) / scale;
        builder = builder.position(x, y).inner_size(w, h);
    } else {
        // Stub size for headless / no-monitor environments.
        builder = builder.inner_size(800.0, 600.0).center();
    }

    builder
        .build()
        .map_err(|e| format!("create overlay {label}: {e}"))?;
    Ok(())
}

/// Ask the primary overlay to become the foreground window after locking.
///
/// `show_overlays` relies on the primary being activated when it is created,
/// and then hides the main window. Nothing re-focuses the primary afterwards,
/// and the issue #2 reclaim only reacts to a focus *loss*, which never fires if
/// the primary never became foreground. Calling this once locking is complete
/// covers that gap. Best effort: a missing primary is ignored.
///
/// Does not affect unlocking: `clear_lock` destroys the overlays and
/// `show_main` focuses the control panel afterwards.
pub fn focus_primary_overlay<R: Runtime>(app: &AppHandle<R>) {
    if let Some(primary) = app.get_webview_window(PRIMARY_LABEL) {
        let _ = primary.set_focus();
    }
}

/// Restore the main window after overlays are closed.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        main.show().map_err(|e| format!("show main: {e}"))?;
        let _ = main.set_focus();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sink_labels_are_stable() {
        assert_eq!(sink_label(0), "shield-sink-0");
        assert_eq!(sink_label(2), "shield-sink-2");
    }

    #[test]
    fn overlay_label_detection() {
        assert!(is_overlay_label(PRIMARY_LABEL));
        assert!(is_overlay_label("shield-sink-1"));
        assert!(!is_overlay_label(MAIN_LABEL));
        assert!(!is_overlay_label("settings"));
    }
}

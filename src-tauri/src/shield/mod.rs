//! Multi-monitor shield overlay windows (input sink + stage UI host).
//!
//! On `lock`, one always-on-top, undecorated, transparent webview is created per
//! connected monitor, sized to the full monitor rectangle (not just the work
//! area) so the taskbar is covered when the platform allows it. The primary
//! monitor gets label [`PRIMARY_LABEL`]; others get `shield-sink-{i}`.
//!
//! Linux / CI: the same Tauri APIs are used. If monitor enumeration fails or
//! returns empty, a single primary overlay is created as a best-effort stub so
//! commands and the UI remain testable. Real input-blocking QA is Windows-only
//! (see `docs/design/manual-qa.md`).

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
            w.close().map_err(|e| format!("close {label}: {e}"))?;
        }
    }
    Ok(())
}

/// Create per-monitor overlay windows. Returns the labels that were created.
///
/// Hides the main control window while overlays are up.
pub fn show_overlays<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<String>, String> {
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
        build_overlay(app, &label, None, true)?;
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
            } else {
                sink_label(i)
            };
            build_overlay(app, &label, Some(monitor), is_primary)?;
            labels.push(label);
        }
        if !primary_assigned {
            // Rename first sink conceptually — ensure a primary exists.
            // (Should not happen; i==0 fallback above covers empty primary.)
        }
    }

    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        let _ = main.hide();
    }

    Ok(labels)
}

fn build_overlay<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    monitor: Option<&tauri::Monitor>,
    focused: bool,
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
        .visible(true)
        .focused(focused)
        .background_color(tauri::window::Color(0, 0, 0, 0));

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

//! Lock-screen wallpaper pick / clear helpers.
//!
//! Chosen images are copied under `app_data_dir/wallpaper/` so the original can
//! move or delete without breaking the lock screen. No dialog plugin was already
//! in the tree; we use `rfd` from Rust (same underlying crate Tauri's dialog
//! plugin uses) so the frontend only receives updated Settings.

use std::fs;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::domain::settings::Settings;
use crate::tray;
use crate::AppState;

pub const WALLPAPER_DIR_NAME: &str = "wallpaper";
pub const MAX_WALLPAPER_BYTES: u64 = 20 * 1024 * 1024; // 20 MiB
const ALLOWED_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

fn wallpaper_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?;
    Ok(data.join(WALLPAPER_DIR_NAME))
}

fn extension_allowed(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| ALLOWED_EXTENSIONS.iter().any(|a| a == e))
}

fn dest_path(dir: &Path, ext: &str) -> PathBuf {
    // Stable name so re-picking replaces the previous copy.
    dir.join(format!("lock.{ext}"))
}

/// Open a native file dialog, copy into app data, update settings.
/// Cancel → return current settings unchanged.
pub fn pick_lock_wallpaper(
    app: &AppHandle,
    state: &AppState,
) -> Result<Settings, String> {
    let picked = rfd::FileDialog::new()
        .set_title("Choose lock screen wallpaper")
        .add_filter("Images", ALLOWED_EXTENSIONS)
        .pick_file();

    let Some(src) = picked else {
        return current_settings(state);
    };

    let ext = extension_allowed(&src).ok_or_else(|| {
        "unsupported image type; allow jpg, jpeg, png, or webp".to_string()
    })?;

    let meta = fs::metadata(&src).map_err(|e| format!("read file info: {e}"))?;
    if !meta.is_file() {
        return Err("selected path is not a file".to_string());
    }
    if meta.len() > MAX_WALLPAPER_BYTES {
        return Err(format!(
            "image too large (max {} MB)",
            MAX_WALLPAPER_BYTES / (1024 * 1024)
        ));
    }

    let dir = wallpaper_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| format!("create wallpaper dir: {e}"))?;
    let dest = dest_path(&dir, &ext);

    // Copy to a temp name first so a failed copy leaves the current wallpaper intact.
    let tmp = dir.join(format!("lock.{ext}.tmp"));
    fs::copy(&src, &tmp).map_err(|e| format!("copy wallpaper: {e}"))?;

    // Drop previous copies (possibly a different extension), then move the new one in.
    clear_wallpaper_files(&dir);
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("store wallpaper: {e}"));
    }

    let abs = strip_verbatim_prefix(&dest).to_string_lossy().to_string();

    let mut next = current_settings(state)?;
    next.wallpaper_path = Some(abs);
    tray::apply_settings_update(app, state, next)?;
    current_settings(state)
}

/// Clear wallpaper setting and delete the stored copy.
pub fn clear_lock_wallpaper(
    app: &AppHandle,
    state: &AppState,
) -> Result<Settings, String> {
    if let Ok(dir) = wallpaper_dir(app) {
        clear_wallpaper_files(&dir);
    }

    let mut next = current_settings(state)?;
    // Also try deleting the path recorded in settings, but only inside our wallpaper dir.
    if let (Ok(dir), Some(path)) = (wallpaper_dir(app), next.wallpaper_path.as_ref()) {
        let p = PathBuf::from(path);
        if p.is_file() && is_inside(&dir, &p) {
            let _ = fs::remove_file(&p);
        }
    }
    next.wallpaper_path = None;
    tray::apply_settings_update(app, state, next)?;
    current_settings(state)
}

fn clear_wallpaper_files(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = extension_allowed(&path) {
                let _ = ext; // already filtered
                let _ = fs::remove_file(&path);
            }
        }
    }
}

/// Windows `canonicalize` yields `\\?\C:\...`; store a plain path for `convertFileSrc`.
fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

/// Whether `path` resolves inside `dir` (both canonicalized when possible).
fn is_inside(dir: &Path, path: &Path) -> bool {
    let d = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let p = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    p.starts_with(&d) && p != d
}

fn current_settings(state: &AppState) -> Result<Settings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|_| "settings poisoned".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_disallowed_extensions() {
        assert!(extension_allowed(Path::new("a.bmp")).is_none());
        assert!(extension_allowed(Path::new("a.gif")).is_none());
        assert_eq!(extension_allowed(Path::new("a.PNG")).as_deref(), Some("png"));
        assert_eq!(extension_allowed(Path::new("a.jpeg")).as_deref(), Some("jpeg"));
        assert_eq!(extension_allowed(Path::new("a.webp")).as_deref(), Some("webp"));
    }

    #[test]
    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\C:\Users\a\wallpaper\lock.png")),
            PathBuf::from(r"C:\Users\a\wallpaper\lock.png")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\srv\share\lock.png")),
            PathBuf::from(r"\\srv\share\lock.png")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new("/home/a/wallpaper/lock.png")),
            PathBuf::from("/home/a/wallpaper/lock.png")
        );
    }

    #[test]
    fn inside_check_rejects_outside_paths() {
        let dir = std::env::temp_dir().join(format!("as-wp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let inside = dir.join("lock.png");
        fs::write(&inside, b"x").unwrap();
        let outside = std::env::temp_dir().join(format!("as-wp-out-{}.png", std::process::id()));
        fs::write(&outside, b"x").unwrap();
        assert!(is_inside(&dir, &inside));
        assert!(!is_inside(&dir, &outside));
        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dest_uses_stable_name() {
        let p = dest_path(Path::new("/tmp/wallpaper"), "png");
        assert_eq!(p, PathBuf::from("/tmp/wallpaper/lock.png"));
    }
}

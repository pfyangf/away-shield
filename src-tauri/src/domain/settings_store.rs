//! Persist [`Settings`] to `settings.json` under the app config directory.
//!
//! Load/save are pure filesystem helpers so unit tests do not need a Tauri runtime.
//! Missing or corrupt files fall back to [`Settings::default`] (corrupt files are
//! overwritten on the next successful save).

use std::fs;
use std::path::{Path, PathBuf};

use super::settings::Settings;

pub const SETTINGS_FILE_NAME: &str = "settings.json";

/// Resolve `dir/settings.json`.
pub fn settings_path(config_dir: impl AsRef<Path>) -> PathBuf {
    config_dir.as_ref().join(SETTINGS_FILE_NAME)
}

/// Load settings from `config_dir/settings.json`.
///
/// - Missing file → defaults.
/// - Unreadable / invalid JSON → defaults (logged by caller if desired).
pub fn load_from_dir(config_dir: impl AsRef<Path>) -> Settings {
    let path = settings_path(config_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

/// Write settings as pretty JSON. Creates `config_dir` when needed.
pub fn save_to_dir(config_dir: impl AsRef<Path>, settings: &Settings) -> anyhow::Result<()> {
    let dir = config_dir.as_ref();
    fs::create_dir_all(dir)?;
    let path = settings_path(dir);
    let raw = serde_json::to_string_pretty(settings)?;
    fs::write(path, raw)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::{Chrome, Theme};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("away-shield-settings-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = temp_dir();
        let s = load_from_dir(&dir);
        assert_eq!(s, Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trip_persists_fields() {
        let dir = temp_dir();
        let mut s = Settings::default();
        s.keep_awake = false;
        s.display_on = true;
        s.hide_titles = true;
        s.theme = Theme::Light;
        s.chrome = Chrome::Wallpaper;
        s.hotkey = "Control+Shift+L".into();
        save_to_dir(&dir, &s).unwrap();
        let loaded = load_from_dir(&dir);
        assert_eq!(loaded, s);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_json_falls_back_to_defaults() {
        let dir = temp_dir();
        fs::write(settings_path(&dir), "{not-json").unwrap();
        let s = load_from_dir(&dir);
        assert_eq!(s, Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let dir = temp_dir();
        fs::write(settings_path(&dir), r#"{"display_on":true}"#).unwrap();
        let s = load_from_dir(&dir);
        assert!(s.display_on);
        assert!(s.keep_awake);
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.hotkey, Settings::default().hotkey);
        assert_eq!(s.wallpaper_path, None);
        assert_eq!(s.wallpaper_blur, 16);
        assert_eq!(s.wallpaper_dim, 48);
        assert!(!s.pin_pad_expanded);
        let _ = fs::remove_dir_all(dir);
    }
}

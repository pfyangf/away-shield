use serde::{Deserialize, Serialize};

/// Default global hotkey for entering the shield (`Win+Shift+L` on Windows).
pub const DEFAULT_HOTKEY: &str = "Super+Shift+L";

/// Default lock-screen wallpaper blur (0–100).
pub const DEFAULT_WALLPAPER_BLUR: u8 = 16;

/// Default lock-screen wallpaper dim overlay (0–100).
pub const DEFAULT_WALLPAPER_DIM: u8 = 48;

/// Light / dark only (design v1 §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Light,
    Dark,
}

/// Overlay look (design v1 §5.2). Acrylic frost is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chrome {
    Frost,
    Wallpaper,
    Transparent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Prevent idle sleep while the shield is active.
    pub keep_awake: bool,
    /// Additionally keep the display on while the shield is active.
    pub display_on: bool,
    pub theme: Theme,
    pub chrome: Chrome,
    /// Strip task/project titles from the status card.
    pub hide_titles: bool,
    pub hotkey: String,
    /// Absolute path to the copied lock wallpaper under app data, if any.
    pub wallpaper_path: Option<String>,
    /// Blur strength for the lock wallpaper (0–100).
    pub wallpaper_blur: u8,
    /// Dim overlay strength for the lock wallpaper (0–100).
    pub wallpaper_dim: u8,
    /// Whether the on-screen PIN pad is expanded (default collapsed).
    pub pin_pad_expanded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_awake: true,
            display_on: false,
            theme: Theme::Dark,
            chrome: Chrome::Frost,
            hide_titles: false,
            hotkey: DEFAULT_HOTKEY.to_string(),
            wallpaper_path: None,
            wallpaper_blur: DEFAULT_WALLPAPER_BLUR,
            wallpaper_dim: DEFAULT_WALLPAPER_DIM,
            pin_pad_expanded: false,
        }
    }
}

impl Settings {
    /// Clamp ranged fields into their documented bounds.
    pub fn sanitize(&mut self) {
        self.wallpaper_blur = self.wallpaper_blur.min(100);
        self.wallpaper_dim = self.wallpaper_dim.min(100);
    }

    /// Return a sanitized clone.
    pub fn sanitized(mut self) -> Self {
        self.sanitize();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_plan() {
        let s = Settings::default();
        assert!(s.keep_awake);
        assert!(!s.display_on);
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.chrome, Chrome::Frost);
        assert!(!s.hide_titles);
        assert_eq!(s.hotkey, "Super+Shift+L");
        assert_eq!(s.wallpaper_path, None);
        assert_eq!(s.wallpaper_blur, 16);
        assert_eq!(s.wallpaper_dim, 48);
        assert!(!s.pin_pad_expanded);
    }

    #[test]
    fn serializes_snake_case_and_fills_missing_fields() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(json.contains("\"theme\":\"dark\""));
        assert!(json.contains("\"chrome\":\"frost\""));
        assert!(json.contains("\"wallpaper_blur\":16"));
        assert!(json.contains("\"wallpaper_dim\":48"));
        assert!(json.contains("\"pin_pad_expanded\":false"));
        assert!(json.contains("\"wallpaper_path\":null"));
        let partial: Settings = serde_json::from_str(r#"{"display_on":true}"#).unwrap();
        assert!(partial.display_on);
        assert!(partial.keep_awake);
        assert_eq!(partial.theme, Theme::Dark);
        assert_eq!(partial.wallpaper_path, None);
        assert_eq!(partial.wallpaper_blur, 16);
        assert_eq!(partial.wallpaper_dim, 48);
        assert!(!partial.pin_pad_expanded);
    }

    #[test]
    fn sanitize_clamps_blur_and_dim() {
        let mut s = Settings::default();
        s.wallpaper_blur = 200;
        s.wallpaper_dim = 150;
        s.sanitize();
        assert_eq!(s.wallpaper_blur, 100);
        assert_eq!(s.wallpaper_dim, 100);
    }
}

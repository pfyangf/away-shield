use serde::{Deserialize, Serialize};

/// Default global hotkey for entering the shield (`Win+Shift+L` on Windows).
pub const DEFAULT_HOTKEY: &str = "Super+Shift+L";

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
        }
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
    }

    #[test]
    fn serializes_snake_case_and_fills_missing_fields() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(json.contains("\"theme\":\"dark\""));
        assert!(json.contains("\"chrome\":\"frost\""));
        let partial: Settings = serde_json::from_str(r#"{"display_on":true}"#).unwrap();
        assert!(partial.display_on);
        assert!(partial.keep_awake);
        assert_eq!(partial.theme, Theme::Dark);
    }
}

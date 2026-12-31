use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// "auto" | "dark" | "light"
    pub theme: String,
    /// "bing" | "google" | "baidu" | "duckduckgo"
    pub search_engine: String,
    /// "google" | "bing"
    pub translate_engine: String,
    /// Action ids in display order.
    pub enabled_actions: Vec<String>,
    pub trigger_on_drag: bool,
    pub trigger_on_double_click: bool,
    pub trigger_delay_ms: u64,
    pub max_text_length: usize,
    /// "auto" | "below" | "above" — bar placement relative to the cursor.
    pub bar_position: String,
    /// "above" | "below" — hover tooltip placement relative to the bar.
    pub tooltip_position: String,
    /// Check GitHub Releases for a newer version shortly after launch.
    pub auto_check_update: bool,
    /// Record copy / paste / link actions in the history panel.
    pub history_enabled: bool,
    /// Days to keep history entries (1-365).
    pub history_retention_days: u32,
    /// Maximum number of history entries to keep.
    pub history_max_entries: usize,
    /// Custom history directory; empty means `<install dir>/history`.
    pub history_dir: String,
    /// Icon size in CSS pixels (12-30).
    pub icon_size: u32,
    /// Font size for text-based action icons (10-20).
    pub font_size: u32,
    /// Inner padding between icons and the bar border (0-16).
    pub bar_padding: u32,
    /// Accent colour as "#rrggbb"; empty follows the theme default.
    pub accent_color: String,
    /// "pop" | "fade" | "slide" | "zoom" | "bounce" | "none"
    pub bar_animation: String,
    /// "highlight" | "lift" | "glow" | "scale" | "none"
    pub hover_animation: String,
    /// "pop" | "fade" | "slide" | "none"
    pub tooltip_animation: String,
    /// Global hotkey for showing the bar on the current selection; "off" disables it.
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// Process names (e.g. "idea64.exe") where the bar never appears automatically.
    #[serde(default)]
    pub excluded_apps: Vec<String>,
    /// Skip automatic triggering while a fullscreen app is in the foreground.
    #[serde(default = "default_true")]
    pub pause_on_fullscreen: bool,
    /// Start PopDock automatically when signing in to Windows.
    #[serde(default)]
    pub autostart: bool,
    /// Whether the first-run onboarding has been completed.
    #[serde(default)]
    pub onboarding_done: bool,
    /// Show the "copied / pending paste" chip and tray badge after copying.
    #[serde(default = "default_true")]
    pub pending_hint: bool,
    /// Chip size: "standard" | "compact".
    #[serde(default = "default_chip_size")]
    pub chip_size: String,
    /// Chip elements — each can be hidden independently; hiding all of them
    /// leaves a single status-coloured icon.
    #[serde(default = "default_true")]
    pub chip_show_label: bool,
    #[serde(default = "default_true")]
    pub chip_show_chars: bool,
    #[serde(default = "default_true")]
    pub chip_show_preview: bool,
    #[serde(default = "default_true")]
    pub chip_show_status: bool,
    #[serde(default = "default_true")]
    pub chip_show_close: bool,
    /// Config schema revision used for one-time migrations. Field-level
    /// default (0) so configs from older versions trigger `migrate`.
    #[serde(default)]
    pub config_rev: u32,
}

fn default_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}

fn default_chip_size() -> String {
    "standard".into()
}

fn default_true() -> bool {
    true
}

pub const CONFIG_REV: u32 = 5;

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            search_engine: "bing".into(),
            translate_engine: "google".into(),
            enabled_actions: [
                "copy", "cut", "paste", "pin", "search", "translate", "openurl", "speak",
                "upper", "lower", "title", "trim", "count",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            trigger_on_drag: true,
            trigger_on_double_click: true,
            trigger_delay_ms: 30,
            max_text_length: 4000,
            bar_position: "auto".into(),
            tooltip_position: "above".into(),
            auto_check_update: true,
            history_enabled: true,
            history_retention_days: 30,
            history_max_entries: 1000,
            history_dir: String::new(),
            icon_size: 19,
            font_size: 13,
            bar_padding: 6,
            accent_color: String::new(),
            bar_animation: "pop".into(),
            hover_animation: "highlight".into(),
            tooltip_animation: "pop".into(),
            hotkey: default_hotkey(),
            excluded_apps: Vec::new(),
            pause_on_fullscreen: true,
            autostart: false,
            onboarding_done: false,
            pending_hint: true,
            chip_size: default_chip_size(),
            chip_show_label: true,
            chip_show_chars: true,
            chip_show_preview: true,
            chip_show_status: true,
            chip_show_close: true,
            config_rev: CONFIG_REV,
        }
    }
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("config.json"))
}

pub fn load(app: &AppHandle) -> Config {
    let mut cfg = config_path(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|s| serde_json::from_str::<Config>(&s).ok())
        .unwrap_or_default();
    migrate(&mut cfg);
    cfg
}

/// One-time upgrades for config files written by older versions.
fn migrate(cfg: &mut Config) {
    if cfg.config_rev < 2 {
        // v0.3.0 added the "pin" action; enable it for existing installs at
        // its default position right after "paste".
        if !cfg.enabled_actions.iter().any(|a| a == "pin") {
            let pos = cfg
                .enabled_actions
                .iter()
                .position(|a| a == "paste")
                .map(|i| i + 1)
                .unwrap_or(cfg.enabled_actions.len());
            cfg.enabled_actions.insert(pos, "pin".into());
        }
        cfg.config_rev = 2;
    }
    if cfg.config_rev < 3 {
        if cfg.hotkey.trim().is_empty() {
            cfg.hotkey = default_hotkey();
        }
        cfg.config_rev = 3;
    }
    if cfg.config_rev < 4 {
        // v0.9.0 added `pending_hint` (serde default = true); nothing to fix up.
        cfg.config_rev = 4;
    }
    if cfg.config_rev < 5 {
        // v0.10.0 made the copied chip's size and contents configurable;
        // serde defaults keep every element visible ("standard").
        if cfg.chip_size != "compact" {
            cfg.chip_size = default_chip_size();
        }
        cfg.config_rev = 5;
    }
}

pub fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let path = config_path(app).ok_or_else(|| "无法定位配置目录".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let data = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_gets_pending_hint_and_rev4() {
        let json = r#"{"theme":"dark","config_rev":3,"hotkey":"Alt+Q"}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert!(cfg.pending_hint, "pending_hint should default to true");
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert_eq!(cfg.hotkey, "Alt+Q");
    }

    #[test]
    fn pending_hint_can_be_disabled_explicitly() {
        let json = r#"{"pending_hint":false}"#;
        let cfg: Config = serde_json::from_str(json).unwrap();
        assert!(!cfg.pending_hint);
    }

    #[test]
    fn rev4_config_gets_full_chip_by_default() {
        let json = r#"{"config_rev":4,"pending_hint":true}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.config_rev, 5);
        assert_eq!(cfg.chip_size, "standard");
        assert!(cfg.chip_show_label && cfg.chip_show_chars && cfg.chip_show_preview);
        assert!(cfg.chip_show_status && cfg.chip_show_close);
    }

    #[test]
    fn chip_options_round_trip() {
        let json = r#"{"config_rev":5,"chip_size":"compact","chip_show_label":false,"chip_show_chars":false,"chip_show_preview":false,"chip_show_status":false,"chip_show_close":false}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.chip_size, "compact");
        assert!(!cfg.chip_show_label && !cfg.chip_show_preview && !cfg.chip_show_close);
    }
}

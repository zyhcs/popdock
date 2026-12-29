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
    /// Config schema revision used for one-time migrations. Field-level
    /// default (0) so configs from older versions trigger `migrate`.
    #[serde(default)]
    pub config_rev: u32,
}

pub const CONFIG_REV: u32 = 2;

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
}

pub fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let path = config_path(app).ok_or_else(|| "无法定位配置目录".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let data = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())
}

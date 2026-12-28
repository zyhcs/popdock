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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            search_engine: "bing".into(),
            translate_engine: "google".into(),
            enabled_actions: [
                "copy", "cut", "paste", "search", "translate", "openurl", "speak", "upper",
                "lower", "title", "trim", "count",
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
        }
    }
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("config.json"))
}

pub fn load(app: &AppHandle) -> Config {
    let Some(path) = config_path(app) else {
        return Config::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let path = config_path(app).ok_or_else(|| "无法定位配置目录".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let data = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())
}

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// "auto" | "dark" | "light"
    pub theme: String,
    /// Legacy preset ids (pre-0.11.0) kept only so old configs can be migrated
    /// to `search_template` / `translate_template`; the app no longer reads them.
    #[serde(default = "default_search_engine")]
    pub search_engine: String,
    #[serde(default = "default_translate_engine")]
    pub translate_engine: String,
    /// URL template opened by the "搜索" action; `{query}` is replaced by the
    /// URL-encoded selected text.
    #[serde(default = "default_search_template")]
    pub search_template: String,
    /// URL template opened by the "翻译" action; `{query}` is replaced by the
    /// URL-encoded selected text.
    #[serde(default = "default_translate_template")]
    pub translate_template: String,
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
    /// Show the in-place translation bubble under the action bar when clicking
    /// "翻译" (off = open the web translation template in the browser).
    #[serde(default = "default_true")]
    pub translate_popup: bool,
    /// Target language for the translation bubble: "auto" or a code from
    /// `translate::TARGET_LANGS`.
    #[serde(default = "default_translate_target")]
    pub translate_target: String,
    /// "auto" (free providers with fallback) | "deepl" | "libre".
    #[serde(default = "default_translate_provider")]
    pub translate_provider: String,
    /// Optional custom endpoint for the selected provider; empty = default.
    #[serde(default)]
    pub translate_api_url: String,
    /// Config schema revision used for one-time migrations. Field-level
    /// default (0) so configs from older versions trigger `migrate`.
    #[serde(default)]
    pub config_rev: u32,
}

fn default_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}

fn default_search_engine() -> String {
    "bing".into()
}

fn default_translate_engine() -> String {
    "google".into()
}

fn default_search_template() -> String {
    "https://www.bing.com/search?q={query}".into()
}

fn default_translate_template() -> String {
    "https://translate.google.com/?sl=auto&tl=zh-CN&text={query}&op=translate".into()
}

/// Context-aware actions added in 0.11.0; appended to existing configs once.
const CONTEXT_ACTIONS: [&str; 14] = [
    "calc", "convert", "color", "jsonfmt", "jsonmin", "b64enc", "b64dec", "urlenc", "urldec",
    "camel", "snake", "kebab", "folder", "email",
];

fn default_chip_size() -> String {
    "standard".into()
}

fn default_translate_target() -> String {
    "auto".into()
}

fn default_translate_provider() -> String {
    "auto".into()
}

fn default_true() -> bool {
    true
}

pub const CONFIG_REV: u32 = 7;

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            search_engine: default_search_engine(),
            translate_engine: default_translate_engine(),
            search_template: default_search_template(),
            translate_template: default_translate_template(),
            enabled_actions: [
                "copy", "cut", "paste", "pin", "search", "translate", "openurl", "speak",
                "upper", "lower", "title", "trim", "count",
            ]
            .into_iter()
            .chain(CONTEXT_ACTIONS)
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
            translate_popup: true,
            translate_target: default_translate_target(),
            translate_provider: default_translate_provider(),
            translate_api_url: String::new(),
            config_rev: CONFIG_REV,
        }
    }
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("config.json"))
}

pub fn load(app: &AppHandle) -> Config {
    let path = config_path(app);
    let raw = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let mut cfg = match raw {
        Some(text) => match serde_json::from_str::<Config>(&text) {
            Ok(c) => c,
            Err(e) => {
                crate::log::log(format!("config parse failed, using defaults: {e}"));
                Config::default()
            }
        },
        None => {
            crate::log::log("config file not found, using defaults");
            Config::default()
        }
    };
    migrate(&mut cfg);
    crate::log::log(format!(
        "config: path={:?} rev={} actions={}",
        path,
        cfg.config_rev,
        cfg.enabled_actions.len()
    ));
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
    if cfg.config_rev < 6 {
        // v0.11.0: search / translate engines became `{query}` URL templates;
        // carry the old preset choice over and enable the context-aware actions.
        cfg.search_template = match cfg.search_engine.as_str() {
            "google" => "https://www.google.com/search?q={query}".into(),
            "baidu" => "https://www.baidu.com/s?wd={query}".into(),
            "duckduckgo" => "https://duckduckgo.com/?q={query}".into(),
            _ => default_search_template(),
        };
        cfg.translate_template = match cfg.translate_engine.as_str() {
            "bing" => {
                "https://www.bing.com/translator?ref=TThis&text={query}&from=auto&to=zh-Hans".into()
            }
            _ => default_translate_template(),
        };
        for id in CONTEXT_ACTIONS {
            if !cfg.enabled_actions.iter().any(|a| a == id) {
                cfg.enabled_actions.push(id.into());
            }
        }
        cfg.config_rev = 6;
    }
    if cfg.config_rev < 7 {
        // v0.12.0 added the in-place translation bubble; serde defaults enable
        // it with auto target and the free provider fallback.
        if cfg.translate_target.trim().is_empty() {
            cfg.translate_target = default_translate_target();
        }
        if cfg.translate_provider.trim().is_empty() {
            cfg.translate_provider = default_translate_provider();
        }
        cfg.config_rev = 7;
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
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert_eq!(cfg.chip_size, "standard");
        assert!(cfg.chip_show_label && cfg.chip_show_chars && cfg.chip_show_preview);
        assert!(cfg.chip_show_status && cfg.chip_show_close);
    }

    #[test]
    fn rev5_config_migrates_engines_to_templates_and_adds_context_actions() {
        let json = r#"{"config_rev":5,"search_engine":"google","translate_engine":"bing","enabled_actions":["copy","search","translate"]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert_eq!(cfg.search_template, "https://www.google.com/search?q={query}");
        assert!(cfg.translate_template.starts_with("https://www.bing.com/translator"));
        for id in CONTEXT_ACTIONS {
            assert!(cfg.enabled_actions.iter().any(|a| a == id), "missing {id}");
        }
        // Existing order is preserved; new actions are appended at the end.
        assert_eq!(&cfg.enabled_actions[..3], &["copy", "search", "translate"]);
    }

    #[test]
    fn rev6_custom_templates_survive_migration() {
        let json = r#"{"config_rev":6,"search_template":"https://example.com/?q={query}","enabled_actions":["copy"]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.search_template, "https://example.com/?q={query}");
        assert_eq!(cfg.enabled_actions, vec!["copy".to_string()]);
    }

    #[test]
    fn rev6_config_gets_translate_bubble_defaults() {
        let json = r#"{"config_rev":6,"enabled_actions":["copy","translate"]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.config_rev, 7);
        assert!(cfg.translate_popup);
        assert_eq!(cfg.translate_target, "auto");
        assert_eq!(cfg.translate_provider, "auto");
        assert_eq!(cfg.translate_api_url, "");
    }

    #[test]
    fn translate_settings_round_trip() {
        let json = r#"{"config_rev":7,"translate_popup":false,"translate_target":"ja","translate_provider":"deepl","translate_api_url":"https://proxy.example/v2/translate"}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert!(!cfg.translate_popup);
        assert_eq!(cfg.translate_target, "ja");
        assert_eq!(cfg.translate_provider, "deepl");
        assert_eq!(cfg.translate_api_url, "https://proxy.example/v2/translate");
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

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// One AI action preset. `prompt` is the user-editable instruction template;
/// `{text}` is replaced by the selected text (appended when absent).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct AiPreset {
    pub id: String,
    pub name: String,
    pub prompt: String,
    #[serde(default)]
    pub builtin: bool,
}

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
    /// AI provider: "api" (OpenAI-compatible HTTP) | "cli" (generic local
    /// command) | "acp" (Agent Client Protocol agent over stdio).
    #[serde(default = "default_ai_provider")]
    pub ai_provider: String,
    /// OpenAI-compatible API base URL (`/chat/completions` is appended).
    #[serde(default = "default_ai_base_url")]
    pub ai_base_url: String,
    /// Model name sent to the API provider.
    #[serde(default = "default_ai_model")]
    pub ai_model: String,
    /// Generic local CLI command line; prompt is piped to stdin, or passed as
    /// a single argument where `{prompt}` appears.
    #[serde(default)]
    pub ai_cli_command: String,
    /// ACP agent command line (JSON-RPC over stdio).
    #[serde(default)]
    pub ai_acp_command: String,
    /// Whether the first-use notice (text leaves PopDock) has been accepted.
    #[serde(default)]
    pub ai_consent: bool,
    /// AI action presets: editable built-ins plus user additions.
    #[serde(default = "default_ai_presets")]
    pub ai_presets: Vec<AiPreset>,
    /// Fingerprint of the provider config that last passed `ai_test`.
    /// Empty until the user verifies the connection in settings, and cleared
    /// whenever the active provider / model / command changes.
    #[serde(default)]
    pub ai_verified_signature: String,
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

fn default_ai_provider() -> String {
    "api".into()
}

fn default_ai_base_url() -> String {
    "https://api.openai.com/v1".into()
}

fn default_ai_model() -> String {
    "gpt-4o-mini".into()
}

/// Built-in AI actions. Ids double as action ids in `enabled_actions`.
pub fn default_ai_presets() -> Vec<AiPreset> {
    vec![
        AiPreset {
            id: "ai_polish".into(),
            name: "润色".into(),
            prompt: "请对下面这段文字做明显的语言润色：在完全保留原意、事实和原有语言的前提下，主动优化措辞、句式节奏与搭配，消除重复、啰嗦和生硬表达，让文字更精炼、流畅、有质感；不要只改标点或个别字词，也不要扩写或改写事实。只输出润色后的文字，不要解释、标题或引号。\n\n{text}".into(),
            builtin: true,
        },
        AiPreset {
            id: "ai_summarize".into(),
            name: "摘要".into(),
            prompt: "请用简洁的语言概括下面这段文字的核心要点。保持原文语言，可用分点列出关键信息；只输出摘要，不要额外说明。\n\n{text}".into(),
            builtin: true,
        },
        AiPreset {
            id: "ai_explain".into(),
            name: "解释".into(),
            prompt: "请用通俗易懂的语言解释下面这段文字，必要时补充背景与例子，帮助我快速理解。使用与原文相同的语言；只输出解释内容。\n\n{text}".into(),
            builtin: true,
        },
        AiPreset {
            id: "ai_rewrite".into(),
            name: "改写".into(),
            prompt: "请改写下面这段文字：保持原意，但换一种更清晰、更有条理或更正式的表达方式。使用与原文相同的语言；只输出改写后的文字，不要解释。\n\n{text}".into(),
            builtin: true,
        },
    ]
}

/// Prompt used by v0.13.0–v0.14.0 for the built-in `ai_polish` action.
/// Kept so rev8 -> rev9 migration can refresh only untouched built-in prompts.
const LEGACY_POLISH_PROMPT: &str = "请润色下面这段文字：保持原意与原有语言，使表达更通顺、自然、得体，修正错别字与标点；只输出润色后的文字，不要解释。\n\n{text}";

pub const CONFIG_REV: u32 = 10;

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
            ai_provider: default_ai_provider(),
            ai_base_url: default_ai_base_url(),
            ai_model: default_ai_model(),
            ai_cli_command: String::new(),
            ai_acp_command: String::new(),
            ai_consent: false,
            ai_presets: default_ai_presets(),
            ai_verified_signature: String::new(),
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
    let old_rev = cfg.config_rev;
    migrate(&mut cfg);
    if old_rev != cfg.config_rev {
        // Persist one-time upgrades (e.g. improved built-in prompts) so they
        // take effect immediately without waiting for the user to save settings.
        if let Err(e) = save(app, &cfg) {
            crate::log::log(format!("config migration save failed: {e}"));
        }
    }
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
    if cfg.config_rev < 8 {
        // v0.13.0 added AI actions: make sure the four built-in prompts exist
        // and the API provider has sane defaults. AI actions stay disabled in
        // `enabled_actions` until the user turns them on in the action list.
        for d in default_ai_presets() {
            if !cfg.ai_presets.iter().any(|p| p.id == d.id) {
                // Keep user presets first and append missing built-ins.
                cfg.ai_presets.push(d);
            }
        }
        if cfg.ai_provider.trim().is_empty() {
            cfg.ai_provider = default_ai_provider();
        }
        if cfg.ai_base_url.trim().is_empty() {
            cfg.ai_base_url = default_ai_base_url();
        }
        if cfg.ai_model.trim().is_empty() {
            cfg.ai_model = default_ai_model();
        }
        cfg.config_rev = 8;
    }
    if cfg.config_rev < 9 {
        // v0.14.1: strengthen the built-in polish prompt so already-decent text
        // gets actively improved instead of only 2-3 word substitutions.
        // Only replace the exact legacy prompt; user edits are left intact.
        if let Some(preset) = cfg
            .ai_presets
            .iter_mut()
            .find(|p| p.id == "ai_polish" && p.builtin && p.prompt == LEGACY_POLISH_PROMPT)
        {
            preset.prompt = default_ai_presets()
                .into_iter()
                .find(|d| d.id == "ai_polish")
                .map(|d| d.prompt)
                .unwrap_or_else(|| preset.prompt.clone());
        }
        cfg.config_rev = 9;
    }
    if cfg.config_rev < 10 {
        // v0.15.0 requires an in-settings connection test before AI actions
        // can be enabled. `ai_verified_signature` defaults to empty, so
        // existing installs are asked to verify their model once.
        cfg.config_rev = 10;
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
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert!(cfg.translate_popup);
        assert_eq!(cfg.translate_target, "auto");
        assert_eq!(cfg.translate_provider, "auto");
        assert_eq!(cfg.translate_api_url, "");
    }

    #[test]
    fn rev7_config_gets_ai_defaults_and_builtin_presets() {
        let json = r#"{"config_rev":7,"enabled_actions":["copy","translate"],"ai_provider":"","ai_base_url":"","ai_model":""}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert_eq!(cfg.ai_provider, "api");
        assert_eq!(cfg.ai_base_url, "https://api.openai.com/v1");
        assert_eq!(cfg.ai_model, "gpt-4o-mini");
        assert!(!cfg.ai_consent);
        let ids: Vec<&str> = cfg.ai_presets.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["ai_polish", "ai_summarize", "ai_explain", "ai_rewrite"]);
        assert!(cfg.ai_presets.iter().all(|p| p.builtin && p.prompt.contains("{text}")));
        // AI actions are opt-in: not silently added to the action bar.
        assert_eq!(cfg.enabled_actions, vec!["copy", "translate"]);
    }

    #[test]
    fn rev7_custom_ai_presets_survive_migration() {
        let json = r#"{"config_rev":7,"ai_presets":[{"id":"ai_polish","name":"精修","prompt":"自定义 {text}","builtin":true},{"id":"ai_custom_x","name":"列要点","prompt":"列出要点：{text}"}]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        let polish = cfg.ai_presets.iter().find(|p| p.id == "ai_polish").unwrap();
        assert_eq!(polish.name, "精修");
        assert_eq!(polish.prompt, "自定义 {text}");
        assert!(cfg.ai_presets.iter().any(|p| p.id == "ai_custom_x" && !p.builtin));
        // Missing built-ins are appended, existing order is kept.
        assert_eq!(cfg.ai_presets.len(), 5);
        assert_eq!(cfg.ai_presets[0].id, "ai_polish");
        assert_eq!(cfg.ai_presets[1].id, "ai_custom_x");
    }

    #[test]
    fn blank_preset_list_is_respected_on_modern_configs() {
        // rev 8 configs with an explicit empty list stay empty (user removed all).
        let json = r#"{"config_rev":8,"ai_presets":[]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert!(cfg.ai_presets.is_empty());
    }

    #[test]
    fn ai_settings_round_trip() {
        let json = r#"{"config_rev":8,"ai_provider":"acp","ai_base_url":"http://localhost:11434/v1","ai_model":"qwen2.5:7b","ai_cli_command":"ollama run qwen2.5:7b","ai_acp_command":"claude-code-acp","ai_consent":true,"ai_presets":[{"id":"ai_polish","name":"润色","prompt":"P {text}","builtin":true}]}"#;
        let mut cfg: Config = serde_json::from_str(json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.ai_provider, "acp");
        assert_eq!(cfg.ai_base_url, "http://localhost:11434/v1");
        assert_eq!(cfg.ai_model, "qwen2.5:7b");
        assert_eq!(cfg.ai_cli_command, "ollama run qwen2.5:7b");
        assert_eq!(cfg.ai_acp_command, "claude-code-acp");
        assert!(cfg.ai_consent);
        assert_eq!(cfg.ai_presets.len(), 1);
        assert_eq!(cfg.ai_presets[0].prompt, "P {text}");
    }

    #[test]
    fn rev8_legacy_polish_prompt_is_upgraded_but_custom_kept() {
        let json = format!(
            r#"{{"config_rev":8,"ai_presets":[{{"id":"ai_polish","name":"润色","prompt":{},"builtin":true}}]}}"#,
            serde_json::to_string(LEGACY_POLISH_PROMPT).unwrap()
        );
        let mut cfg: Config = serde_json::from_str(&json).unwrap();
        migrate(&mut cfg);
        assert_eq!(cfg.config_rev, CONFIG_REV);
        assert_eq!(cfg.ai_presets[0].prompt, default_ai_presets()[0].prompt);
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

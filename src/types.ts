export type ThemeMode = "auto" | "dark" | "light";
/** Where the action bar appears relative to the selection cursor. */
export type BarPosition = "auto" | "below" | "above";
/** Where the hover tooltip bubble appears relative to the bar. */
export type TooltipPosition = "above" | "below";

/** One AI action preset: an editable prompt template + the bar button name. */
export interface AiPreset {
  id: string;
  name: string;
  /** Prompt template; `{text}` is replaced by the selection (appended if absent). */
  prompt: string;
  builtin?: boolean;
}

/** A locally installed AI tool found by the settings-page auto-detection. */
export interface DetectedTool {
  id: string;
  name: string;
  note: string;
  /** Where the executable was found (absolute path when on PATH). */
  path: string;
  /** Recommended command for the "cli" provider, when applicable. */
  cli: string | null;
  /** Recommended command for the "acp" provider, when applicable. */
  acp: string | null;
}

/** A model enumerated from an installed CLI tool (`agy models`, `ollama list`). */
export interface DetectedModel {
  id: string;
  label: string;
}

/** Built-in AI presets; keep in sync with `default_ai_presets()` in config.rs. */
export const DEFAULT_AI_PRESETS: AiPreset[] = [
  {
    id: "ai_polish",
    name: "润色",
    prompt:
      "请对下面这段文字做明显的语言润色：在完全保留原意、事实和原有语言的前提下，主动优化措辞、句式节奏与搭配，消除重复、啰嗦和生硬表达，让文字更精炼、流畅、有质感；不要只改标点或个别字词，也不要扩写或改写事实。只输出润色后的文字，不要解释、标题或引号。\n\n{text}",
    builtin: true,
  },
  {
    id: "ai_summarize",
    name: "摘要",
    prompt:
      "请用简洁的语言概括下面这段文字的核心要点。保持原文语言，可用分点列出关键信息；只输出摘要，不要额外说明。\n\n{text}",
    builtin: true,
  },
  {
    id: "ai_explain",
    name: "解释",
    prompt:
      "请用通俗易懂的语言解释下面这段文字，必要时补充背景与例子，帮助我快速理解。使用与原文相同的语言；只输出解释内容。\n\n{text}",
    builtin: true,
  },
  {
    id: "ai_rewrite",
    name: "改写",
    prompt:
      "请改写下面这段文字：保持原意，但换一种更清晰、更有条理或更正式的表达方式。使用与原文相同的语言；只输出改写后的文字，不要解释。\n\n{text}",
    builtin: true,
  },
];

export const DEFAULT_AI_BASE_URL = "https://api.openai.com/v1";
export const DEFAULT_AI_MODEL = "gpt-4o-mini";

export interface Config {
  theme: ThemeMode;
  /** URL template for the "搜索" action; `{query}` is replaced by the encoded text. */
  search_template: string;
  /** URL template for the "translate" action; `{query}` is replaced by the encoded text. */
  translate_template: string;
  /** Action ids in display order. */
  enabled_actions: string[];
  trigger_on_drag: boolean;
  trigger_on_double_click: boolean;
  trigger_delay_ms: number;
  /** Maximum characters sent to search / translate / speak. */
  max_text_length: number;
  bar_position: BarPosition;
  tooltip_position: TooltipPosition;
  /** Check GitHub Releases for a newer version shortly after launch. */
  auto_check_update: boolean;
  /** Config schema revision used for one-time migrations. */
  config_rev: number;
  /** Record copy / paste / link actions in the history panel. */
  history_enabled: boolean;
  /** Days to keep history entries. */
  history_retention_days: number;
  /** Maximum number of history entries to keep. */
  history_max_entries: number;
  /** Custom history directory; empty = `<install dir>/history`. */
  history_dir: string;
  /** Icon size in CSS pixels. */
  icon_size: number;
  /** Font size for text-based action icons. */
  font_size: number;
  /** Inner padding between icons and the bar border. */
  bar_padding: number;
  /** Accent colour "#rrggbb"; empty follows the theme default. */
  accent_color: string;
  bar_animation: string;
  hover_animation: string;
  tooltip_animation: string;
  /** Global hotkey for showing the bar on the current selection; "off" disables it. */
  hotkey: string;
  /** Process names (e.g. "idea64.exe") where the bar never auto-appears. */
  excluded_apps: string[];
  /** Skip automatic triggering while a fullscreen app is in the foreground. */
  pause_on_fullscreen: boolean;
  /** Launch PopDock when signing in to Windows. */
  autostart: boolean;
  /** Whether the first-run onboarding has been completed. */
  onboarding_done: boolean;
  /** Show the "copied, pending paste" chip and tray badge after copy / cut. */
  pending_hint: boolean;
  /** Chip size: "standard" | "compact". */
  chip_size: "standard" | "compact";
  /** Chip elements — each can be hidden; hiding all leaves a status icon only. */
  chip_show_label: boolean;
  chip_show_chars: boolean;
  chip_show_preview: boolean;
  chip_show_status: boolean;
  chip_show_close: boolean;
  /** Show the in-place translation bubble under the action bar when translating. */
  translate_popup: boolean;
  /** Target language for the bubble: "auto" or a language code ("zh-CN", "en", …). */
  translate_target: string;
  /** "auto" (free providers with fallback) | "deepl" | "libre". */
  translate_provider: string;
  /** Optional custom endpoint for the selected provider; empty = default. */
  translate_api_url: string;
  /** AI provider: "api" (OpenAI-compatible) | "cli" (local command) | "acp" (ACP agent). */
  ai_provider: string;
  /** OpenAI-compatible base URL; `/chat/completions` is appended automatically. */
  ai_base_url: string;
  ai_model: string;
  /** Local CLI command line; prompt goes to stdin, or as one argument where `{prompt}` appears. */
  ai_cli_command: string;
  /** ACP agent command line (JSON-RPC over stdio). */
  ai_acp_command: string;
  /** First-use AI notice accepted. */
  ai_consent: boolean;
  /** AI action presets (editable built-ins + custom additions). */
  ai_presets: AiPreset[];
  /** Fingerprint of the provider config that last passed ai_test in settings. */
  ai_verified_signature: string;
}

export const DEFAULT_CONFIG: Config = {
  theme: "auto",
  search_template: "https://www.bing.com/search?q={query}",
  translate_template: "https://translate.google.com/?sl=auto&tl=zh-CN&text={query}&op=translate",
  enabled_actions: [
    "copy",
    "cut",
    "paste",
    "pin",
    "search",
    "translate",
    "openurl",
    "speak",
    "upper",
    "lower",
    "title",
    "trim",
    "count",
    "calc",
    "convert",
    "color",
    "jsonfmt",
    "jsonmin",
    "b64enc",
    "b64dec",
    "urlenc",
    "urldec",
    "camel",
    "snake",
    "kebab",
    "folder",
    "email",
  ],
  trigger_on_drag: true,
  trigger_on_double_click: true,
  trigger_delay_ms: 30,
  max_text_length: 4000,
  bar_position: "auto",
  tooltip_position: "above",
  auto_check_update: true,
  config_rev: 10,
  history_enabled: true,
  history_retention_days: 30,
  history_max_entries: 1000,
  history_dir: "",
  icon_size: 19,
  font_size: 13,
  bar_padding: 6,
  accent_color: "",
  bar_animation: "pop",
  hover_animation: "highlight",
  tooltip_animation: "pop",
  hotkey: "Ctrl+Alt+Space",
  excluded_apps: [],
  pause_on_fullscreen: true,
  autostart: false,
  onboarding_done: false,
  pending_hint: true,
  chip_size: "standard",
  chip_show_label: true,
  chip_show_chars: true,
  chip_show_preview: true,
  chip_show_status: true,
  chip_show_close: true,
  translate_popup: true,
  translate_target: "auto",
  translate_provider: "auto",
  translate_api_url: "",
  ai_provider: "api",
  ai_base_url: DEFAULT_AI_BASE_URL,
  ai_model: DEFAULT_AI_MODEL,
  ai_cli_command: "",
  ai_acp_command: "",
  ai_consent: false,
  ai_presets: DEFAULT_AI_PRESETS.map((p) => ({ ...p })),
  ai_verified_signature: "",
};

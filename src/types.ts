export type ThemeMode = "auto" | "dark" | "light";
export type SearchEngine = "bing" | "google" | "baidu" | "duckduckgo";
export type TranslateEngine = "google" | "bing";
/** Where the action bar appears relative to the selection cursor. */
export type BarPosition = "auto" | "below" | "above";
/** Where the hover tooltip bubble appears relative to the bar. */
export type TooltipPosition = "above" | "below";

export interface Config {
  theme: ThemeMode;
  search_engine: SearchEngine;
  translate_engine: TranslateEngine;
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
}

export const DEFAULT_CONFIG: Config = {
  theme: "auto",
  search_engine: "bing",
  translate_engine: "google",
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
  ],
  trigger_on_drag: true,
  trigger_on_double_click: true,
  trigger_delay_ms: 30,
  max_text_length: 4000,
  bar_position: "auto",
  tooltip_position: "above",
  auto_check_update: true,
  config_rev: 4,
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
};

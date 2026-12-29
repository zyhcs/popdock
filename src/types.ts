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
  config_rev: 2,
};

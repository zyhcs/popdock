/** URL templates for the "搜索" and "翻译" actions. `{query}` is replaced by the
 * URL-encoded selected text, so any site with a query string can be plugged in. */

export interface TemplatePreset {
  id: string;
  name: string;
  template: string;
}

export const SEARCH_PRESETS: TemplatePreset[] = [
  { id: "bing", name: "Bing", template: "https://www.bing.com/search?q={query}" },
  { id: "google", name: "Google", template: "https://www.google.com/search?q={query}" },
  { id: "baidu", name: "百度", template: "https://www.baidu.com/s?wd={query}" },
  { id: "duckduckgo", name: "DuckDuckGo", template: "https://duckduckgo.com/?q={query}" },
  { id: "perplexity", name: "Perplexity", template: "https://www.perplexity.ai/search?q={query}" },
  { id: "chatgpt", name: "ChatGPT", template: "https://chatgpt.com/?q={query}" },
];

export const TRANSLATE_PRESETS: TemplatePreset[] = [
  {
    id: "google",
    name: "Google 翻译",
    template: "https://translate.google.com/?sl=auto&tl=zh-CN&text={query}&op=translate",
  },
  {
    id: "bing",
    name: "Bing 翻译",
    template: "https://www.bing.com/translator?ref=TThis&text={query}&from=auto&to=zh-Hans",
  },
  { id: "deepl", name: "DeepL", template: "https://www.deepl.com/translator#auto/zh/{query}" },
  {
    id: "youdao",
    name: "有道翻译",
    template: "https://fanyi.youdao.com/result?word={query}&lang=en",
  },
];

export const DEFAULT_SEARCH_TEMPLATE = SEARCH_PRESETS[0].template;
export const DEFAULT_TRANSLATE_TEMPLATE = TRANSLATE_PRESETS[0].template;
export const QUERY_PLACEHOLDER = "{query}";

/** Which preset (if any) a template string matches; `"custom"` otherwise. */
export function presetForTemplate(presets: TemplatePreset[], template: string): string {
  const t = template.trim();
  const hit = presets.find((p) => p.template === t);
  return hit ? hit.id : "custom";
}

/** Build the final URL from a template; falls back to the default template when
 * the configured value is empty or has no `{query}` placeholder. */
export function fillTemplate(template: string, encodedQuery: string, fallback: string): string {
  const tpl = template.trim();
  const usable = tpl.includes(QUERY_PLACEHOLDER) ? tpl : fallback;
  return usable.split(QUERY_PLACEHOLDER).join(encodedQuery);
}

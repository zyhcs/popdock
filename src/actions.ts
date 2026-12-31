import { invoke } from "@tauri-apps/api/core";
import type { Config } from "./types";

export interface ActionOutcome {
  kind: "info";
  message: string;
}

export type ActionGroup = "clipboard" | "web" | "tools";

export interface ActionDef {
  id: string;
  label: string;
  hint: string;
  group: ActionGroup;
  icon: { svg?: string; text?: string };
  /** Optional visibility predicate; action is hidden when it returns false. */
  match?: (text: string) => boolean;
  run: (text: string, config: Config) => Promise<ActionOutcome | void>;
}

const svg = (inner: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${inner}</svg>`;

/** Extract an http(s) URL from the selected text, if it looks like one. */
export function detectUrl(raw: string): string | null {
  const t = raw.trim();
  if (!t || /\s/.test(t) || t.length > 2048) return null;
  if (/^https?:\/\/[^\s]+$/i.test(t)) return t;
  if (/^www\.[^\s]+\.[a-z]{2,}([/?#][^\s]*)?$/i.test(t)) return "https://" + t;
  if (
    /^[a-z0-9-]+(\.[a-z0-9-]+)*\.(com|cn|net|org|io|dev|app|co|ai|me|info|gov|edu|xyz|top|cc|tv|so|sh|gg)([/?#][^\s]*)?$/i.test(
      t,
    )
  ) {
    return "https://" + t;
  }
  return null;
}

const SEARCH_URLS: Record<Config["search_engine"], string> = {
  bing: "https://www.bing.com/search?q=",
  google: "https://www.google.com/search?q=",
  baidu: "https://www.baidu.com/s?wd=",
  duckduckgo: "https://duckduckgo.com/?q=",
};

const TRANSLATE_URLS: Record<Config["translate_engine"], (q: string) => string> = {
  google: (q) => `https://translate.google.com/?sl=auto&tl=zh-CN&text=${q}&op=translate`,
  bing: (q) => `https://www.bing.com/translator?ref=TThis&text=${q}&from=auto&to=zh-Hans`,
};

/** Append an entry to the persistent history panel (best effort). */
function recordHistory(kind: string, text: string, url?: string) {
  if (!text || !text.trim()) return;
  void invoke("history_add", { kind, text, url: url ?? null }).catch(() => {});
}

function clampText(text: string, config: Config): string {
  const limit = Math.max(100, config.max_text_length || 4000);
  return text.length > limit ? text.slice(0, limit) : text;
}

function toTitleCase(text: string): string {
  return text
    .toLowerCase()
    .replace(/(^|[\s\-_/([{"'“‘])(\p{L})/gu, (_, pre: string, ch: string) => pre + ch.toUpperCase());
}

function collapseWhitespace(text: string): string {
  return text.replace(/[ \t\u00a0]+/g, " ").replace(/\s*\n\s*/g, " ").trim();
}

function countStats(text: string): string {
  const chars = [...text].length;
  const nonSpace = [...text.replace(/\s/g, "")].length;
  const cjk = (text.match(/[\u3400-\u9fff\uf900-\ufaff]/g) || []).length;
  const latinWords = (text.match(/[A-Za-z0-9]+(?:['’-][A-Za-z0-9]+)*/g) || []).length;
  const words = cjk + latinWords;
  const lines = text.split(/\r?\n/).length;
  return `字数 ${words} · 字符 ${chars}（不含空白 ${nonSpace}）· 行数 ${lines}`;
}

export const ACTIONS: ActionDef[] = [
  {
    id: "copy",
    label: "复制",
    hint: "复制选中的文字到剪贴板",
    group: "clipboard",
    icon: {
      svg: svg(
        `<rect x="9" y="9" width="11" height="11" rx="2.5"/><path d="M5 15V6a2.5 2.5 0 0 1 2.5-2.5H16"/>`,
      ),
    },
    run: async (text) => {
      await invoke("copy_text", { text });
      recordHistory("copy", text);
      // Shows the "copied, not yet pasted" chip + tray badge.
      await invoke("clipboard_pending", { text, kind: "copy" }).catch(() => {});
    },
  },
  {
    id: "cut",
    label: "剪切",
    hint: "剪切选中的文字（Ctrl+X）",
    group: "clipboard",
    icon: {
      svg: svg(
        `<circle cx="6" cy="6" r="2.8"/><circle cx="6" cy="18" r="2.8"/><path d="M8.3 7.7 20 19M20 5 8.3 16.3"/>`,
      ),
    },
    run: async (text) => {
      await invoke("send_combo", { kind: "cut" });
      recordHistory("cut", text);
      // Ctrl+X fills the clipboard asynchronously; mark it once it settled.
      window.setTimeout(() => {
        void invoke("clipboard_pending", { text, kind: "cut" }).catch(() => {});
      }, 140);
    },
  },
  {
    id: "paste",
    label: "粘贴",
    hint: "把剪贴板内容粘贴到选区（Ctrl+V）",
    group: "clipboard",
    icon: {
      svg: svg(
        `<rect x="8" y="2.5" width="8" height="4" rx="1.2"/><path d="M16 4.5h2a2 2 0 0 1 2 2V20a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6.5a2 2 0 0 1 2-2h2"/><path d="M9 12.5h6M9 16.5h4"/>`,
      ),
    },
    run: async () => {
      const cb = await invoke<string>("read_clipboard").catch(() => "");
      await invoke("send_combo", { kind: "paste" });
      if (cb) recordHistory("paste", cb);
    },
  },
  {
    id: "pin",
    label: "贴到屏幕",
    hint: "把选中的文字贴成屏幕便签，跨窗口随时查看",
    group: "clipboard",
    icon: {
      svg: svg(
        `<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>`,
      ),
    },
    run: async (text) => {
      await invoke("pin_text", { text });
      recordHistory("pin", text);
    },
  },
  {
    id: "search",
    label: "搜索",
    hint: "用默认搜索引擎搜索选中文字",
    group: "web",
    icon: { svg: svg(`<circle cx="11" cy="11" r="7"/><path d="m20.5 20.5-4-4"/>`) },
    run: async (text, config) => {
      const q = encodeURIComponent(clampText(text.trim(), config));
      const url = SEARCH_URLS[config.search_engine] + q;
      await invoke("open_url", { url });
      recordHistory("search", text.trim(), url);
    },
  },
  {
    id: "translate",
    label: "翻译",
    hint: "在网页翻译中打开选中文字",
    group: "web",
    icon: {
      svg: svg(
        `<path d="M4 5h8M8 3v2M6 5c0 3.6 2.8 6.6 6 7.6M10.5 5c0 2.8-2.6 5.6-6.5 7"/><path d="M12.5 20l3.8-9 3.8 9M14 17h4.6"/>`,
      ),
    },
    run: async (text, config) => {
      const q = encodeURIComponent(clampText(text.trim(), config));
      const url = TRANSLATE_URLS[config.translate_engine](q);
      await invoke("open_url", { url });
      recordHistory("translate", text.trim(), url);
    },
  },
  {
    id: "openurl",
    label: "打开链接",
    hint: "在默认浏览器中打开选中的网址",
    group: "web",
    match: (text) => detectUrl(text) !== null,
    icon: {
      svg: svg(
        `<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 13.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h5.5"/>`,
      ),
    },
    run: async (text) => {
      const url = detectUrl(text);
      if (!url) throw new Error("不是有效的网址");
      await invoke("open_url", { url });
      recordHistory("link", url, url);
    },
  },
  {
    id: "speak",
    label: "朗读",
    hint: "用系统语音朗读选中文字",
    group: "tools",
    icon: {
      svg: svg(
        `<path d="M11 5 6.5 9H3.5v6h3L11 19V5Z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9 9 0 0 1 0 13"/>`,
      ),
    },
    run: async (text, config) => {
      const spoken = clampText(text.trim(), config).slice(0, 3000);
      await invoke("speak", { text: spoken });
      recordHistory("speak", spoken);
    },
  },
  {
    id: "upper",
    label: "全部大写",
    hint: "把选区转换为 UPPERCASE 并替换",
    group: "tools",
    icon: { text: "AA" },
    run: async (text) => {
      const result = text.toUpperCase();
      await invoke("paste_text", { text: result });
      recordHistory("edit", result);
    },
  },
  {
    id: "lower",
    label: "全部小写",
    hint: "把选区转换为 lowercase 并替换",
    group: "tools",
    icon: { text: "aa" },
    run: async (text) => {
      const result = text.toLowerCase();
      await invoke("paste_text", { text: result });
      recordHistory("edit", result);
    },
  },
  {
    id: "title",
    label: "首字母大写",
    hint: "把选区转换为 Title Case 并替换",
    group: "tools",
    icon: { text: "Aa" },
    run: async (text) => {
      const result = toTitleCase(text);
      await invoke("paste_text", { text: result });
      recordHistory("edit", result);
    },
  },
  {
    id: "trim",
    label: "整理文本",
    hint: "合并多余空格与换行后替换选区",
    group: "tools",
    icon: {
      svg: svg(`<path d="M4 6h16M4 12h11M4 18h16"/><path d="M18 10.5 20.5 12 18 13.5"/>`),
    },
    run: async (text) => {
      const result = collapseWhitespace(text);
      await invoke("paste_text", { text: result });
      recordHistory("edit", result);
    },
  },
  {
    id: "count",
    label: "字数统计",
    hint: "统计字数、字符数与行数",
    group: "tools",
    icon: {
      svg: svg(
        `<path d="M4 9h16M4 15h16M10 3.5 8.2 20.5M15.8 3.5 14 20.5"/>`,
      ),
    },
    run: async (text) => ({ kind: "info", message: countStats(text) }),
  },
];

const ACTION_MAP = new Map(ACTIONS.map((a) => [a.id, a]));

export function getAction(id: string): ActionDef | undefined {
  return ACTION_MAP.get(id);
}

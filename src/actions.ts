import { invoke } from "@tauri-apps/api/core";
import type { Config } from "./types";
import { DEFAULT_SEARCH_TEMPLATE, DEFAULT_TRANSLATE_TEMPLATE, fillTemplate } from "./templates";
import {
  convertUnits,
  decodeBase64,
  detectEmail,
  detectPath,
  encodeBase64,
  evalArithmetic,
  formatNumber,
  identifierWords,
  isJsonValue,
  looksLikeBase64,
  parseColor,
  toCamelCase,
  toKebabCase,
  toSnakeCase,
  urlDecode,
  urlEncode,
} from "./smart";

export type ActionOutcome =
  | {
      kind: "info";
      message: string;
      /** Optional CSS colour shown as a swatch in the info bubble (colour preview). */
      swatch?: string;
    }
  | {
      /** The bar renders the in-place translation bubble for the selection. */
      kind: "translate";
    }
  | {
      /** The bar runs an AI presets and renders the streaming result bubble. */
      kind: "ai";
      presetId: string;
    };

export type ActionGroup = "clipboard" | "web" | "tools" | "smart" | "ai";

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

/** Replace the selection with new text (simulated paste), shared by the
 * text-transform actions. */
async function replaceSelection(result: string, kind = "edit") {
  await invoke("paste_text", { text: result });
  recordHistory(kind, result);
}

/** Build a URL from a `{query}` template, falling back to the default one. */
function templateUrl(template: string, query: string, fallback: string): string {
  return fillTemplate(template, encodeURIComponent(query), fallback);
}

/** Append an entry to the persistent history panel (best effort). */
export function recordHistory(kind: string, text: string, url?: string) {
  if (!text || !text.trim()) return;
  void invoke("history_add", { kind, text, url: url ?? null }).catch(() => {});
}

export function clampText(text: string, config: Config): string {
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

/** Open the configured web translation template in the default browser. */
export async function openWebTranslate(text: string, config: Config): Promise<void> {
  const url = templateUrl(
    config.translate_template,
    clampText(text.trim(), config),
    DEFAULT_TRANSLATE_TEMPLATE,
  );
  await invoke("open_url", { url });
  recordHistory("translate", text.trim(), url);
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
    hint: "按搜索模板打开结果页（可在设置里自定义引擎）",
    group: "web",
    icon: { svg: svg(`<circle cx="11" cy="11" r="7"/><path d="m20.5 20.5-4-4"/>`) },
    run: async (text, config) => {
      const url = templateUrl(
        config.search_template,
        clampText(text.trim(), config),
        DEFAULT_SEARCH_TEMPLATE,
      );
      await invoke("open_url", { url });
      recordHistory("search", text.trim(), url);
    },
  },
  {
    id: "translate",
    label: "翻译",
    hint: "在动作栏下方直接显示译文，可复制、替换或朗读（可在设置里改为网页翻译）",
    group: "web",
    icon: {
      svg: svg(
        `<path d="M4 5h8M8 3v2M6 5c0 3.6 2.8 6.6 6 7.6M10.5 5c0 2.8-2.6 5.6-6.5 7"/><path d="M12.5 20l3.8-9 3.8 9M14 17h4.6"/>`,
      ),
    },
    run: async (text, config) => {
      if (config.translate_popup !== false) {
        return { kind: "translate" };
      }
      await openWebTranslate(text, config);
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
  // --- Context-aware "smart" actions: each one only appears when the
  // --- selected text matches what it can handle.
  {
    id: "calc",
    label: "计算",
    hint: "计算选中的算式（支持 + - * / ^ 括号与百分号）",
    group: "smart",
    match: (text) => evalArithmetic(text) !== null,
    icon: {
      svg: svg(
        `<rect x="5" y="3" width="14" height="18" rx="2.5"/><path d="M8.5 7.5h7M8.5 12h.01M12 12h.01M15.5 12h.01M8.5 16h.01M12 16h.01M15.5 16h.01"/>`,
      ),
    },
    run: async (text) => {
      const n = evalArithmetic(text);
      if (n === null) throw new Error("无法计算该算式");
      return { kind: "info", message: `= ${formatNumber(n)}` };
    },
  },
  {
    id: "convert",
    label: "单位换算",
    hint: "换算长度、重量、温度、存储、时间等单位（如 100 kg to lb、37°C 等于多少 华氏度）",
    group: "smart",
    match: (text) => convertUnits(text) !== null,
    icon: {
      svg: svg(`<path d="M4 8h14M14 4l4 4-4 4"/><path d="M20 16H6M10 12l-4 4 4 4"/>`),
    },
    run: async (text) => {
      const r = convertUnits(text);
      if (!r) throw new Error("无法换算该单位");
      return { kind: "info", message: r.text };
    },
  },
  {
    id: "color",
    label: "颜色预览",
    hint: "预览选中的颜色值（#hex、rgb/rgba）",
    group: "smart",
    match: (text) => parseColor(text) !== null,
    icon: {
      svg: svg(
        `<circle cx="12" cy="12" r="9"/><circle cx="12" cy="8" r="1.4"/><circle cx="8.2" cy="13" r="1.4"/><circle cx="15.8" cy="13" r="1.4"/>`,
      ),
    },
    run: async (text) => {
      const c = parseColor(text);
      if (!c) throw new Error("无法识别该颜色");
      return { kind: "info", message: `${c.hex} · ${c.hsl}`, swatch: c.css };
    },
  },
  {
    id: "jsonfmt",
    label: "格式化 JSON",
    hint: "把选中的 JSON 格式化为两空格缩进并替换选区",
    group: "smart",
    match: (text) => isJsonValue(text),
    icon: {
      svg: svg(
        `<path d="M8 4c-2 0-2 1.8-2 4s0 4-2 4c2 0 2 1.8 2 4s0 4 2 4"/><path d="M16 4c2 0 2 1.8 2 4s0 4 2 4c-2 0-2 1.8-2 4s0 4-2 4"/>`,
      ),
    },
    run: async (text) => {
      const pretty = JSON.stringify(JSON.parse(text), null, 2);
      await replaceSelection(pretty);
    },
  },
  {
    id: "jsonmin",
    label: "压缩 JSON",
    hint: "去掉选中的 JSON 中的空白并替换选区",
    group: "smart",
    match: (text) => isJsonValue(text),
    icon: {
      svg: svg(
        `<path d="M4 12h16"/><path d="M8 8l-4 4 4 4"/><path d="M16 8l4 4-4 4"/>`,
      ),
    },
    run: async (text) => {
      const min = JSON.stringify(JSON.parse(text));
      await replaceSelection(min);
    },
  },
  {
    id: "b64enc",
    label: "Base64 编码",
    hint: "把选中文字编码为 Base64 并替换选区",
    group: "smart",
    match: (text) => {
      const t = text.trim();
      return (
        t.length >= 3 &&
        t.length <= 200 &&
        /^[A-Za-z0-9_.\-/+=]+$/.test(t) &&
        identifierWords(t) === null &&
        !looksLikeBase64(t)
      );
    },
    icon: {
      svg: svg(`<rect x="3" y="5" width="8" height="14" rx="1.8"/><path d="M14 12h7M18 8.5 21.5 12 18 15.5"/>`),
    },
    run: async (text) => {
      await replaceSelection(encodeBase64(text));
    },
  },
  {
    id: "b64dec",
    label: "Base64 解码",
    hint: "把选中的 Base64 文本解码并替换选区",
    group: "smart",
    match: (text) => looksLikeBase64(text),
    icon: {
      svg: svg(`<rect x="13" y="5" width="8" height="14" rx="1.8"/><path d="M10 12H3M6 8.5 2.5 12 6 15.5"/>`),
    },
    run: async (text) => {
      const decoded = decodeBase64(text);
      if (decoded === null) throw new Error("无法解码这段 Base64");
      await replaceSelection(decoded);
    },
  },
  {
    id: "urlenc",
    label: "URL 编码",
    hint: "对选中文字做 URL 编码并替换选区",
    group: "smart",
    match: (text) => {
      if (urlEncode(text) === null) return false;
      const t = text.trim();
      if (/[\r\n]/.test(t) || t.length > 200) return false;
      // Unit conversions and arithmetic are handled by their own actions.
      if (convertUnits(t) !== null) return false;
      // Only single-line phrases: CJK snippets (tokens / parameters) or
      // multi-word English text; numbers, identifiers and URLs are skipped.
      if (/[\u3400-\u9fff]/.test(t)) return true;
      return /\s/.test(t) && (t.match(/[A-Za-z]{2,}/g) || []).length >= 2;
    },
    icon: { text: "%" },
    run: async (text) => {
      const enc = urlEncode(text);
      if (enc === null) throw new Error("无需编码");
      await replaceSelection(enc);
    },
  },
  {
    id: "urldec",
    label: "URL 解码",
    hint: "把选中的 URL 编码文本还原并替换选区",
    group: "smart",
    match: (text) => urlDecode(text) !== null,
    icon: {
      svg: svg(
        `<path d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1"/><path d="M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"/>`,
      ),
    },
    run: async (text) => {
      const dec = urlDecode(text);
      if (dec === null) throw new Error("无法解码");
      await replaceSelection(dec);
    },
  },
  {
    id: "camel",
    label: "camelCase",
    hint: "把选中的命名转换为 camelCase 并替换选区",
    group: "smart",
    match: (text) => {
      const w = identifierWords(text);
      return w !== null && toCamelCase(w) !== text.trim();
    },
    icon: { text: "cC" },
    run: async (text) => {
      const w = identifierWords(text);
      if (!w) throw new Error("无法拆分单词");
      await replaceSelection(toCamelCase(w));
    },
  },
  {
    id: "snake",
    label: "snake_case",
    hint: "把选中的命名转换为 snake_case 并替换选区",
    group: "smart",
    match: (text) => {
      const w = identifierWords(text);
      return w !== null && toSnakeCase(w) !== text.trim();
    },
    icon: { text: "s_s" },
    run: async (text) => {
      const w = identifierWords(text);
      if (!w) throw new Error("无法拆分单词");
      await replaceSelection(toSnakeCase(w));
    },
  },
  {
    id: "kebab",
    label: "kebab-case",
    hint: "把选中的命名转换为 kebab-case 并替换选区",
    group: "smart",
    match: (text) => {
      const w = identifierWords(text);
      return w !== null && toKebabCase(w) !== text.trim();
    },
    icon: { text: "k-k" },
    run: async (text) => {
      const w = identifierWords(text);
      if (!w) throw new Error("无法拆分单词");
      await replaceSelection(toKebabCase(w));
    },
  },
  {
    id: "folder",
    label: "打开所在文件夹",
    hint: "在资源管理器中打开选中的文件路径，或定位到所在文件夹",
    group: "smart",
    match: (text) => detectPath(text) !== null,
    icon: {
      svg: svg(
        `<path d="M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"/>`,
      ),
    },
    run: async (text) => {
      const p = detectPath(text);
      if (!p) throw new Error("不是有效的路径");
      await invoke("open_in_folder", { path: p });
      recordHistory("link", p);
    },
  },
  {
    id: "email",
    label: "写邮件",
    hint: "给选中的邮箱地址写新邮件",
    group: "smart",
    match: (text) => detectEmail(text) !== null,
    icon: {
      svg: svg(
        `<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="m4 7.5 8 5.5 8-5.5"/>`,
      ),
    },
    run: async (text) => {
      const addr = detectEmail(text);
      if (!addr) throw new Error("不是有效的邮箱地址");
      const url = `mailto:${addr}`;
      await invoke("open_url", { url });
      recordHistory("link", addr, url);
    },
  },
];

const ACTION_MAP = new Map(ACTIONS.map((a) => [a.id, a]));

function aiGlyph(name: string): string {
  const t = (name || "AI").trim();
  const first = Array.from(t)[0];
  return first ? first : "AI";
}

/** One action-bar button per configured AI prompt preset (Configured in
 * settings → 通用 → AI 动作; edited prompts take effect immediately). */
export function aiActions(config: Config): ActionDef[] {
  const presets = Array.isArray(config.ai_presets) ? config.ai_presets : [];
  return presets
    .filter((p) => p && typeof p.id === "string" && p.id)
    .map((p) => {
      const name = (p.name || "AI").trim() || "AI";
      return {
        id: p.id,
        label: name,
        hint: `用 AI 处理选中的文字：${name}（提示词可在设置里修改）`,
        group: "ai" as const,
        icon: { text: aiGlyph(name) },
        run: async (): Promise<ActionOutcome> => ({ kind: "ai", presetId: p.id }),
      };
    });
}

/** All actions in canonical order: fixed built-ins first, then AI presets. */
export function allActions(config: Config): ActionDef[] {
  return [...ACTIONS, ...aiActions(config)];
}

export function getAction(id: string, config?: Config): ActionDef | undefined {
  const fixed = ACTION_MAP.get(id);
  if (fixed) return fixed;
  if (!config) return undefined;
  return aiActions(config).find((a) => a.id === id);
}

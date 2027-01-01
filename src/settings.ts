import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./settings.css";
import { allActions, getAction, type ActionDef } from "./actions";
import { aiConfigSignature, aiSetupReady } from "./aiSetup";
import {
  DEFAULT_AI_BASE_URL,
  DEFAULT_AI_MODEL,
  DEFAULT_AI_PRESETS,
  DEFAULT_CONFIG,
  type AiPreset,
  type BarPosition,
  type Config,
  type DetectedModel,
  type DetectedTool,
  type ThemeMode,
  type TooltipPosition,
} from "./types";
import {
  DEFAULT_SEARCH_TEMPLATE,
  DEFAULT_TRANSLATE_TEMPLATE,
  QUERY_PLACEHOLDER,
  SEARCH_PRESETS,
  TRANSLATE_PRESETS,
  presetForTemplate,
  type TemplatePreset,
} from "./templates";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const themeSeg = $<HTMLDivElement>("theme-seg");
const barPosSeg = $<HTMLDivElement>("barpos-seg");
const tipSeg = $<HTMLDivElement>("tip-seg");
const trigDrag = $<HTMLInputElement>("trig-drag");
const trigDbl = $<HTMLInputElement>("trig-dbl");
const delayInput = $<HTMLInputElement>("delay");
const delayVal = $<HTMLSpanElement>("delay-val");
const maxlenInput = $<HTMLInputElement>("maxlen");
const maxlenVal = $<HTMLSpanElement>("maxlen-val");
const searchSelect = $<HTMLSelectElement>("search-engine");
const translateSelect = $<HTMLSelectElement>("translate-engine");
const searchTemplateInput = $<HTMLInputElement>("search-template");
const translateTemplateInput = $<HTMLInputElement>("translate-template");
const hotkeySelect = $<HTMLSelectElement>("hotkey");
const pauseFullscreen = $<HTMLInputElement>("pause-fullscreen");
const excludedApps = $<HTMLTextAreaElement>("excluded-apps");
const autostartToggle = $<HTMLInputElement>("autostart");
const pendingHintToggle = $<HTMLInputElement>("pending-hint");
const chipOptions = $<HTMLDivElement>("chip-options");
const chipSizeSeg = $<HTMLDivElement>("chip-size-seg");
const chipShowLabel = $<HTMLInputElement>("chip-show-label");
const chipShowChars = $<HTMLInputElement>("chip-show-chars");
const chipShowPreview = $<HTMLInputElement>("chip-show-preview");
const chipShowStatus = $<HTMLInputElement>("chip-show-status");
const chipShowClose = $<HTMLInputElement>("chip-show-close");
const translatePopup = $<HTMLInputElement>("translate-popup");
const translateTargetRow = $<HTMLDivElement>("translate-target-row");
const translateSourceRow = $<HTMLDivElement>("translate-source-row");
const translateTarget = $<HTMLSelectElement>("translate-target");
const translateProvider = $<HTMLSelectElement>("translate-provider");
const translateApiUrl = $<HTMLInputElement>("translate-api-url");
const translateKeyRow = $<HTMLDivElement>("translate-key-row");
const translateApiKey = $<HTMLInputElement>("translate-api-key");
const clearTranslateKeyBtn = $<HTMLButtonElement>("clear-translate-key");
const translateKeyStatus = $<HTMLDivElement>("translate-key-status");
const onboardingBtn = $<HTMLButtonElement>("open-onboarding");
// AI 动作 card
const aiProviderSeg = $<HTMLDivElement>("ai-provider-seg");
const aiReadyEl = $<HTMLDivElement>("ai-ready");
const aiEnabledHint = $<HTMLDivElement>("ai-enabled-hint");
const aiServiceRow = $<HTMLDivElement>("ai-service-row");
const aiModelRow = $<HTMLDivElement>("ai-model-row");
const aiKeyRow = $<HTMLDivElement>("ai-key-row");
const aiCliRow = $<HTMLDivElement>("ai-cli-row");
const aiAcpRow = $<HTMLDivElement>("ai-acp-row");
const aiApiService = $<HTMLSelectElement>("ai-api-service");
const aiBaseUrl = $<HTMLInputElement>("ai-base-url");
const aiModel = $<HTMLInputElement>("ai-model");
const aiModelList = $<HTMLDataListElement>("ai-model-list");
const aiApiKey = $<HTMLInputElement>("ai-api-key");
const clearAiKeyBtn = $<HTMLButtonElement>("clear-ai-key");
const aiKeyStatus = $<HTMLDivElement>("ai-key-status");
const aiCliCommand = $<HTMLInputElement>("ai-cli-command");
const aiAcpCommand = $<HTMLInputElement>("ai-acp-command");
const aiDetectCli = $<HTMLDivElement>("ai-detect-cli");
const aiDetectAcp = $<HTMLDivElement>("ai-detect-acp");
const aiCliModels = $<HTMLDivElement>("ai-cli-models");
const aiTestBtn = $<HTMLButtonElement>("ai-test");
const aiTestStatus = $<HTMLDivElement>("ai-test-status");
const aiPresetsEl = $<HTMLDivElement>("ai-presets");
const aiAddPresetBtn = $<HTMLButtonElement>("ai-add-preset");
const actionsEl = $<HTMLDivElement>("actions");
const statusEl = $<HTMLSpanElement>("status");
const saveBtn = $<HTMLButtonElement>("save");

// Grouped sidebar navigation; each feature owns its related settings + toggles.
const TAB_IDS = [
  "appearance", "behavior", "system", "actions",
  "search", "translate", "ai", "history", "update",
] as const;
type TabId = (typeof TAB_IDS)[number];
const TAB_LABELS: Record<TabId, string> = {
  appearance: "外观",
  behavior: "触发与行为",
  system: "系统",
  actions: "动作栏",
  search: "搜索",
  translate: "划词即译",
  ai: "AI 动作",
  history: "历史记录",
  update: "更新",
};
/** Feature page for actions whose configuration lives outside the 动作栏 page. */
const ACTION_CONFIG_TAB: Record<string, TabId> = {
  search: "search",
  translate: "translate",
};
const TAB_STORAGE_KEY = "popdock.settings.tab";
const tabsBar = $<HTMLElement>("tabs");
const panelsEl = $<HTMLElement>("panels");
const tabButtons = Array.from(tabsBar.querySelectorAll<HTMLButtonElement>('[role="tab"]'));
const tabPanels = Array.from(panelsEl.querySelectorAll<HTMLElement>(".tab-panel"));
const navGroups = Array.from(tabsBar.querySelectorAll<HTMLElement>(".nav-group"));
const navSearch = $<HTMLInputElement>("nav-search");
const crumbCurrent = $<HTMLElement>("crumb-current");
const updateDot = $<HTMLElement>("update-dot");
let activeTab: TabId = "appearance";

const autoUpdate = $<HTMLInputElement>("auto-update");
const verEl = $<HTMLSpanElement>("ver");
const checkBtn = $<HTMLButtonElement>("check-update");
const updateStatus = $<HTMLDivElement>("update-status");
const updatePanel = $<HTMLDivElement>("update-panel");
const progressWrap = $<HTMLDivElement>("progress-wrap");
const updateBar = $<HTMLDivElement>("update-bar");
const updateMsg = $<HTMLDivElement>("update-msg");
const downloadBtn = $<HTMLButtonElement>("download-update");
const installBtn = $<HTMLButtonElement>("install-update");
const cancelBtn = $<HTMLButtonElement>("cancel-update");
const notesBtn = $<HTMLButtonElement>("notes-update");
const siteBtn = $<HTMLButtonElement>("site-update");

function fillPresetSelect(select: HTMLSelectElement, presets: TemplatePreset[]) {
  select.innerHTML = "";
  for (const p of presets) {
    const opt = document.createElement("option");
    opt.value = p.id;
    opt.textContent = p.name;
    select.appendChild(opt);
  }
  const custom = document.createElement("option");
  custom.value = "custom";
  custom.textContent = "自定义模板…";
  select.appendChild(custom);
}

fillPresetSelect(searchSelect, SEARCH_PRESETS);
fillPresetSelect(translateSelect, TRANSLATE_PRESETS);

let config: Config = structuredClone(DEFAULT_CONFIG);
/** Display order of all actions (enabled + disabled), including AI presets. */
let order: string[] = allActions(config).map((a) => a.id);

const enabledSet = () => new Set(config.enabled_actions);

function normalizeOrder(cfg: Config): string[] {
  const all = allActions(cfg).map((a) => a.id);
  const known = new Set(all);
  const enabled = cfg.enabled_actions.filter((id) => known.has(id));
  const rest = all.filter((id) => !enabled.includes(id));
  return [...enabled, ...rest];
}

function setStatus(text: string, kind: "" | "saved" | "dirty" = "") {
  statusEl.textContent = text;
  statusEl.className = "status" + (kind ? " " + kind : "");
}

function markDirty() {
  setStatus("有未保存的更改", "dirty");
}

// --- tabs ---------------------------------------------------------------

function isTabId(value: string | null | undefined): value is TabId {
  return !!value && (TAB_IDS as readonly string[]).includes(value);
}

function readSavedTab(): TabId | null {
  try {
    const saved = window.localStorage.getItem(TAB_STORAGE_KEY);
    // Old versions stored "general" for the tab that is now 触发与行为.
    if (saved === "general") return "behavior";
    return isTabId(saved) ? saved : null;
  } catch {
    return null;
  }
}

function switchTab(id: TabId, opts: { focus?: boolean; persist?: boolean } = {}) {
  activeTab = id;
  for (const btn of tabButtons) {
    const on = btn.dataset.tab === id;
    btn.setAttribute("aria-selected", String(on));
    btn.tabIndex = on ? 0 : -1;
    if (on && opts.focus) btn.focus();
  }
  for (const panel of tabPanels) {
    panel.hidden = panel.dataset.panel !== id;
  }
  crumbCurrent.textContent = TAB_LABELS[id];
  panelsEl.scrollTop = 0;
  if (opts.persist !== false) {
    try {
      window.localStorage.setItem(TAB_STORAGE_KEY, id);
    } catch {
      // storage unavailable: the tab just won't be remembered
    }
  }
  // The appearance preview only animates while its tab is on screen.
  if (id === "appearance") {
    window.setTimeout(() => playPreview(), 80);
  } else {
    stopPreview();
  }
  // Prompt textareas can only be measured once the AI tab is visible.
  if (id === "ai") {
    aiPresetsEl
      .querySelectorAll<HTMLTextAreaElement>(".ai-preset-prompt")
      .forEach(fitAiPrompt);
  }
}

tabsBar.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('[role="tab"]');
  if (!btn) return;
  const id = btn.dataset.tab;
  if (isTabId(id)) switchTab(id);
});

tabsBar.addEventListener("keydown", (e) => {
  const cur = TAB_IDS.indexOf(activeTab);
  let next = -1;
  if (e.key === "ArrowDown" || e.key === "ArrowRight") next = (cur + 1) % TAB_IDS.length;
  else if (e.key === "ArrowUp" || e.key === "ArrowLeft") next = (cur - 1 + TAB_IDS.length) % TAB_IDS.length;
  else if (e.key === "Home") next = 0;
  else if (e.key === "End") next = TAB_IDS.length - 1;
  if (next < 0) return;
  e.preventDefault();
  switchTab(TAB_IDS[next], { focus: true });
});

/** Filter sidebar items by title or hint text (Orca-style settings search). */
navSearch.addEventListener("input", () => {
  const q = navSearch.value.trim().toLowerCase();
  for (const btn of tabButtons) {
    const label = btn.textContent?.toLowerCase() || "";
    const panel = tabPanels.find((p) => p.dataset.panel === btn.dataset.tab);
    const body = (panel?.textContent || "").toLowerCase();
    btn.hidden = !!q && !label.includes(q) && !body.includes(q);
  }
  for (const group of navGroups) {
    group.hidden = !group.querySelector('.tab:not([hidden])');
  }
});

function renderTheme() {
  for (const btn of themeSeg.querySelectorAll<HTMLButtonElement>("button")) {
    btn.classList.toggle("active", btn.dataset.value === config.theme);
    btn.setAttribute("aria-checked", String(btn.dataset.value === config.theme));
  }
}

function renderPositions() {
  for (const btn of barPosSeg.querySelectorAll<HTMLButtonElement>("button")) {
    const on = btn.dataset.value === config.bar_position;
    btn.classList.toggle("active", on);
    btn.setAttribute("aria-checked", String(on));
  }
  for (const btn of tipSeg.querySelectorAll<HTMLButtonElement>("button")) {
    const on = btn.dataset.value === config.tooltip_position;
    btn.classList.toggle("active", on);
    btn.setAttribute("aria-checked", String(on));
  }
}

function renderTriggers() {
  trigDrag.checked = config.trigger_on_drag;
  trigDbl.checked = config.trigger_on_double_click;
  delayInput.value = String(config.trigger_delay_ms);
  delayVal.textContent = `${config.trigger_delay_ms} ms`;
  maxlenInput.value = String(config.max_text_length);
  maxlenVal.textContent = String(config.max_text_length);
  renderTemplates();
}

/** Sync the preset selects and the (always editable) `{query}` URL inputs. */
function renderTemplates() {
  const search = config.search_template || DEFAULT_SEARCH_TEMPLATE;
  const translate = config.translate_template || DEFAULT_TRANSLATE_TEMPLATE;
  searchTemplateInput.value = search;
  translateTemplateInput.value = translate;
  searchSelect.value = presetForTemplate(SEARCH_PRESETS, search);
  translateSelect.value = presetForTemplate(TRANSLATE_PRESETS, translate);
}

const HOTKEY_OPTIONS = [
  "Ctrl+Alt+Space",
  "Ctrl+Alt+Q",
  "Ctrl+Shift+Space",
  "Alt+Q",
  "Alt+Shift+Q",
  "off",
];

function parseExcludedApps(text: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    const v = line.trim();
    if (!v) continue;
    const key = v.toLowerCase().replace(/\.exe$/, "");
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(v);
  }
  return out;
}

/** Whether a custom translation API key is stored in Windows Credential Manager. */
let hasTranslateKey = false;

const TRANSLATE_PROVIDERS = ["auto", "deepl", "libre"] as const;
const TRANSLATE_TARGETS = ["auto", "zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "ru"];

function translateProviderId(): (typeof TRANSLATE_PROVIDERS)[number] {
  const v = config.translate_provider;
  return (TRANSLATE_PROVIDERS as readonly string[]).includes(v)
    ? (v as (typeof TRANSLATE_PROVIDERS)[number])
    : "auto";
}

/** Sync the 划词即译 card: enabled state, provider-specific fields and key status. */
function renderTranslate() {
  const on = config.translate_popup !== false;
  translatePopup.checked = on;
  const provider = translateProviderId();
  const target = TRANSLATE_TARGETS.includes(config.translate_target) ? config.translate_target : "auto";
  translateTarget.value = target;
  translateProvider.value = provider;

  translateTargetRow.classList.toggle("disabled", !on);
  translateSourceRow.classList.toggle("disabled", !on);
  translateTarget.disabled = !on;
  translateProvider.disabled = !on;

  const custom = provider !== "auto";
  translateApiUrl.hidden = !custom;
  translateKeyRow.hidden = !custom;
  translateApiUrl.disabled = !custom || !on;
  translateApiKey.disabled = !custom || !on;
  translateApiUrl.value = config.translate_api_url || "";

  if (provider === "deepl") {
    translateApiUrl.placeholder = "接口地址（留空按密钥后缀自动选 api-free / api）";
    translateApiKey.placeholder = "DeepL API 密钥（保存到 Windows 凭据管理器）";
  } else if (provider === "libre") {
    translateApiUrl.placeholder = "https://libretranslate.com/translate（可填自建地址）";
    translateApiKey.placeholder = "API 密钥（可选）";
  } else {
    translateApiUrl.placeholder = "接口地址（留空使用默认）";
    translateApiKey.placeholder = "API 密钥";
  }
  translateApiKey.value = "";

  clearTranslateKeyBtn.hidden = !custom || !hasTranslateKey;
  clearTranslateKeyBtn.disabled = !custom || !on;
  if (!custom) {
    translateKeyStatus.textContent = "免费接口无需密钥：先尝试 Google，失败时自动改用必应";
    translateKeyStatus.className = "key-status";
  } else if (hasTranslateKey) {
    translateKeyStatus.textContent = "已保存密钥到 Windows 凭据管理器（不写入配置文件）";
    translateKeyStatus.className = "key-status ok";
  } else {
    translateKeyStatus.textContent = provider === "deepl" ? "尚未填写密钥，DeepL 需要 API 密钥才能使用" : "尚未填写密钥（LibreTranslate 公共实例或自建服务可能需要）";
    translateKeyStatus.className = "key-status";
  }
}

async function refreshTranslateKey() {
  try {
    hasTranslateKey = await invoke<boolean>("has_translate_key");
  } catch {
    hasTranslateKey = false;
  }
  renderTranslate();
}

// --- AI actions card -------------------------------------------------------

const AI_PROVIDERS = ["api", "cli", "acp"] as const;
type AiProviderId = (typeof AI_PROVIDERS)[number];

interface AiService {
  id: string;
  name: string;
  baseUrl: string;
  models: string[];
}

const AI_SERVICES: AiService[] = [
  {
    id: "openai",
    name: "OpenAI",
    baseUrl: DEFAULT_AI_BASE_URL,
    models: ["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini", "gpt-4.1"],
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    models: ["deepseek-chat", "deepseek-reasoner"],
  },
  {
    id: "qwen",
    name: "通义千问（阿里云百炼）",
    baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    models: ["qwen-plus", "qwen-turbo", "qwen-max"],
  },
  {
    id: "moonshot",
    name: "Kimi（Moonshot）",
    baseUrl: "https://api.moonshot.cn/v1",
    models: ["moonshot-v1-8k", "moonshot-v1-32k"],
  },
  {
    id: "siliconflow",
    name: "硅基流动 SiliconFlow",
    baseUrl: "https://api.siliconflow.cn/v1",
    models: ["deepseek-ai/DeepSeek-V3", "Qwen/Qwen2.5-72B-Instruct"],
  },
  {
    id: "zhipu",
    name: "智谱 GLM",
    baseUrl: "https://open.bigmodel.cn/api/paas/v4",
    models: ["glm-4-flash", "glm-4-plus"],
  },
  {
    id: "ollama",
    name: "Ollama（本机，无需密钥）",
    baseUrl: "http://localhost:11434/v1",
    models: ["qwen3", "llama3.2", "gemma3"],
  },
  { id: "custom", name: "自定义接口地址…", baseUrl: "", models: [] },
];

const CUSTOM_AI_PROMPT = "请按要求处理下面这段文字：\n\n{text}";

let hasAiKey = false;

function fillAiServices() {
  aiApiService.innerHTML = "";
  for (const s of AI_SERVICES) {
    const opt = document.createElement("option");
    opt.value = s.id;
    opt.textContent = s.name;
    aiApiService.appendChild(opt);
  }
}

function aiProviderId(): AiProviderId {
  const v = config.ai_provider;
  return (AI_PROVIDERS as readonly string[]).includes(v) ? (v as AiProviderId) : "api";
}

/** Current AI provider settings assembled from the form (used by test + verification). */
function currentAiConfig(): Config {
  return {
    ...config,
    ai_provider: aiProviderId(),
    ai_base_url: aiBaseUrl.value.trim() || DEFAULT_AI_BASE_URL,
    ai_model: aiModel.value.trim() || DEFAULT_AI_MODEL,
    ai_cli_command: aiCliCommand.value.trim(),
    ai_acp_command: aiAcpCommand.value.trim(),
  };
}

function aiHasCredentials(): boolean {
  return hasAiKey || !!aiApiKey.value.trim();
}

function aiVerifiedNow(): boolean {
  return aiSetupReady(currentAiConfig(), aiHasCredentials());
}

/** Update verification badge, action-switch lock state and test hint. */
function renderAiReady(testing = false) {
  const ready = aiVerifiedNow();
  const provider = aiProviderId();
  const label =
    provider === "api"
      ? "API 接口与模型"
      : provider === "cli"
        ? "本地 CLI 命令与模型"
        : "ACP Agent 命令";
  aiReadyEl.className = `ai-ready ${ready ? "ok" : "warn"}`;
  aiReadyEl.textContent = ready
    ? `✓ ${label}已通过连接测试，可以启用 AI 动作；修改配置后需重新测试。`
    : `⚠ ${label}尚未通过连接测试：请先填写下方配置并点击「测试连接」，通过后才能启用 AI 动作。`;
  aiEnabledHint.textContent = ready
    ? ""
    : "需先完成接入配置并通过「测试连接」，才能开启下面的动作开关。";
  if (!testing) {
    aiTestStatus.textContent = ready
      ? "当前配置已测试可用；如更换接口、模型或命令，请重新测试"
      : "用当前的接入方式发送一句测试文字，确认接口与模型可用；测试通过后自动保存，才能启用上面的 AI 动作";
    aiTestStatus.className = ready ? "hint ok" : "hint";
  }
  renderAiEnabledList();
  renderActions();
}

/** Match a base URL against the built-in service list (trailing slash ignored). */
function aiServiceId(baseUrl: string): string {
  const b = (baseUrl || "").trim().replace(/\/+$/, "").toLowerCase();
  if (!b) return "custom";
  const hit = AI_SERVICES.find(
    (s) => s.baseUrl && s.baseUrl.replace(/\/+$/, "").toLowerCase() === b,
  );
  return hit ? hit.id : "custom";
}

/** Update the service select, model suggestions and placeholders for a service. */
function syncAiServiceUi(svc: AiService | undefined) {
  aiApiService.value = svc ? svc.id : "custom";
  aiModelList.innerHTML = "";
  for (const m of svc?.models ?? []) {
    const o = document.createElement("option");
    o.value = m;
    aiModelList.appendChild(o);
  }
  aiBaseUrl.placeholder = svc?.baseUrl || "https://api.openai.com/v1";
  aiModel.placeholder = svc?.models[0] || "gpt-4o-mini";
}

/** Sync the AI 动作 card: provider-specific fields, key status and prompt templates. */
function renderAi() {
  if (!Array.isArray(config.ai_presets)) config.ai_presets = structuredClone(DEFAULT_AI_PRESETS);
  const provider = aiProviderId();
  setSeg(aiProviderSeg, provider);
  const api = provider === "api";
  aiServiceRow.hidden = !api;
  aiModelRow.hidden = !api;
  aiKeyRow.hidden = !api;
  aiCliRow.hidden = provider !== "cli";
  aiAcpRow.hidden = provider !== "acp";

  aiBaseUrl.value = config.ai_base_url || "";
  const svc = AI_SERVICES.find((s) => s.id === aiServiceId(config.ai_base_url || ""));
  syncAiServiceUi(svc);
  aiModel.value = config.ai_model || "";
  aiCliCommand.value = config.ai_cli_command || "";
  aiAcpCommand.value = config.ai_acp_command || "";

  aiApiKey.value = "";
  clearAiKeyBtn.hidden = !hasAiKey;
  if (hasAiKey) {
    aiKeyStatus.textContent = "已保存密钥到 Windows 凭据管理器（不写入配置文件）";
    aiKeyStatus.className = "key-status ok";
  } else if (svc?.id === "ollama") {
    aiKeyStatus.textContent = "本机 Ollama 通常无需密钥，可留空";
    aiKeyStatus.className = "key-status";
  } else {
    aiKeyStatus.textContent = "尚未填写密钥";
    aiKeyStatus.className = "key-status";
  }
  renderAiModels();
  renderAiPresets();
  renderAiReady();
}

async function refreshAiKey() {
  try {
    hasAiKey = await invoke<boolean>("has_ai_key");
  } catch {
    hasAiKey = false;
  }
  renderAi();
}

// ---------------------------------------------------------------------------
// Installed AI tool detection ("本机检测" chips)
// ---------------------------------------------------------------------------

/** Cached result of the PATH scan; null until the first detection finishes. */
let detectedTools: DetectedTool[] | null = null;

async function ensureAiDetected() {
  try {
    detectedTools = await invoke<DetectedTool[]>("ai_detect_tools");
  } catch {
    detectedTools = [];
  }
  renderAiDetect();
}

function renderDetectInto(
  container: HTMLDivElement,
  mode: "cli" | "acp",
  apply: (cmd: string) => void,
  current: () => string,
) {
  container.textContent = "";
  const pick = (t: DetectedTool) => (mode === "cli" ? t.cli : t.acp) || "";
  const tools = (detectedTools || []).filter((t) => pick(t));
  const line = document.createElement("div");
  line.className = "ai-detect-line";
  if (tools.length === 0) {
    line.textContent =
      mode === "acp"
        ? "未检测到可用的 ACP Agent。若你已通过本机 CLI（如 Antigravity / Ollama / Claude Code）使用模型，请切换到「本地 CLI」接入方式"
        : "未检测到可用的 AI 工具。安装 OpenCode、Gemini CLI、Ollama 等工具并确保命令在 PATH 中，重启 PopDock 后即可自动识别";
    container.appendChild(line);
    return;
  }
  line.textContent = `自动检测到本机的 ${tools.length} 个 AI 工具，点选填入：`;
  container.appendChild(line);
  const chips = document.createElement("div");
  chips.className = "ai-chips";
  for (const tool of tools) {
    const cmd = pick(tool);
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "ai-chip";
    chip.textContent = tool.name;
    chip.classList.toggle("on", cmd === current().trim());
    chip.title = `${tool.note}\n位置：${tool.path}\n命令：${cmd}`;
    chip.addEventListener("click", () => {
      apply(cmd);
      chips
        .querySelectorAll(".ai-chip")
        .forEach((el) => el.classList.toggle("on", el === chip));
    });
    chips.appendChild(chip);
  }
  const rerun = document.createElement("button");
  rerun.type = "button";
  rerun.className = "ai-chip rerun";
  rerun.textContent = "↻ 重新检测";
  rerun.title = "重新扫描 PATH（刚装好新工具时使用）";
  rerun.addEventListener("click", () => {
    detectedTools = null;
    void ensureAiDetected();
  });
  chips.appendChild(rerun);
  container.appendChild(chips);
}

function renderAiDetect() {
  renderDetectInto(
    aiDetectCli,
    "cli",
    (cmd) => {
      aiCliCommand.value = cmd;
      config.ai_cli_command = cmd;
      markDirty();
      renderAiModels();
      renderAiReady();
    },
    () => aiCliCommand.value,
  );
  renderDetectInto(
    aiDetectAcp,
    "acp",
    (cmd) => {
      aiAcpCommand.value = cmd;
      config.ai_acp_command = cmd;
      markDirty();
      renderAiReady();
    },
    () => aiAcpCommand.value,
  );
}

// ---------------------------------------------------------------------------
// Model selection ("选择模型" chips for tools that expose a model list)
// ---------------------------------------------------------------------------

/** Tool executables whose model list PopDock can enumerate. */
const MODEL_SOURCE_EXES = new Set(["agy", "ollama"]);

/** Cached model list keyed by executable base name. */
const aiModelCache = new Map<string, DetectedModel[]>();
let aiModelsLoading = false;

/** First token of a command, reduced to a lowercase bare executable name. */
function cliExeBase(cmd: string): string {
  const first = cmd.trim().split(/\s+/)[0] || "";
  const base = first.split(/[\\/]/).pop() || "";
  return base.replace(/\.exe$/i, "").toLowerCase();
}

/** The model id the command currently points at, if recognisable. */
function currentModelId(cmd: string, exe: string): string | null {
  if (exe === "ollama") {
    const m = cmd.match(/\brun\s+(\S+)/);
    return m ? m[1] : null;
  }
  const m = cmd.match(/--model\s+(\S+)/);
  return m ? m[1] : null;
}

/** Rewrite the command so it runs with the chosen model. */
function applyModelToCommand(cmd: string, exe: string, id: string): string {
  if (exe === "ollama") {
    const m = cmd.match(/^(\s*ollama\s+run\s+)(\S+)(.*)$/);
    if (m) return `${m[1]}${id}${m[3]}`;
    return `${cmd.trimEnd()} ${id}`;
  }
  const stripped = cmd.replace(/\s+--model\s+\S+/g, "").trimEnd();
  return `${stripped} --model ${id}`;
}

/** Render the model chips under the CLI command input (hidden when the
 * command's executable does not expose an enumerable model list). */
function renderAiModels() {
  const exe = cliExeBase(aiCliCommand.value);
  if (!MODEL_SOURCE_EXES.has(exe)) {
    aiCliModels.hidden = true;
    aiCliModels.textContent = "";
    return;
  }
  aiCliModels.hidden = false;
  aiCliModels.textContent = "";
  const models = aiModelCache.get(exe);
  const line = document.createElement("div");
  line.className = "ai-detect-line";
  if (aiModelsLoading) {
    line.textContent = "正在获取模型列表…（agy 首次抓取约需半分钟，请稍候）";
    aiCliModels.appendChild(line);
    return;
  }
  if (!models) {
    line.textContent =
      exe === "agy"
        ? "可以指定 Antigravity 的模型："
        : "可以指定 Ollama 已下载的模型：";
    aiCliModels.appendChild(line);
    const chips = document.createElement("div");
    chips.className = "ai-chips";
    const fetch = document.createElement("button");
    fetch.type = "button";
    fetch.className = "ai-chip";
    fetch.textContent = "⌄ 获取模型列表";
    fetch.addEventListener("click", () => {
      void fetchAiModels(exe);
    });
    chips.appendChild(fetch);
    aiCliModels.appendChild(chips);
    return;
  }
  if (models.length === 0) {
    line.textContent = "没有取到模型列表（工具可能还没登录或没有可用模型）";
    aiCliModels.appendChild(line);
    return;
  }
  const current = currentModelId(aiCliCommand.value, exe);
  line.textContent = `点击选用模型（${models.length} 个）：`;
  aiCliModels.appendChild(line);
  const chips = document.createElement("div");
  chips.className = "ai-chips";
  for (const m of models) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "ai-chip";
    chip.textContent = m.label;
    chip.title = m.id;
    chip.classList.toggle("on", current === m.id);
    chip.addEventListener("click", () => {
      aiCliCommand.value = applyModelToCommand(aiCliCommand.value, exe, m.id);
      config.ai_cli_command = aiCliCommand.value.trim();
      markDirty();
      renderAiModels();
      renderAiReady();
    });
    chips.appendChild(chip);
  }
  const refresh = document.createElement("button");
  refresh.type = "button";
  refresh.className = "ai-chip rerun";
  refresh.textContent = "↻ 刷新";
  refresh.addEventListener("click", () => {
    aiModelCache.delete(exe);
    renderAiModels();
    void fetchAiModels(exe);
  });
  chips.appendChild(refresh);
  aiCliModels.appendChild(chips);
}

/** Ask the backend for the tool's model list and cache the result. */
async function fetchAiModels(exe: string) {
  if (aiModelsLoading) return;
  aiModelsLoading = true;
  renderAiModels();
  try {
    const models = await invoke<DetectedModel[]>("ai_list_models", {
      command: aiCliCommand.value.trim(),
    });
    aiModelCache.set(exe, models);
  } catch (err) {
    console.error(err);
    aiModelCache.set(exe, []);
  } finally {
    aiModelsLoading = false;
    renderAiModels();
  }
}

/** Grow a prompt textarea to fit its content (capped, resizable by hand). */
function fitAiPrompt(el: HTMLTextAreaElement) {
  el.style.height = "auto";
  const h = el.scrollHeight;
  if (h > 0) el.style.height = `${Math.min(240, h + 2)}px`;
}

function renderAiPresets() {
  aiPresetsEl.innerHTML = "";
  const presets = config.ai_presets ?? [];
  presets.forEach((p) => {
    const card = document.createElement("div");
    card.className = "ai-preset";
    card.dataset.id = p.id;

    const head = document.createElement("div");
    head.className = "ai-preset-head";
    const nameInput = document.createElement("input");
    nameInput.type = "text";
    nameInput.className = "ai-preset-name";
    nameInput.value = p.name;
    nameInput.maxLength = 24;
    nameInput.placeholder = "动作名称";
    nameInput.setAttribute("aria-label", "AI 动作名称");
    nameInput.addEventListener("input", () => {
      p.name = nameInput.value;
      markDirty();
    });
    nameInput.addEventListener("change", () => renderActions());

    const tag = document.createElement("span");
    tag.className = "a-tag";
    tag.textContent = p.builtin ? "内置" : "自定义";

    const actions = document.createElement("div");
    actions.className = "ai-preset-actions";
    if (p.builtin) {
      const reset = document.createElement("button");
      reset.type = "button";
      reset.className = "ghost";
      reset.textContent = "恢复默认";
      reset.title = "把名称与提示词恢复为内置默认值";
      reset.addEventListener("click", () => {
        const def = DEFAULT_AI_PRESETS.find((d) => d.id === p.id);
        if (!def) return;
        p.name = def.name;
        p.prompt = def.prompt;
        renderAiPresets();
        renderActions();
        markDirty();
      });
      actions.appendChild(reset);
    } else {
      const del = document.createElement("button");
      del.type = "button";
      del.className = "ghost danger";
      del.textContent = "删除";
      del.addEventListener("click", () => {
        config.ai_presets = config.ai_presets.filter((x) => x.id !== p.id);
        config.enabled_actions = config.enabled_actions.filter((x) => x !== p.id);
        order = order.filter((x) => x !== p.id);
        renderAiPresets();
        renderActions();
        markDirty();
      });
      actions.appendChild(del);
    }
    head.append(nameInput, tag, actions);

    const prompt = document.createElement("textarea");
    prompt.className = "ai-preset-prompt";
    prompt.rows = 3;
    prompt.spellcheck = false;
    prompt.value = p.prompt;
    prompt.placeholder = "提示词，例如：请把下面这段文字翻译成英文：\n\n{text}";
    prompt.setAttribute("aria-label", `${p.name || "AI 动作"} 提示词`);
    prompt.addEventListener("input", () => {
      p.prompt = prompt.value;
      fitAiPrompt(prompt);
      markDirty();
    });

    card.append(head, prompt);
    aiPresetsEl.appendChild(card);
    window.requestAnimationFrame(() => fitAiPrompt(prompt));
  });
}

function addAiPreset() {
  if (!Array.isArray(config.ai_presets)) config.ai_presets = structuredClone(DEFAULT_AI_PRESETS);
  const customCount = config.ai_presets.filter((p) => !p.builtin).length;
  const id = `ai_custom_${Date.now().toString(36)}_${customCount + 1}`;
  const preset: AiPreset = {
    id,
    name: `自定义动作 ${customCount + 1}`,
    prompt: CUSTOM_AI_PROMPT,
    builtin: false,
  };
  config.ai_presets.push(preset);
  if (!order.includes(id)) order.push(id);
  renderAiPresets();
  renderActions();
  markDirty();
  const card = Array.from(aiPresetsEl.querySelectorAll<HTMLElement>(".ai-preset")).find(
    (el) => el.dataset.id === id,
  );
  card?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  const nameEl = card?.querySelector<HTMLInputElement>(".ai-preset-name");
  nameEl?.focus();
  nameEl?.select();
}

fillAiServices();

function renderGeneralExtras() {
  const hk = HOTKEY_OPTIONS.includes(config.hotkey) ? config.hotkey : "Ctrl+Alt+Space";
  hotkeySelect.value = hk;
  pauseFullscreen.checked = config.pause_on_fullscreen !== false;
  excludedApps.value = (config.excluded_apps || []).join("\n");
  autostartToggle.checked = !!config.autostart;
  pendingHintToggle.checked = config.pending_hint !== false;
  setSeg(chipSizeSeg, config.chip_size === "compact" ? "compact" : "standard");
  chipShowLabel.checked = config.chip_show_label !== false;
  chipShowChars.checked = config.chip_show_chars !== false;
  chipShowPreview.checked = config.chip_show_preview !== false;
  chipShowStatus.checked = config.chip_show_status !== false;
  chipShowClose.checked = config.chip_show_close !== false;
  chipOptions.classList.toggle("disabled", config.pending_hint === false);
  renderTranslate();
  renderAi();
}

function iconNode(def: ActionDef): HTMLDivElement {
  const el = document.createElement("div");
  el.className = "a-icon";
  if (def.icon.svg) {
    el.innerHTML = def.icon.svg;
  } else {
    const t = document.createElement("span");
    t.className = "txt";
    t.textContent = def.icon.text ?? "?";
    el.appendChild(t);
  }
  return el;
}

interface DragState {
  id: string;
  row: HTMLElement;
  pointerId: number;
  lastY: number;
  targetId: string | null;
  after: boolean;
  ghost: HTMLElement;
}

let drag: DragState | null = null;
let dragRaf = 0;

function clearDropMarks() {
  actionsEl
    .querySelectorAll<HTMLElement>(".action-row")
    .forEach((r) => r.classList.remove("drop-before", "drop-after"));
}

function reorderActions(draggedId: string, targetId: string, after: boolean) {
  if (draggedId === targetId) return;
  const from = order.indexOf(draggedId);
  if (from < 0) return;
  order.splice(from, 1);
  const targetIdx = order.indexOf(targetId);
  if (targetIdx < 0) {
    order.splice(from, 0, draggedId);
    return;
  }
  order.splice(after ? targetIdx + 1 : targetIdx, 0, draggedId);
  renderActions();
  markDirty();
}

/** Recompute which row the pointer is over and show the insertion line. */
function updateDropTarget(clientY: number) {
  if (!drag) return;
  const rows = Array.from(actionsEl.querySelectorAll<HTMLElement>(".action-row")).filter(
    (r) => r !== drag!.row,
  );
  if (rows.length === 0) return;

  let target: HTMLElement | null = null;
  for (const r of rows) {
    const rect = r.getBoundingClientRect();
    if (clientY >= rect.top && clientY <= rect.bottom) {
      target = r;
      break;
    }
  }
  if (!target) {
    // Pointer is above the first row or below the last one: snap to nearest.
    let bestDist = Infinity;
    for (const r of rows) {
      const rect = r.getBoundingClientRect();
      const mid = rect.top + rect.height / 2;
      const d = Math.abs(clientY - mid);
      if (d < bestDist) {
        bestDist = d;
        target = r;
      }
    }
  }
  if (!target) return;

  const rect = target.getBoundingClientRect();
  const after = clientY > rect.top + rect.height / 2;
  const targetId = target.dataset.id ?? null;

  actionsEl
    .querySelectorAll<HTMLElement>(".action-row")
    .forEach((r) => r.classList.remove("drop-before", "drop-after"));
  if (targetId && targetId !== drag.id) {
    target.classList.add(after ? "drop-after" : "drop-before");
    drag.targetId = targetId;
    drag.after = after;
  } else {
    drag.targetId = null;
  }
}

function autoScrollTick() {
  if (!drag) return;
  const margin = 64;
  const rect = panelsEl.getBoundingClientRect();
  if (drag.lastY < rect.top + margin) {
    panelsEl.scrollTop -= Math.ceil((rect.top + margin - drag.lastY) / 4);
    updateDropTarget(drag.lastY);
  } else if (drag.lastY > rect.bottom - margin) {
    panelsEl.scrollTop += Math.ceil((drag.lastY - (rect.bottom - margin)) / 4);
    updateDropTarget(drag.lastY);
  }
  dragRaf = requestAnimationFrame(autoScrollTick);
}

function endDrag(commit: boolean) {
  if (!drag) return;
  const { id, row, targetId, after, ghost } = drag;
  drag = null;
  cancelAnimationFrame(dragRaf);
  ghost.remove();
  row.classList.remove("dragging");
  document.body.classList.remove("reordering");
  clearDropMarks();
  if (commit && targetId) reorderActions(id, targetId, after);
}

/** Feature page holding the configuration for an action, if any. */
function configTabFor(id: string): TabId | null {
  if (ACTION_CONFIG_TAB[id]) return ACTION_CONFIG_TAB[id];
  return (config.ai_presets || []).some((p) => p.id === id) ? "ai" : null;
}

/** Toggle an action from either the 动作栏 page or its own feature page. */
function defIsAiAction(id: string): boolean {
  return getAction(id, config)?.group === "ai";
}

function setActionEnabled(id: string, on: boolean) {
  if (on && defIsAiAction(id) && !aiVerifiedNow()) {
    switchTab("ai");
    setStatus("请先在「AI 动作」里完成模型配置并通过「测试连接」", "dirty");
    renderAiReady();
    return;
  }
  if (on) {
    if (!config.enabled_actions.includes(id)) config.enabled_actions.push(id);
  } else {
    config.enabled_actions = config.enabled_actions.filter((x) => x !== id);
  }
  renderActions();
  renderLinkedActionSwitches();
  renderAiEnabledList();
  markDirty();
}

/** Keep switches on feature pages (search / translate) in sync with the config. */
function renderLinkedActionSwitches() {
  const enabled = enabledSet();
  document.querySelectorAll<HTMLInputElement>("input[data-linked-action]").forEach((input) => {
    input.checked = enabled.has(input.dataset.linkedAction || "");
  });
}

/** AI action switches shown right beside their provider / prompt configuration. */
function renderAiEnabledList() {
  const el = $<HTMLDivElement>("ai-enabled-list");
  const enabled = enabledSet();
  const verified = aiVerifiedNow();
  el.innerHTML = "";
  el.classList.toggle("locked", !verified);
  const presets = config.ai_presets || [];
  if (!presets.length) {
    el.textContent = "暂无 AI 动作，可在下方「提示词模板」新增";
    return;
  }
  for (const p of presets) {
    const row = document.createElement("div");
    row.className = "ai-enabled-row";
    const glyph = document.createElement("span");
    glyph.className = "a-glyph";
    glyph.textContent = Array.from((p.name || "AI").trim())[0] || "A";
    const meta = document.createElement("div");
    meta.className = "a-meta";
    const name = document.createElement("div");
    name.className = "a-name";
    name.textContent = p.name;
    const hint = document.createElement("div");
    hint.className = "a-hint";
    hint.textContent = (p.prompt || "").replace(/\s+/g, " ").slice(0, 90);
    meta.append(name, hint);
    const sw = document.createElement("label");
    sw.className = "switch";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = enabled.has(p.id);
    input.disabled = !verified;
    input.title = verified ? "" : "请先在下方完成接入配置并通过「测试连接」";
    input.addEventListener("change", () => setActionEnabled(p.id, input.checked));
    const track = document.createElement("span");
    track.classList.toggle("locked", !verified);
    track.className = "track";
    sw.append(input, track);
    row.append(glyph, meta, sw);
    el.appendChild(row);
  }
}

function renderActions() {
  actionsEl.innerHTML = "";
  const enabled = enabledSet();
  const aiVerified = aiVerifiedNow();

  order.forEach((id, index) => {
    const def = getAction(id, config);
    if (!def) return;
    const on = enabled.has(id);

    const row = document.createElement("div");
    row.className = "action-row" + (on ? "" : " off");
    row.dataset.id = id;

    // Drag handle: pointer-based drag to reorder anywhere in the list.
    const handle = document.createElement("div");
    handle.className = "a-handle";
    handle.title = "按住拖动调整顺序";
    handle.setAttribute("aria-label", `拖动 ${def.label} 调整顺序`);
    handle.innerHTML = `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="9" cy="6" r="1.7"/><circle cx="15" cy="6" r="1.7"/><circle cx="9" cy="12" r="1.7"/><circle cx="15" cy="12" r="1.7"/><circle cx="9" cy="18" r="1.7"/><circle cx="15" cy="18" r="1.7"/></svg>`;
    handle.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || drag) return;
      e.preventDefault();
      handle.setPointerCapture(e.pointerId);

      const ghost = document.createElement("div");
      ghost.className = "drag-ghost";
      ghost.append(iconNode(def));
      const label = document.createElement("span");
      label.textContent = def.label;
      ghost.appendChild(label);
      ghost.style.left = `${e.clientX}px`;
      ghost.style.top = `${e.clientY}px`;
      document.body.appendChild(ghost);

      drag = {
        id,
        row,
        pointerId: e.pointerId,
        lastY: e.clientY,
        targetId: null,
        after: false,
        ghost,
      };
      row.classList.add("dragging");
      document.body.classList.add("reordering");
      dragRaf = requestAnimationFrame(autoScrollTick);
    });
    handle.addEventListener("pointermove", (e) => {
      if (!drag || drag.pointerId !== e.pointerId) return;
      drag.lastY = e.clientY;
      drag.ghost.style.left = `${e.clientX}px`;
      drag.ghost.style.top = `${e.clientY}px`;
      updateDropTarget(e.clientY);
    });
    handle.addEventListener("pointerup", (e) => {
      if (!drag || drag.pointerId !== e.pointerId) return;
      endDrag(true);
    });
    handle.addEventListener("pointercancel", (e) => {
      if (!drag || drag.pointerId !== e.pointerId) return;
      endDrag(false);
    });
    handle.addEventListener("lostpointercapture", () => {
      // Safety net: if the capture is lost without pointerup, cancel the drag.
      if (drag) endDrag(false);
    });
    row.appendChild(handle);

    const meta = document.createElement("div");
    meta.className = "a-meta";
    const name = document.createElement("div");
    name.className = "a-name";
    name.textContent = def.label;
    if (def.match) {
      const tag = document.createElement("span");
      tag.className = "a-tag";
      tag.textContent = "按内容显示";
      name.appendChild(tag);
    } else if (def.group === "ai") {
      const tag = document.createElement("span");
      tag.className = "a-tag";
      tag.textContent = "AI";
      name.appendChild(tag);
    }
    const hint = document.createElement("div");
    hint.className = "a-hint";
    hint.textContent =
      def.group === "ai" && !aiVerified ? `${def.hint}（需先在「AI 动作」测试连接）` : def.hint;
    meta.append(name, hint);
    row.appendChild(meta);

    const orderBox = document.createElement("div");
    orderBox.className = "a-order";
    const up = document.createElement("button");
    up.type = "button";
    up.className = "icon-btn";
    up.textContent = "↑";
    up.title = "上移";
    up.disabled = index === 0;
    up.addEventListener("click", () => {
      [order[index - 1], order[index]] = [order[index], order[index - 1]];
      renderActions();
      markDirty();
    });
    const down = document.createElement("button");
    down.type = "button";
    down.className = "icon-btn";
    down.textContent = "↓";
    down.title = "下移";
    down.disabled = index === order.length - 1;
    down.addEventListener("click", () => {
      [order[index + 1], order[index]] = [order[index], order[index + 1]];
      renderActions();
      markDirty();
    });
    orderBox.append(up, down);
    row.appendChild(orderBox);

    const cfgTab = configTabFor(id);
    if (cfgTab) {
      const blocked = def.group === "ai" && !aiVerified;
      const link = document.createElement("button");
      link.type = "button";
      link.className = "a-config" + (blocked ? " warn" : "");
      link.textContent = blocked ? "去测试" : "配置";
      link.title = `前往「${TAB_LABELS[cfgTab]}」${blocked ? "完成连接测试" : "调整相关配置"}`;
      link.addEventListener("click", () => switchTab(cfgTab));
      row.appendChild(link);
    }

    const sw = document.createElement("label");
    sw.className = "switch";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = on;
    input.disabled = def.group === "ai" && !aiVerified;
    input.addEventListener("change", () => setActionEnabled(id, input.checked));
    const track = document.createElement("span");
    track.className = "track" + (input.disabled ? " locked" : "");
    sw.append(input, track);
    row.appendChild(sw);

    actionsEl.appendChild(row);
  });
}

function renderAll() {
  renderTheme();
  renderAppearance();
  renderHistory();
  renderPositions();
  renderTriggers();
  renderGeneralExtras();
  renderLinkedActionSwitches();
  renderActions();
}

// --- event bindings -------------------------------------------------------

// Feature-page switches that control action-bar visibility.
document.querySelectorAll<HTMLInputElement>("input[data-linked-action]").forEach((input) => {
  input.addEventListener("change", () => {
    const id = input.dataset.linkedAction;
    if (id) setActionEnabled(id, input.checked);
  });
});

themeSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.theme = btn.dataset.value as ThemeMode;
  renderTheme();
  renderAppearance();
  markDirty();
});

barPosSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.bar_position = btn.dataset.value as BarPosition;
  renderPositions();
  markDirty();
});

tipSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.tooltip_position = btn.dataset.value as TooltipPosition;
  renderPositions();
  renderAppearance();
  playPreview();
  markDirty();
});

trigDrag.addEventListener("change", () => {
  config.trigger_on_drag = trigDrag.checked;
  markDirty();
});

trigDbl.addEventListener("change", () => {
  config.trigger_on_double_click = trigDbl.checked;
  markDirty();
});

delayInput.addEventListener("input", () => {
  config.trigger_delay_ms = Number(delayInput.value);
  delayVal.textContent = `${config.trigger_delay_ms} ms`;
  markDirty();
});

maxlenInput.addEventListener("input", () => {
  config.max_text_length = Number(maxlenInput.value);
  maxlenVal.textContent = String(config.max_text_length);
  markDirty();
});

searchSelect.addEventListener("change", () => {
  const hit = SEARCH_PRESETS.find((p) => p.id === searchSelect.value);
  if (!hit) {
    // "自定义模板…": let the user edit the template, keep the current value.
    searchTemplateInput.focus();
    searchTemplateInput.select();
    return;
  }
  config.search_template = hit.template;
  renderTemplates();
  markDirty();
});

translateSelect.addEventListener("change", () => {
  const hit = TRANSLATE_PRESETS.find((p) => p.id === translateSelect.value);
  if (!hit) {
    translateTemplateInput.focus();
    translateTemplateInput.select();
    return;
  }
  config.translate_template = hit.template;
  renderTemplates();
  markDirty();
});

searchTemplateInput.addEventListener("input", () => {
  config.search_template = searchTemplateInput.value.trim();
  searchSelect.value = presetForTemplate(SEARCH_PRESETS, config.search_template);
  markDirty();
});

translateTemplateInput.addEventListener("input", () => {
  config.translate_template = translateTemplateInput.value.trim();
  translateSelect.value = presetForTemplate(TRANSLATE_PRESETS, config.translate_template);
  markDirty();
});

hotkeySelect.addEventListener("change", () => {
  config.hotkey = hotkeySelect.value;
  markDirty();
});

pauseFullscreen.addEventListener("change", () => {
  config.pause_on_fullscreen = pauseFullscreen.checked;
  markDirty();
});

excludedApps.addEventListener("input", () => {
  config.excluded_apps = parseExcludedApps(excludedApps.value);
  markDirty();
});

autostartToggle.addEventListener("change", () => {
  config.autostart = autostartToggle.checked;
  markDirty();
});

pendingHintToggle.addEventListener("change", () => {
  config.pending_hint = pendingHintToggle.checked;
  chipOptions.classList.toggle("disabled", !pendingHintToggle.checked);
  markDirty();
});

chipSizeSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.chip_size = btn.dataset.value === "compact" ? "compact" : "standard";
  setSeg(chipSizeSeg, config.chip_size);
  markDirty();
});

const chipToggles: Array<
  [HTMLInputElement, "chip_show_label" | "chip_show_chars" | "chip_show_preview" | "chip_show_status" | "chip_show_close"]
> = [
  [chipShowLabel, "chip_show_label"],
  [chipShowChars, "chip_show_chars"],
  [chipShowPreview, "chip_show_preview"],
  [chipShowStatus, "chip_show_status"],
  [chipShowClose, "chip_show_close"],
];
for (const [el, key] of chipToggles) {
  el.addEventListener("change", () => {
    config[key] = el.checked;
    markDirty();
  });
}

translatePopup.addEventListener("change", () => {
  config.translate_popup = translatePopup.checked;
  renderTranslate();
  markDirty();
});

translateTarget.addEventListener("change", () => {
  config.translate_target = translateTarget.value;
  markDirty();
});

translateProvider.addEventListener("change", () => {
  config.translate_provider = translateProvider.value;
  renderTranslate();
  markDirty();
});

translateApiUrl.addEventListener("input", () => {
  config.translate_api_url = translateApiUrl.value.trim();
  markDirty();
});

translateApiKey.addEventListener("input", () => {
  markDirty();
});

clearTranslateKeyBtn.addEventListener("click", async () => {
  clearTranslateKeyBtn.disabled = true;
  try {
    hasTranslateKey = await invoke<boolean>("set_translate_key", { key: "" });
    renderTranslate();
    setStatus("已清除翻译密钥", "saved");
    window.setTimeout(() => {
      if (statusEl.textContent === "已清除翻译密钥") setStatus("");
    }, 2000);
  } catch (err) {
    setStatus(`清除密钥失败：${String(err)}`, "dirty");
  } finally {
    clearTranslateKeyBtn.disabled = false;
  }
});

aiProviderSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  const v = btn.dataset.value;
  config.ai_provider = (AI_PROVIDERS as readonly string[]).includes(v || "") ? v! : "api";
  renderAi();
  markDirty();
});

aiApiService.addEventListener("change", () => {
  const svc = AI_SERVICES.find((s) => s.id === aiApiService.value);
  if (!svc) return;
  if (svc.id === "custom") {
    syncAiServiceUi(svc);
    aiBaseUrl.focus();
    aiBaseUrl.select();
    return;
  }
  config.ai_base_url = svc.baseUrl;
  if (!svc.models.includes(config.ai_model)) {
    config.ai_model = svc.models[0] || DEFAULT_AI_MODEL;
  }
  renderAi();
  markDirty();
});

aiBaseUrl.addEventListener("input", () => {
  config.ai_base_url = aiBaseUrl.value.trim();
  const svc = AI_SERVICES.find((s) => s.id === aiServiceId(config.ai_base_url));
  syncAiServiceUi(svc);
  markDirty();
  renderAiReady();
});

aiModel.addEventListener("input", () => {
  config.ai_model = aiModel.value.trim();
  markDirty();
  renderAiReady();
});

aiApiKey.addEventListener("input", () => {
  markDirty();
  renderAiReady();
});

aiCliCommand.addEventListener("input", () => {
  config.ai_cli_command = aiCliCommand.value.trim();
  markDirty();
  renderAiModels();
  renderAiReady();
});

aiAcpCommand.addEventListener("input", () => {
  config.ai_acp_command = aiAcpCommand.value.trim();
  markDirty();
  renderAiReady();
});

aiAddPresetBtn.addEventListener("click", () => {
  addAiPreset();
});

clearAiKeyBtn.addEventListener("click", async () => {
  clearAiKeyBtn.disabled = true;
  try {
    hasAiKey = await invoke<boolean>("set_ai_key", { key: "" });
    renderAi();
    setStatus("已清除 AI 密钥", "saved");
    window.setTimeout(() => {
      if (statusEl.textContent === "已清除 AI 密钥") setStatus("");
    }, 2000);
  } catch (err) {
    setStatus(`清除 AI 密钥失败：${String(err)}`, "dirty");
  } finally {
    clearAiKeyBtn.disabled = false;
  }
});

aiTestBtn.addEventListener("click", async () => {
  aiTestBtn.disabled = true;
  aiTestStatus.textContent = "正在测试连接…（本地 CLI / ACP 可能较慢）";
  aiTestStatus.className = "hint";
  const testCfg = currentAiConfig();
  const typedKey = aiApiKey.value.trim();
  try {
    const reply = await invoke<string>("ai_test", {
      config: testCfg,
      key: typedKey || null,
    });
    const verified: Config = {
      ...testCfg,
      ai_verified_signature: aiConfigSignature(testCfg, hasAiKey || !!typedKey),
    };
    config = verified;
    if (typedKey) {
      hasAiKey = await invoke<boolean>("set_ai_key", { key: typedKey });
      aiApiKey.value = "";
    }
    await invoke("save_config", { config: verified });
    setStatus("连接测试通过，已保存", "saved");
    aiTestStatus.textContent = `✓ 连接成功：${reply}。已保存校验结果，现在可以启用 AI 动作。`;
    aiTestStatus.className = "hint ok";
    renderAi();
  } catch (err) {
    config = { ...config, ai_verified_signature: "" };
    await invoke("save_config", { config }).catch(() => {});
    aiTestStatus.textContent = `连接失败：${String(err)}`;
    aiTestStatus.className = "hint err";
    renderAiReady(true);
  } finally {
    aiTestBtn.disabled = false;
  }
});

onboardingBtn.addEventListener("click", () => {
  void invoke("open_onboarding").catch(() => {});
});

saveBtn.addEventListener("click", async () => {
  saveBtn.disabled = true;
  try {
    // Normalise numbers / paths before persisting.
    config.history_dir = (config.history_dir || "").trim();
    config.history_retention_days = clampInt(config.history_retention_days, 1, 3650, 30);
    config.history_max_entries = clampInt(config.history_max_entries, 10, 100000, 1000);
    config.icon_size = clampInt(config.icon_size, 12, 30, 19);
    config.font_size = clampInt(config.font_size, 10, 20, 13);
    config.bar_padding = clampInt(config.bar_padding, 0, 16, 6);
    config.enabled_actions = order.filter((id) => enabledSet().has(id));
    config.excluded_apps = parseExcludedApps(excludedApps.value);
    config.translate_popup = translatePopup.checked;
    config.translate_target = TRANSLATE_TARGETS.includes(translateTarget.value)
      ? translateTarget.value
      : "auto";
    config.translate_provider = (TRANSLATE_PROVIDERS as readonly string[]).includes(translateProvider.value)
      ? translateProvider.value
      : "auto";
    config.translate_api_url = translateApiUrl.value.trim();
    const newKey = translateApiKey.value.trim();
    if (newKey) {
      hasTranslateKey = await invoke<boolean>("set_translate_key", { key: newKey });
      translateApiKey.value = "";
    }
    // AI 动作
    config.ai_provider = aiProviderId();
    config.ai_base_url = aiBaseUrl.value.trim() || DEFAULT_AI_BASE_URL;
    config.ai_model = aiModel.value.trim() || DEFAULT_AI_MODEL;
    config.ai_cli_command = aiCliCommand.value.trim();
    config.ai_acp_command = aiAcpCommand.value.trim();
    if (!Array.isArray(config.ai_presets)) config.ai_presets = structuredClone(DEFAULT_AI_PRESETS);
    for (const p of config.ai_presets) {
      p.name = (p.name || "").trim();
      p.prompt = (p.prompt || "").trim();
    }
    const blankPreset = config.ai_presets.find((p) => !p.name || !p.prompt);
    if (blankPreset) {
      setStatus(
        `${blankPreset.builtin ? "内置" : "自定义"} AI 动作「${blankPreset.name || "未命名"}」的名称与提示词不能为空`,
        "dirty",
      );
      switchTab("ai");
      return;
    }
    const newAiKey = aiApiKey.value.trim();
    if (newAiKey) {
      hasAiKey = await invoke<boolean>("set_ai_key", { key: newAiKey });
      aiApiKey.value = "";
    }
    if (newAiKey || !aiSetupReady(config, hasAiKey)) {
      config.ai_verified_signature = "";
    }
    config.search_template = config.search_template.trim() || DEFAULT_SEARCH_TEMPLATE;
    config.translate_template = config.translate_template.trim() || DEFAULT_TRANSLATE_TEMPLATE;
    if (!config.search_template.includes(QUERY_PLACEHOLDER)) {
      config.search_template = DEFAULT_SEARCH_TEMPLATE;
    }
    if (!config.translate_template.includes(QUERY_PLACEHOLDER)) {
      config.translate_template = DEFAULT_TRANSLATE_TEMPLATE;
    }
    await invoke("save_config", { config });
    renderHistory();
    renderAppearance();
    renderGeneralExtras();
    renderTemplates();
    void refreshTranslateKey();
    void refreshAiKey();
    void refreshHistoryInfo();
    setStatus("已保存", "saved");
    window.setTimeout(() => {
      if (statusEl.textContent === "已保存") setStatus("");
    }, 2500);
    if (config.auto_check_update && updatePhase === "idle") {
      void checkForUpdate(false);
    }
  } catch (err) {
    console.error(err);
    setStatus(`保存失败：${String(err)}`, "dirty");
  } finally {
    saveBtn.disabled = false;
  }
});


// --- updates --------------------------------------------------------------

interface UpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  notes: string;
  html_url: string;
  asset_name: string;
  asset_url: string;
  asset_size: number;
}

const SITE_URL = "https://zyhcs.github.io/popdock/";

type UpdatePhase =
  | "idle"
  | "checking"
  | "uptodate"
  | "available"
  | "downloading"
  | "downloaded"
  | "installing"
  | "error";

let updateInfo: UpdateInfo | null = null;
let updatePhase: UpdatePhase = "idle";
let downloadedPath = "";

function fmtBytes(n: number): string {
  if (n >= 1048576) return `${(n / 1048576).toFixed(2)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} B`;
}

function setUpdateStatus(text: string, kind: "" | "ok" | "err" = "") {
  updateStatus.textContent = text;
  updateStatus.className = "hint" + (kind ? " " + kind : "");
}

function setUpdateMsg(text: string, kind: "" | "ok" | "err" = "") {
  updateMsg.textContent = text;
  updateMsg.className = "update-msg" + (kind ? " " + kind : "");
}

function hideUpdatePanel() {
  updatePanel.hidden = true;
  progressWrap.hidden = true;
}

function showUpdatePanel() {
  updatePanel.hidden = false;
}

function setUpdateButtons(opts: {
  download?: boolean;
  install?: boolean;
  cancel?: boolean;
  notes?: boolean;
  site?: boolean;
}) {
  downloadBtn.hidden = !opts.download;
  installBtn.hidden = !opts.install;
  cancelBtn.hidden = !opts.cancel;
  notesBtn.hidden = !opts.notes;
  siteBtn.hidden = !opts.site;
}

function renderUpdateAvailable(info: UpdateInfo) {
  updateInfo = info;
  updatePhase = "available";
  updateDot.hidden = false;
  downloadedPath = "";
  progressWrap.hidden = true;
  showUpdatePanel();
  if (info.asset_url) {
    setUpdateStatus(`发现新版本 v${info.latest_version}`, "ok");
    setUpdateMsg(
      `新版本 v${info.latest_version} 已发布${info.asset_size ? `，安装包 ${fmtBytes(info.asset_size)}` : ""}。` +
        `下载完成后可直接在应用内安装到当前目录，并自动重启。`,
    );
    downloadBtn.textContent = "立即下载";
    setUpdateButtons({ download: true, notes: true, site: true });
  } else {
    setUpdateStatus(`发现新版本 v${info.latest_version}`, "ok");
    setUpdateMsg("该版本没有可自动下载的安装包，请前往官网手动下载。", "err");
    setUpdateButtons({ notes: true, site: true });
  }
}

async function checkForUpdate(manual: boolean) {
  if (
    updatePhase === "checking" ||
    updatePhase === "downloading" ||
    updatePhase === "installing"
  ) {
    return;
  }
  updatePhase = "checking";
  checkBtn.disabled = true;
  setUpdateStatus(manual ? "正在检查更新…" : "正在后台检查更新…");
  hideUpdatePanel();
  try {
    const info = await invoke<UpdateInfo>("check_update");
    updateInfo = info;
    if (info.has_update) {
      renderUpdateAvailable(info);
    } else {
      updatePhase = "uptodate";
      updateDot.hidden = true;
      setUpdateStatus(`已是最新版本（v${info.current_version}）`, "ok");
      hideUpdatePanel();
    }
  } catch (err) {
    updatePhase = "error";
    setUpdateStatus("检查更新失败", "err");
    showUpdatePanel();
    setUpdateMsg(`无法连接更新服务器：${String(err)}。请检查网络，或前往官网手动下载最新版本。`, "err");
    setUpdateButtons({ site: true });
  } finally {
    checkBtn.disabled = false;
  }
}

async function startDownload() {
  const info = updateInfo;
  if (!info || !info.asset_url) return;
  updatePhase = "downloading";
  downloadedPath = "";
  showUpdatePanel();
  progressWrap.hidden = false;
  updateBar.classList.remove("indeterminate");
  updateBar.style.width = "0%";
  setUpdateMsg(`正在下载 v${info.latest_version}…`);
  setUpdateStatus(`正在下载 v${info.latest_version}…`);
  setUpdateButtons({ cancel: true });
  try {
    const path = await invoke<string>("download_update", {
      url: info.asset_url,
      fileName: info.asset_name,
    });
    downloadedPath = path;
    updatePhase = "downloaded";
    progressWrap.hidden = true;
    setUpdateStatus(`新版本 v${info.latest_version} 已下载`, "ok");
    setUpdateMsg(
      "安装包已下载完成。点击「立即安装并重启」，将在原安装目录覆盖安装新版本并自动重启 PopDock。",
      "ok",
    );
    setUpdateButtons({ install: true, site: true });
  } catch (err) {
    const msg = String(err);
    progressWrap.hidden = true;
    updateBar.classList.remove("indeterminate");
    if (msg.includes("已取消")) {
      updatePhase = "available";
      setUpdateStatus(`已取消下载 v${info.latest_version}`);
      setUpdateMsg("已取消下载。可以重新下载，或前往官网手动下载安装包。");
      downloadBtn.textContent = "重新下载";
      setUpdateButtons({ download: true, notes: true, site: true });
    } else {
      updatePhase = "error";
      setUpdateStatus("下载失败", "err");
      const detail = msg.startsWith("下载") ? msg : `下载失败：${msg}`;
      setUpdateMsg(
        `${detail}。可能是网络不稳定或无法访问 GitHub，请重试，或点击「前往官网下载」手动安装。`,
        "err",
      );
      downloadBtn.textContent = "重试下载";
      setUpdateButtons({ download: true, notes: true, site: true });
    }
  }
}

async function installUpdate() {
  if (!downloadedPath) return;
  updatePhase = "installing";
  checkBtn.disabled = true;
  setUpdateButtons({});
  showUpdatePanel();
  setUpdateStatus("正在安装更新…");
  setUpdateMsg("正在启动安装程序，PopDock 会自动退出，安装完成后重新启动。");
  try {
    await invoke("install_update", { path: downloadedPath });
  } catch (err) {
    updatePhase = "error";
    checkBtn.disabled = false;
    setUpdateStatus("安装失败", "err");
    setUpdateMsg(
      `无法启动安装程序：${String(err)}。请前往官网下载安装包手动安装。`,
      "err",
    );
    setUpdateButtons({ site: true });
  }
}

function openSite() {
  void invoke("open_url", { url: SITE_URL }).catch(() => {});
}

function openReleaseNotes() {
  if (!updateInfo?.html_url) return;
  void invoke("open_url", { url: updateInfo.html_url }).catch(() => {});
}

autoUpdate.addEventListener("change", () => {
  config.auto_check_update = autoUpdate.checked;
  markDirty();
});

checkBtn.addEventListener("click", () => {
  void checkForUpdate(true);
});

downloadBtn.addEventListener("click", () => {
  void startDownload();
});

installBtn.addEventListener("click", () => {
  void installUpdate();
});

cancelBtn.addEventListener("click", () => {
  void invoke("cancel_update").catch(() => {});
});

notesBtn.addEventListener("click", openReleaseNotes);
siteBtn.addEventListener("click", openSite);

void listen<{ downloaded: number; total: number }>("update-progress", (e) => {
  if (updatePhase !== "downloading") return;
  const { downloaded, total } = e.payload;
  const pct = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
  if (total > 0) {
    updateBar.classList.remove("indeterminate");
    updateBar.style.width = `${pct}%`;
  } else {
    updateBar.classList.add("indeterminate");
  }
  const detail =
    total > 0
      ? `${pct}% · ${fmtBytes(downloaded)} / ${fmtBytes(total)}`
      : fmtBytes(downloaded);
  const latest = updateInfo?.latest_version ?? "";
  setUpdateMsg(`正在下载 v${latest} … ${detail}`);
  setUpdateStatus(`正在下载更新 ${detail}`);
});

void listen<UpdateInfo>("update-available", (e) => {
  if (updatePhase === "idle" || updatePhase === "uptodate") {
    renderUpdateAvailable(e.payload);
  }
});

void listen<string>("open-tab", (e) => {
  const tab = e.payload;
  if (!isTabId(tab)) return;
  switchTab(tab);
  if (tab === "update") void checkForUpdate(true);
});

async function initUpdate() {
  try {
    const v = await invoke<string>("get_app_version");
    verEl.textContent = `v${v}`;
  } catch {
    // keep the static version label
  }
  const cached = await invoke<UpdateInfo | null>("get_update_status").catch(() => null);
  if (cached) {
    updateInfo = cached;
    if (cached.has_update) {
      renderUpdateAvailable(cached);
      // The tray hint says clicking opens the update; land on that tab.
      switchTab("update", { persist: false });
    } else {
      updatePhase = "uptodate";
      setUpdateStatus(`已是最新版本（v${cached.current_version}）`, "ok");
    }
  } else if (config.auto_check_update) {
    void checkForUpdate(false);
  }
}

// --- appearance: sizes, colours, animations & presets ---------------------

interface Preset {
  id: string;
  name: string;
  desc: string;
  dot: string;
  icon_size: number;
  font_size: number;
  bar_padding: number;
  accent_color: string;
  bar_animation: string;
  hover_animation: string;
  tooltip_animation: string;
}

const PRESETS: Preset[] = [
  {
    id: "classic",
    name: "经典默认",
    desc: "标准尺寸 · 主题靛蓝 · 弹出高亮",
    dot: "#5b63f0",
    icon_size: 19,
    font_size: 13,
    bar_padding: 6,
    accent_color: "",
    bar_animation: "pop",
    hover_animation: "highlight",
    tooltip_animation: "pop",
  },
  {
    id: "compact",
    name: "紧凑小巧",
    desc: "小图标 · 窄边距 · 快速淡入",
    dot: "#0ea5e9",
    icon_size: 15,
    font_size: 11,
    bar_padding: 3,
    accent_color: "#0ea5e9",
    bar_animation: "fade",
    hover_animation: "highlight",
    tooltip_animation: "fade",
  },
  {
    id: "large",
    name: "大图标",
    desc: "大尺寸 · 暖橙强调 · 回弹上浮",
    dot: "#f59e0b",
    icon_size: 25,
    font_size: 16,
    bar_padding: 9,
    accent_color: "#f59e0b",
    bar_animation: "bounce",
    hover_animation: "lift",
    tooltip_animation: "slide",
  },
  {
    id: "neon",
    name: "霓虹光晕",
    desc: "紫青霓虹 · 光晕悬停 · 缩放",
    dot: "#a855f7",
    icon_size: 20,
    font_size: 14,
    bar_padding: 7,
    accent_color: "#a855f7",
    bar_animation: "zoom",
    hover_animation: "glow",
    tooltip_animation: "pop",
  },
  {
    id: "minimal",
    name: "极简静默",
    desc: "无动画 · 石墨灰 · 安静克制",
    dot: "#64748b",
    icon_size: 18,
    font_size: 13,
    bar_padding: 5,
    accent_color: "#64748b",
    bar_animation: "none",
    hover_animation: "none",
    tooltip_animation: "none",
  },
  {
    id: "vivid",
    name: "活力青绿",
    desc: "青绿强调 · 上滑出现 · 放大悬停",
    dot: "#10b981",
    icon_size: 21,
    font_size: 14,
    bar_padding: 7,
    accent_color: "#10b981",
    bar_animation: "slide",
    hover_animation: "scale",
    tooltip_animation: "slide",
  },
];

const SWATCHES = [
  "",
  "#5b63f0",
  "#0ea5e9",
  "#10b981",
  "#f59e0b",
  "#ef4444",
  "#ec4899",
  "#a855f7",
  "#64748b",
];

const BAR_ANIMS = ["pop", "fade", "slide", "zoom", "bounce", "none"];
const HOVER_ANIMS = ["highlight", "lift", "glow", "scale", "none"];
const TIP_ANIMS = ["pop", "fade", "slide", "none"];

const previewEl = $<HTMLDivElement>("preview");
const pBar = $<HTMLDivElement>("p-bar");
const presetGrid = $<HTMLDivElement>("preset-grid");
const previewPlay = $<HTMLButtonElement>("preview-play");
const previewAuto = $<HTMLInputElement>("preview-auto");
const iconInput = $<HTMLInputElement>("icon-size");
const iconVal = $<HTMLSpanElement>("icon-size-val");
const fontInput = $<HTMLInputElement>("font-size");
const fontVal = $<HTMLSpanElement>("font-size-val");
const padInput = $<HTMLInputElement>("bar-padding");
const padVal = $<HTMLSpanElement>("bar-padding-val");
const accentInput = $<HTMLInputElement>("accent-color");
const accentHex = $<HTMLSpanElement>("accent-hex");
const swatchesEl = $<HTMLDivElement>("swatches");
const barAnimSeg = $<HTMLDivElement>("bar-anim-seg");
const hoverAnimSeg = $<HTMLDivElement>("hover-anim-seg");
const tipAnimSeg = $<HTMLDivElement>("tip-anim-seg");

function clampInt(v: number, min: number, max: number, fallback: number): number {
  const n = Number.isFinite(v) ? Math.round(v) : fallback;
  return Math.min(max, Math.max(min, n));
}

function validHex(color: string): string {
  const c = (color || "").trim();
  return /^#[0-9a-fA-F]{6}$/.test(c) ? c.toLowerCase() : "";
}

function resolvedPreviewTheme(): "dark" | "light" {
  if (config.theme === "dark" || config.theme === "light") return config.theme;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function currentAccent(theme: "dark" | "light"): string {
  return validHex(config.accent_color) || (theme === "dark" ? "#8b93ff" : "#5b63f0");
}

function presetMatches(p: Preset): boolean {
  return (
    clampInt(config.icon_size, 12, 30, 19) === p.icon_size &&
    clampInt(config.font_size, 10, 20, 13) === p.font_size &&
    clampInt(config.bar_padding, 0, 16, 6) === p.bar_padding &&
    validHex(config.accent_color) === validHex(p.accent_color) &&
    (config.bar_animation || "pop") === p.bar_animation &&
    (config.hover_animation || "highlight") === p.hover_animation &&
    (config.tooltip_animation || "pop") === p.tooltip_animation
  );
}

function buildPresets() {
  presetGrid.innerHTML = "";
  for (const p of PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "preset";
    btn.dataset.id = p.id;

    const head = document.createElement("div");
    head.className = "preset-head";
    const dot = document.createElement("span");
    dot.className = "preset-dot";
    dot.style.background = p.accent_color || "linear-gradient(135deg, #6366f1, #a855f7)";
    const name = document.createElement("span");
    name.textContent = p.name;
    head.append(dot, name);

    const desc = document.createElement("div");
    desc.className = "preset-desc";
    desc.textContent = p.desc;

    const meta = document.createElement("div");
    meta.className = "preset-meta";
    meta.textContent = `图标 ${p.icon_size}px · 字号 ${p.font_size}px · 边距 ${p.bar_padding}px`;

    btn.append(head, desc, meta);
    btn.addEventListener("click", () => applyPreset(p));
    presetGrid.appendChild(btn);
  }
}

function buildSwatches() {
  swatchesEl.innerHTML = "";
  for (const color of SWATCHES) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "swatch" + (color ? "" : " default");
    b.dataset.color = color;
    b.title = color ? color : "跟随主题默认";
    b.setAttribute("aria-label", color ? `强调色 ${color}` : "跟随主题默认");
    if (color) b.style.background = color;
    b.addEventListener("click", () => {
      config.accent_color = color;
      renderAppearance();
      markDirty();
    });
    swatchesEl.appendChild(b);
  }
}

const pActs = () => Array.from(pBar.querySelectorAll<HTMLElement>(".p-act"));
const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
let demoToken = 0;
let demoWanted = !reduceMotion;
let demoPaused = false;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function clearDemoHover() {
  for (const a of pActs()) a.classList.remove("demo-hover");
}

function replayBarAnim() {
  pBar.classList.remove("anim");
  void pBar.offsetWidth;
  pBar.classList.add("anim");
}

/** One demo cycle: bar appear animation, then hover each action in turn. */
async function demoSequence(loop: boolean) {
  const token = ++demoToken;
  clearDemoHover();
  while (token === demoToken) {
    if (document.hidden || demoPaused) {
      await sleep(200);
      continue;
    }
    replayBarAnim();
    await sleep(430);
    if (token !== demoToken) return;
    const acts = pActs();
    for (const act of acts) {
      if (token !== demoToken) return;
      if (document.hidden || demoPaused) break;
      clearDemoHover();
      act.classList.add("demo-hover");
      await sleep(920);
    }
    clearDemoHover();
    if (!loop) return;
    await sleep(620);
  }
}

/** Restart the preview: loops when auto demo is on, otherwise plays once. */
function playPreview() {
  if (demoWanted) {
    void demoSequence(true);
  } else {
    void demoSequence(false);
  }
}

function stopPreview() {
  demoToken++;
  clearDemoHover();
}

function applyPreset(p: Preset) {
  config.icon_size = p.icon_size;
  config.font_size = p.font_size;
  config.bar_padding = p.bar_padding;
  config.accent_color = p.accent_color;
  config.bar_animation = p.bar_animation;
  config.hover_animation = p.hover_animation;
  config.tooltip_animation = p.tooltip_animation;
  renderAppearance();
  playPreview();
  markDirty();
  setStatus(`已套用「${p.name}」预设，记得点击保存`, "dirty");
}

function setSeg(seg: HTMLDivElement, value: string) {
  for (const btn of seg.querySelectorAll<HTMLButtonElement>("button[data-value]")) {
    const on = btn.dataset.value === value;
    btn.classList.toggle("active", on);
    btn.setAttribute("aria-checked", String(on));
  }
}

function renderAppearance() {
  const icon = clampInt(config.icon_size, 12, 30, 19);
  const font = clampInt(config.font_size, 10, 20, 13);
  const pad = clampInt(config.bar_padding, 0, 16, 6);
  const barAnim = BAR_ANIMS.includes(config.bar_animation) ? config.bar_animation : "pop";
  const hoverAnim = HOVER_ANIMS.includes(config.hover_animation)
    ? config.hover_animation
    : "highlight";
  const tipAnim = TIP_ANIMS.includes(config.tooltip_animation) ? config.tooltip_animation : "pop";

  iconInput.value = String(icon);
  iconVal.textContent = `${icon} px`;
  fontInput.value = String(font);
  fontVal.textContent = `${font} px`;
  padInput.value = String(pad);
  padVal.textContent = `${pad} px`;

  const theme = resolvedPreviewTheme();
  const accent = currentAccent(theme);
  previewEl.dataset.theme = theme;
  previewEl.dataset.anim = barAnim;
  previewEl.dataset.hover = hoverAnim;
  previewEl.dataset.tipAnim = tipAnim;
  previewEl.dataset.tipPos = config.tooltip_position === "below" ? "below" : "above";
  previewEl.style.setProperty("--p-icon", `${icon}px`);
  previewEl.style.setProperty("--p-font", `${font}px`);
  previewEl.style.setProperty("--p-pad", `${pad}px`);
  previewEl.style.setProperty("--p-accent", accent);
  previewEl.style.setProperty("--p-hover", "color-mix(in srgb, var(--p-accent) 24%, transparent)");

  const custom = validHex(config.accent_color);
  accentInput.value = accent;
  accentHex.textContent = custom ? custom.toUpperCase() : "默认";
  for (const sw of swatchesEl.querySelectorAll<HTMLButtonElement>(".swatch")) {
    sw.classList.toggle("active", (sw.dataset.color || "") === custom);
  }
  for (const p of PRESETS) {
    const btn = presetGrid.querySelector<HTMLButtonElement>(`.preset[data-id="${p.id}"]`);
    btn?.classList.toggle("active", presetMatches(p));
  }

  setSeg(barAnimSeg, barAnim);
  setSeg(hoverAnimSeg, hoverAnim);
  setSeg(tipAnimSeg, tipAnim);
}

iconInput.addEventListener("input", () => {
  config.icon_size = clampInt(Number(iconInput.value), 12, 30, 19);
  renderAppearance();
  markDirty();
});

fontInput.addEventListener("input", () => {
  config.font_size = clampInt(Number(fontInput.value), 10, 20, 13);
  renderAppearance();
  markDirty();
});

padInput.addEventListener("input", () => {
  config.bar_padding = clampInt(Number(padInput.value), 0, 16, 6);
  renderAppearance();
  markDirty();
});

accentInput.addEventListener("input", () => {
  config.accent_color = accentInput.value;
  renderAppearance();
  markDirty();
});

barAnimSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.bar_animation = btn.dataset.value || "pop";
  renderAppearance();
  playPreview();
  markDirty();
});

hoverAnimSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.hover_animation = btn.dataset.value || "highlight";
  renderAppearance();
  playPreview();
  markDirty();
});

tipAnimSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.tooltip_animation = btn.dataset.value || "pop";
  renderAppearance();
  playPreview();
  markDirty();
});

previewPlay.addEventListener("click", playPreview);

previewAuto.addEventListener("change", () => {
  demoWanted = previewAuto.checked;
  if (demoWanted) {
    playPreview();
  } else {
    stopPreview();
  }
});

previewEl.addEventListener("pointerenter", () => {
  demoPaused = true;
  stopPreview();
});

previewEl.addEventListener("pointerleave", () => {
  demoPaused = false;
  if (demoWanted) playPreview();
});

document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    stopPreview();
  } else if (demoWanted) {
    playPreview();
  }
});

window
  .matchMedia("(prefers-color-scheme: dark)")
  .addEventListener("change", () => {
    if (config.theme === "auto") renderAppearance();
  });

// --- history settings -----------------------------------------------------

const historyEnabled = $<HTMLInputElement>("history-enabled");
const historyDays = $<HTMLInputElement>("history-days");
const historyMax = $<HTMLInputElement>("history-max");
const historyDirInput = $<HTMLInputElement>("history-dir");
const historyDirHint = $<HTMLDivElement>("history-dir-hint");
const historyCount = $<HTMLSpanElement>("history-count");
const historyStatus = $<HTMLDivElement>("history-status");
const historyBrowse = $<HTMLButtonElement>("history-browse");
const historyResetDir = $<HTMLButtonElement>("history-reset-dir");
const historyOpenDir = $<HTMLButtonElement>("history-open-dir");
const historyView = $<HTMLButtonElement>("history-view");
const historyClear = $<HTMLButtonElement>("history-clear");

let defaultHistoryDir = "";
let effectiveHistoryDir = "";
let historyClearArmed = false;
let historyClearTimer: number | undefined;

function setHistoryStatus(text: string, kind: "" | "ok" | "err" = "") {
  historyStatus.textContent = text;
  historyStatus.className = "hint" + (kind ? " " + kind : "");
}

function updateHistoryDirHint() {
  const custom = (historyDirInput.value || "").trim();
  if (custom) {
    historyDirHint.textContent = `自定义：${custom}`;
  } else {
    historyDirHint.textContent = defaultHistoryDir
      ? `默认：${defaultHistoryDir}`
      : "默认：安装目录下的 history 文件夹";
  }
  historyDirHint.title = custom || defaultHistoryDir;
}

function renderHistory() {
  historyEnabled.checked = config.history_enabled;
  historyDays.value = String(config.history_retention_days);
  historyMax.value = String(config.history_max_entries);
  historyDirInput.value = config.history_dir || "";
  updateHistoryDirHint();
  const disabled = !config.history_enabled;
  for (const el of [historyDays, historyMax, historyDirInput, historyBrowse, historyResetDir]) {
    el.disabled = disabled;
  }
}

async function refreshHistoryCount() {
  try {
    const list = await invoke<unknown[]>("history_list");
    historyCount.textContent = `${list.length} 条`;
  } catch {
    // keep the previous count
  }
}

async function refreshHistoryInfo() {
  try {
    defaultHistoryDir = await invoke<string>("history_default_dir");
  } catch {
    defaultHistoryDir = "";
  }
  try {
    effectiveHistoryDir = await invoke<string>("history_dir");
  } catch {
    effectiveHistoryDir = "";
  }
  updateHistoryDirHint();
  void refreshHistoryCount();
}

function disarmHistoryClear() {
  historyClearArmed = false;
  window.clearTimeout(historyClearTimer);
  historyClear.classList.remove("armed");
  historyClear.textContent = "清空历史记录";
}

historyEnabled.addEventListener("change", () => {
  config.history_enabled = historyEnabled.checked;
  renderHistory();
  markDirty();
});

historyDays.addEventListener("input", () => {
  const n = Number(historyDays.value);
  if (!Number.isFinite(n) || historyDays.value === "") return;
  config.history_retention_days = clampInt(n, 1, 3650, 30);
  markDirty();
});

historyDays.addEventListener("blur", () => {
  config.history_retention_days = clampInt(
    Number(historyDays.value),
    1,
    3650,
    30,
  );
  historyDays.value = String(config.history_retention_days);
});

historyMax.addEventListener("input", () => {
  const n = Number(historyMax.value);
  if (!Number.isFinite(n) || historyMax.value === "") return;
  config.history_max_entries = clampInt(n, 10, 100000, 1000);
  markDirty();
});

historyMax.addEventListener("blur", () => {
  config.history_max_entries = clampInt(Number(historyMax.value), 10, 100000, 1000);
  historyMax.value = String(config.history_max_entries);
});

historyDirInput.addEventListener("input", () => {
  config.history_dir = historyDirInput.value;
  updateHistoryDirHint();
  markDirty();
});

historyBrowse.addEventListener("click", async () => {
  historyBrowse.disabled = true;
  try {
    const initial = (config.history_dir || "").trim() || effectiveHistoryDir || defaultHistoryDir;
    const picked = await invoke<string | null>("pick_folder", {
      initial: initial || null,
    });
    if (picked) {
      config.history_dir = picked;
      historyDirInput.value = picked;
      updateHistoryDirHint();
      markDirty();
      setHistoryStatus("已选择新的存储目录，点击「保存设置」后生效", "");
    }
  } catch (err) {
    setHistoryStatus(`无法打开目录选择器：${String(err)}`, "err");
  } finally {
    historyBrowse.disabled = !config.history_enabled;
  }
});

historyResetDir.addEventListener("click", () => {
  config.history_dir = "";
  historyDirInput.value = "";
  updateHistoryDirHint();
  markDirty();
  setHistoryStatus("已恢复默认存储目录，点击「保存设置」后生效", "");
});

historyOpenDir.addEventListener("click", () => {
  void invoke("history_open_dir").catch((err) =>
    setHistoryStatus(`无法打开目录：${String(err)}`, "err"),
  );
});

historyView.addEventListener("click", () => {
  void invoke("show_history").catch((err) =>
    setHistoryStatus(`无法打开历史面板：${String(err)}`, "err"),
  );
});

historyClear.addEventListener("click", () => {
  if (!historyClearArmed) {
    historyClearArmed = true;
    historyClear.classList.add("armed");
    historyClear.textContent = "再次点击确认清空";
    window.clearTimeout(historyClearTimer);
    historyClearTimer = window.setTimeout(disarmHistoryClear, 3500);
    return;
  }
  disarmHistoryClear();
  void invoke("history_clear")
    .then(() => {
      void refreshHistoryCount();
      setHistoryStatus("已清空全部历史记录", "ok");
    })
    .catch((err) => setHistoryStatus(`清空失败：${String(err)}`, "err"));
});

historyClear.addEventListener("blur", () => {
  if (historyClearArmed) disarmHistoryClear();
});

// --- init -----------------------------------------------------------------


async function init() {
  try {
    const loaded = await invoke<Config>("get_config");
    config = { ...structuredClone(DEFAULT_CONFIG), ...loaded };
  } catch {
    config = structuredClone(DEFAULT_CONFIG);
  }
  order = normalizeOrder(config);
  autoUpdate.checked = config.auto_check_update;
  previewAuto.checked = demoWanted;
  const queryTab = new URLSearchParams(location.search).get("tab");
  const bootTab: TabId = isTabId(queryTab)
    ? queryTab
    : (readSavedTab() ?? "appearance");
  switchTab(bootTab, { persist: false });
  buildPresets();
  buildSwatches();
  renderAll();
  setStatus("");
  void refreshTranslateKey();
  void refreshAiKey();
  void ensureAiDetected();
  void refreshHistoryInfo();
  void invoke("debug_log", { msg: "settings page loaded" }).catch(() => {});
  void initUpdate();
  if (bootTab === "update") {
    // Opened from the tray "检查更新…" entry: run a fresh check right away.
    window.setTimeout(() => void checkForUpdate(true), 60);
  }
}

void init();

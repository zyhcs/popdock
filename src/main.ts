import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";
import {
  clampText,
  getAction,
  openWebTranslate,
  recordHistory,
  type ActionDef,
} from "./actions";
import { aiSetupReady } from "./aiSetup";
import { DEFAULT_CONFIG, type Config } from "./types";

const wrap = document.getElementById("wrap") as HTMLDivElement;
const bar = document.getElementById("bar") as HTMLDivElement;

/** Report diagnostics to the Rust log (%TEMP%\popdock.log). */
function dlog(msg: string) {
  try {
    void Promise.resolve(invoke("debug_log", { msg })).catch(() => {});
  } catch (e) {
    console.error("dlog failed", e);
  }
}
window.addEventListener("error", (e) =>
  dlog(`window error: ${e.message} @${e.filename}:${e.lineno}`),
);
window.addEventListener("unhandledrejection", (e) =>
  dlog(`unhandled rejection: ${String(e.reason)}`),
);
dlog("bar page loaded");

let config: Config = DEFAULT_CONFIG;
let aiHasKey = false;
let currentText = "";
let hideTimer: number | undefined;

/** Buttons currently rendered, in visual order (for ← → / Enter keyboard nav). */
let rendered: { btn: HTMLButtonElement; def: ActionDef }[] = [];
let kbMode = false;
let kbIndex = 0;

function updateKbHighlight() {
  rendered.forEach(({ btn }, i) => {
    btn.classList.toggle("kb", kbMode && i === kbIndex);
  });
}

/** Leave keyboard-navigation mode and notify Rust to release the keyboard hook. */
function kbOff(notifyRust = true) {
  if (!kbMode) return;
  kbMode = false;
  kbIndex = 0;
  updateKbHighlight();
  if (notifyRust) {
    void Promise.resolve(invoke("kb_nav_off")).catch(() => {});
  }
}

function handleNav(vk: number) {
  if (!kbMode || rendered.length === 0) return;
  const n = rendered.length;
  if (vk === 0x25 || vk === 0x26) {
    kbIndex = (kbIndex - 1 + n) % n;
    updateKbHighlight();
  } else if (vk === 0x27 || vk === 0x28) {
    kbIndex = (kbIndex + 1) % n;
    updateKbHighlight();
  } else if (vk === 0x0d) {
    const item = rendered[kbIndex];
    if (item && !item.btn.classList.contains("busy")) {
      kbOff();
      void onAction(item.def, item.btn);
    }
  } else if (vk === 0x1b) {
    kbOff();
    void invoke("hide_bar");
  }
}

function resolveTheme(mode: Config["theme"]): "dark" | "light" {
  if (mode === "dark" || mode === "light") return mode;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function applyTheme() {
  document.documentElement.dataset.theme = resolveTheme(config.theme);
}

function clampNum(v: number, min: number, max: number, fallback: number): number {
  const n = Number.isFinite(v) ? v : fallback;
  return Math.min(max, Math.max(min, n));
}

/** Layout, size, colour and animation switches driven by config. */
function applyAppearance() {
  const root = document.documentElement;
  root.dataset.tip = config.tooltip_position === "below" ? "below" : "above";
  root.dataset.barAnim = config.bar_animation || "pop";
  root.dataset.hover = config.hover_animation || "highlight";
  root.dataset.tipAnim = config.tooltip_animation || "pop";

  const icon = clampNum(config.icon_size ?? 19, 12, 30, 19);
  const font = clampNum(config.font_size ?? 13, 10, 20, 13);
  const pad = clampNum(config.bar_padding ?? 6, 0, 16, 6);
  root.style.setProperty("--icon-size", `${icon}px`);
  root.style.setProperty("--font-size", `${font}px`);
  root.style.setProperty("--bar-pad", `${pad}px`);

  const accent = (config.accent_color || "").trim();
  if (/^#[0-9a-fA-F]{6}$/.test(accent)) {
    root.style.setProperty("--accent", accent);
    root.style.setProperty("--hover", "color-mix(in srgb, var(--accent) 24%, transparent)");
  } else {
    root.style.removeProperty("--accent");
    root.style.removeProperty("--hover");
  }
}

async function refreshConfig(attempt = 0) {
  try {
    config = await invoke<Config>("get_config");
    aiHasKey = await invoke<boolean>("has_ai_key").catch(() => false);
    dlog(`config loaded: rev=${config.config_rev} actions=${config.enabled_actions.length}`);
  } catch (err) {
    // On a cold start the bar page can load before Rust finishes setup and
    // registers shared state — retry briefly before falling back.
    if (attempt < 12) {
      window.setTimeout(() => void refreshConfig(attempt + 1), 120);
      return;
    }
    dlog(`get_config failed: ${String(err)}`);
    config = DEFAULT_CONFIG;
  }
  applyTheme();
  applyAppearance();
}

/** Ask the Rust side to resize + position the window around the rendered bar. */
function reposition() {
  requestAnimationFrame(() => {
    const r = wrap.getBoundingClientRect();
    const b = bar.getBoundingClientRect();
    const width = Math.ceil(r.width);
    const height = Math.ceil(r.height);
    const barHeight = Math.ceil(b.height);
    dlog(`reposition: measured ${width}x${height} bar=${barHeight}`);
    void invoke("position_bar", { width, height, barHeight })
      .then(() => dlog("position_bar ok"))
      .catch((err) => dlog(`position_bar failed: ${String(err)}`));
  });
}

function renderBar(text: string) {
  window.clearTimeout(hideTimer);
  clearTranslation();
  bar.innerHTML = "";
  bar.classList.remove("info-mode");
  rendered = [];
  kbIndex = kbMode ? 0 : -1;

  const defs = config.enabled_actions
    .map((id) => getAction(id, config))
    .filter((a): a is ActionDef => !!a && (!a.match || a.match(text)));

  let lastGroup = "";
  for (const def of defs) {
    if (lastGroup && def.group !== lastGroup) {
      const sep = document.createElement("span");
      sep.className = "sep";
      bar.appendChild(sep);
    }
    lastGroup = def.group;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "act";
    btn.dataset.id = def.id;
    btn.setAttribute("aria-label", def.label);
    if (def.icon.svg) {
      btn.innerHTML = def.icon.svg;
    } else {
      const label = document.createElement("span");
      label.className = "txt";
      label.textContent = def.icon.text ?? "?";
      btn.appendChild(label);
    }
    // Custom tooltip (rendered inside our own window) instead of the ugly
    // native title tooltip. The window reserves space above the bar for it.
    const tip = document.createElement("span");
    tip.className = "tip";
    tip.setAttribute("role", "tooltip");
    tip.textContent = def.label;
    btn.appendChild(tip);
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      void onAction(def, btn);
    });
    bar.appendChild(btn);
    rendered.push({ btn, def });
  }

  if (defs.length === 0) {
    const empty = document.createElement("div");
    empty.className = "info";
    empty.textContent = "没有可用动作，请在托盘的「设置」中启用";
    bar.appendChild(empty);
  }

  updateKbHighlight();

  // restart pop-in animation
  bar.classList.remove("anim");
  void bar.offsetWidth;
  bar.classList.add("anim");

  reposition();
}

function showInfo(message: string, swatch?: string) {
  kbOff();
  clearTranslation();
  rendered = [];
  bar.innerHTML = "";
  const box = document.createElement("div");
  box.className = "info";
  if (swatch) {
    const chip = document.createElement("span");
    chip.className = "swatch";
    chip.style.background = swatch;
    box.appendChild(chip);
  } else {
    const dot = document.createElement("span");
    dot.className = "dot";
    box.appendChild(dot);
  }
  const span = document.createElement("span");
  span.textContent = message;
  box.appendChild(span);
  bar.appendChild(box);
  reposition();
  window.clearTimeout(hideTimer);
  hideTimer = window.setTimeout(() => {
    void invoke("hide_bar");
  }, 2800);
}

// --- in-place translation bubble ------------------------------------------------

interface TranslateResult {
  text: string;
  /** Display name of the detected source language ("" when unknown). */
  source: string;
  /** Display name of the target language. */
  target: string;
  target_lang: string;
  provider: string;
  provider_id: string;
}

const ICON = (inner: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${inner}</svg>`;

const TRANS_ICON = ICON(
  `<path d="M4 5h8M8 3v2M6 5c0 3.6 2.8 6.6 6 7.6M10.5 5c0 2.8-2.6 5.6-6.5 7"/><path d="M12.5 20l3.8-9 3.8 9M14 17h4.6"/>`,
);
const ICON_COPY = ICON(
  `<rect x="9" y="9" width="11" height="11" rx="2.5"/><path d="M5 15V6a2.5 2.5 0 0 1 2.5-2.5H16"/>`,
);
const ICON_REPLACE = ICON(
  `<path d="M4 7h12M13 4l3 3-3 3"/><path d="M20 17H8M11 14l-3 3 3 3"/>`,
);
const ICON_SPEAK = ICON(
  `<path d="M4 9.5v5h3.5L12 18V6L7.5 9.5H4Z"/><path d="M15.5 9.2a4 4 0 0 1 0 5.6"/><path d="M18 7a7 7 0 0 1 0 10"/>`,
);
const ICON_WEB = ICON(
  `<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.4 2.3 3.6 5.2 3.6 8.5s-1.2 6.2-3.6 8.5c-2.4-2.3-3.6-5.2-3.6-8.5S9.6 5.8 12 3.5Z"/>`,
);
const ICON_CHECK = ICON(`<path d="M5 12.5l4.4 4.4L19 7.2"/>`);

let transSeq = 0;
let transBox: HTMLDivElement | null = null;
/** Original selection the open bubble belongs to (for "网页翻译"). */
let transSourceText = "";

function translateButton(): HTMLButtonElement | null {
  return bar.querySelector<HTMLButtonElement>('.act[data-id="translate"]');
}

/** Brief feedback without changing the button width (growing labels would
 * reflow the footer while the window keeps its size and clip the note). */
function flashBtn(btn: HTMLButtonElement, kind: "ok" | "err", label?: string, ms = 1200) {
  if (btn.dataset.flashing === "1") return;
  const span = btn.querySelector("span");
  const icon = btn.querySelector("svg");
  if (!span) return;
  const origLabel = span.textContent || "";
  const origIcon = icon ? icon.outerHTML : "";
  btn.dataset.flashing = "1";
  if (label) span.textContent = label;
  if (kind === "ok" && icon) icon.outerHTML = ICON_CHECK;
  btn.classList.toggle("ok", kind === "ok");
  btn.classList.toggle("err", kind === "err");
  window.setTimeout(() => {
    if (btn.isConnected) {
      span.textContent = origLabel;
      const cur = btn.querySelector("svg");
      if (cur && origIcon) cur.outerHTML = origIcon;
      btn.classList.remove("ok", "err");
    }
    delete btn.dataset.flashing;
  }, ms);
}

/** Remove the translation bubble and invalidate any in-flight request. */
function clearTranslation() {
  transSeq++;
  if (transBox) {
    transBox.remove();
    transBox = null;
  }
  translateButton()?.classList.remove("active", "busy");
  transSourceText = "";
  clearAi();
}

function closeTranslation() {
  clearTranslation();
  reposition();
}

function startTranslation() {
  kbOff();
  clearTranslation();
  const seq = transSeq;
  const source = currentText;
  const text = clampText(source.trim(), config);
  if (!text) return;
  transSourceText = source;

  const box = document.createElement("div");
  box.className = "trans";
  box.setAttribute("role", "region");
  box.setAttribute("aria-label", "译文");
  box.innerHTML = `
    <div class="trans-head">
      <span class="trans-ico" aria-hidden="true">${TRANS_ICON}</span>
      <span class="trans-langs">翻译中…</span>
      <span class="trans-prov"></span>
      <button type="button" class="trans-x" aria-label="关闭译文">${ICON(
        `<path d="M6 6l12 12M18 6 6 18"/>`,
      )}</button>
    </div>
    <div class="trans-body loading">
      <span class="tdot"></span><span class="tdot"></span><span class="tdot"></span>
    </div>`;
  box.querySelector<HTMLButtonElement>(".trans-x")!.addEventListener("click", (e) => {
    e.stopPropagation();
    closeTranslation();
  });
  // Keep clicks inside the bubble from reaching the dismiss-on-outside-click handler.
  box.addEventListener("mousedown", (e) => e.stopPropagation());

  wrap.appendChild(box);
  transBox = box;
  translateButton()?.classList.add("active");
  reposition();

  void (async () => {
    try {
      const res = await invoke<TranslateResult>("translate_selection", { text });
      if (seq !== transSeq) return;
      paintTranslation(box, res);
    } catch (err) {
      if (seq !== transSeq) return;
      paintTranslationError(box, String(err));
    }
    translateButton()?.classList.remove("busy");
    if (seq === transSeq) reposition();
  })();
}

function paintTranslation(box: HTMLDivElement, res: TranslateResult) {
  const langs = box.querySelector<HTMLSpanElement>(".trans-langs")!;
  const prov = box.querySelector<HTMLSpanElement>(".trans-prov")!;
  langs.textContent = `${res.source || "自动检测"} → ${res.target}`;
  prov.textContent = res.provider;

  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("loading", "error");
  body.textContent = res.text;

  const foot = document.createElement("div");
  foot.className = "trans-foot";
  const actions = document.createElement("div");
  actions.className = "trans-actions";
  foot.appendChild(actions);
  const mk = (act: string, label: string, icon: string) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "trans-btn";
    b.dataset.act = act;
    b.innerHTML = `${icon}<span>${label}</span>`;
    actions.appendChild(b);
    return b;
  };
  /** Brief feedback without changing the button width (growing labels would
   * reflow the footer while the window keeps its size and clip the note). */
  const flash = (btn: HTMLButtonElement, kind: "ok" | "err", label?: string, ms?: number) =>
    flashBtn(btn, kind, label, ms);

  const copyBtn = mk("copy", "复制", ICON_COPY);
  const replaceBtn = mk("replace", "替换", ICON_REPLACE);
  const speakBtn = mk("speak", "朗读", ICON_SPEAK);
  const webBtn = mk("web", "网页翻译", ICON_WEB);

  const privacy = document.createElement("span");
  privacy.className = "trans-privacy";
  privacy.textContent = `仅本次发送到 ${res.provider} · 不保存`;
  foot.appendChild(privacy);
  box.appendChild(foot);

  copyBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("copy_text", { text: res.text })
      .then(() => flash(copyBtn, "ok"))
      .catch(() => flash(copyBtn, "err", "失败", 1800));
  });
  replaceBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("paste_text", { text: res.text })
      .then(() => window.setTimeout(() => void invoke("hide_bar"), 200))
      .catch(() => flash(replaceBtn, "err", "失败", 1800));
  });
  speakBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("speak", { text: res.text })
      .then(() => flash(speakBtn, "ok", undefined, 900))
      .catch(() => flash(speakBtn, "err", "失败", 1800));
  });
  webBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void openWebTranslate(transSourceText, config)
      .then(() => void invoke("hide_bar"))
      .catch(() => flash(webBtn, "err", "失败", 1800));
  });

  recordHistory("translate", transSourceText.trim());
}

function paintTranslationError(box: HTMLDivElement, message: string) {
  box.classList.add("failed");
  box.querySelector<HTMLSpanElement>(".trans-langs")!.textContent = "翻译失败";
  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("loading");
  body.classList.add("error");
  body.textContent = message;

  const foot = document.createElement("div");
  foot.className = "trans-foot";
  const actions = document.createElement("div");
  actions.className = "trans-actions";
  foot.appendChild(actions);
  const web = document.createElement("button");
  web.type = "button";
  web.className = "trans-btn";
  web.dataset.act = "web";
  web.innerHTML = `${ICON_WEB}<span>改用网页翻译</span>`;
  web.addEventListener("click", (e) => {
    e.stopPropagation();
    void openWebTranslate(transSourceText, config)
      .then(() => void invoke("hide_bar"))
      .catch(() => {});
  });
  actions.appendChild(web);
  const retry = document.createElement("button");
  retry.type = "button";
  retry.className = "trans-btn";
  retry.dataset.act = "retry";
  retry.innerHTML = `<span>重试</span>`;
  retry.addEventListener("click", (e) => {
    e.stopPropagation();
    startTranslation();
  });
  actions.appendChild(retry);
  box.appendChild(foot);
}

// --- AI action bubble (streaming result under the bar) ------------------------

interface AiResult {
  text: string;
  provider: string;
  provider_id: string;
  preset: string;
  preset_id: string;
  elapsed_ms: number;
}

const AI_ICON = ICON(
  `<path d="M12 3.5l1.8 4.6 4.7 1.9-4.7 1.9L12 16.5l-1.8-4.6L5.5 10l4.7-1.9L12 3.5Z"/><path d="M18.2 15.4l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8.8-2Z"/>`,
);
const ICON_RETRY = ICON(`<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 4.5v4h-4"/>`);
const ICON_SETTINGS = ICON(
  `<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>`,
);

let aiSeq = 0;
let aiBox: HTMLDivElement | null = null;
/** Original selection the AI bubble belongs to (sent as the prompt text). */
let aiSourceText = "";
let aiPresetId = "";
let aiRequestId = "";
let aiRunning = false;
let aiText = "";

function aiButton(): HTMLButtonElement | null {
  if (!aiPresetId) return null;
  return bar.querySelector<HTMLButtonElement>(`.act[data-id="${CSS.escape(aiPresetId)}"]`);
}

/** Close the AI bubble and stop any in-flight generation. */
function clearAi(cancelRequest = true) {
  if (aiRunning && cancelRequest && aiRequestId) {
    const id = aiRequestId;
    void Promise.resolve(invoke("ai_cancel", { requestId: id })).catch(() => {});
  }
  aiRunning = false;
  aiSeq++;
  if (aiBox) {
    aiBox.remove();
    aiBox = null;
  }
  aiButton()?.classList.remove("active", "busy");
  aiSourceText = "";
  aiPresetId = "";
  aiRequestId = "";
  aiText = "";
}

function closeAi() {
  clearAi();
  reposition();
}

function aiProviderLabel(cfg: Config): string {
  if (cfg.ai_provider === "cli") return "CLI";
  if (cfg.ai_provider === "acp") return "ACP";
  return (cfg.ai_model || "").trim() || "API";
}

function aiConsentText(cfg: Config): string {
  if (cfg.ai_provider === "cli") {
    return `此动作会在本机运行命令 ${cfg.ai_cli_command.trim() || "（未配置命令）"} 处理选中的文字。`;
  }
  if (cfg.ai_provider === "acp") {
    return `此动作会在本机启动 ACP Agent（${cfg.ai_acp_command.trim() || "（未配置命令）"}）处理选中的文字。`;
  }
  return `此动作会把选中的文字发送给 ${cfg.ai_base_url.trim() || "API 地址"}（模型 ${cfg.ai_model.trim() || "未填写"}）处理。`;
}

function mkAiBtn(act: string, label: string, icon?: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "trans-btn";
  b.dataset.act = act;
  b.innerHTML = `${icon ?? ""}<span>${label}</span>`;
  return b;
}

function startAi(presetId: string) {
  kbOff();
  clearTranslation();
  const preset = config.ai_presets.find((p) => p.id === presetId);
  if (!preset) return;
  const source = currentText;
  if (!source.trim()) return;
  aiSourceText = source;
  aiPresetId = presetId;

  const box = document.createElement("div");
  box.className = "trans ai";
  box.setAttribute("role", "region");
  box.setAttribute("aria-label", preset.name || "AI 动作");
  box.innerHTML = `
    <div class="trans-head">
      <span class="trans-ico" aria-hidden="true">${AI_ICON}</span>
      <span class="trans-langs"></span>
      <span class="trans-prov"></span>
      <button type="button" class="trans-x" aria-label="关闭">${ICON(
        `<path d="M6 6l12 12M18 6 6 18"/>`,
      )}</button>
    </div>
    <div class="trans-body loading">
      <span class="tdot"></span><span class="tdot"></span><span class="tdot"></span>
    </div>`;
  box.querySelector<HTMLSpanElement>(".trans-langs")!.textContent = preset.name || "AI";
  box.querySelector<HTMLSpanElement>(".trans-prov")!.textContent = aiProviderLabel(config);
  box.querySelector<HTMLButtonElement>(".trans-x")!.addEventListener("click", (e) => {
    e.stopPropagation();
    closeAi();
  });
  box.addEventListener("mousedown", (e) => e.stopPropagation());

  wrap.appendChild(box);
  aiBox = box;
  aiButton()?.classList.add("active");
  reposition();

  if (!aiSetupReady(config, aiHasKey)) {
    paintAiError(
      box,
      "AI 尚未在设置中测试通过：请打开「设置 → AI 动作」，配置接口 / 模型并点击「测试连接」，通过后再启用 AI 动作。",
    );
    aiButton()?.classList.remove("busy");
    reposition();
    return;
  }

  if (!config.ai_consent) {
    paintAiConsent(box, presetId);
    return;
  }
  requestAi(box, presetId);
}

function paintAiConsent(box: HTMLDivElement, presetId: string) {
  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("loading");
  body.classList.add("consent");
  body.textContent = `${aiConsentText(
    config,
  )}PopDock 不会保存你的文字与回复。确认后会记住此选择，可在「设置 → AI 动作」中查看。`;

  box.querySelector(".trans-foot")?.remove();
  const foot = document.createElement("div");
  foot.className = "trans-foot";
  const actions = document.createElement("div");
  actions.className = "trans-actions";
  foot.appendChild(actions);

  const go = mkAiBtn("continue", "继续");
  go.classList.add("primary");
  go.addEventListener("click", (e) => {
    e.stopPropagation();
    const next: Config = { ...config, ai_consent: true };
    config = next;
    void Promise.resolve(invoke("save_config", { config: next })).catch((err) =>
      dlog(`save ai_consent failed: ${String(err)}`),
    );
    requestAi(box, presetId);
  });
  const cancel = mkAiBtn("cancel", "取消");
  cancel.addEventListener("click", (e) => {
    e.stopPropagation();
    closeAi();
  });
  actions.appendChild(go);
  actions.appendChild(cancel);
  box.appendChild(foot);
  reposition();
}

function requestAi(box: HTMLDivElement, presetId: string) {
  const seq = ++aiSeq;
  const requestId = `ai-${Date.now()}-${seq}`;
  aiRunning = true;
  aiRequestId = requestId;
  aiPresetId = presetId;
  aiText = "";
  aiButton()?.classList.add("busy");

  box.classList.remove("failed");
  box.querySelector<HTMLSpanElement>(".trans-prov")!.textContent = aiProviderLabel(config);
  box.querySelector(".trans-ai-note")?.remove();
  box.querySelector(".trans-foot")?.remove();
  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("error", "consent", "stream");
  body.classList.add("loading");
  body.innerHTML = `<span class="tdot"></span><span class="tdot"></span><span class="tdot"></span>`;
  reposition();

  const text = clampText(aiSourceText.trim(), config);
  void (async () => {
    try {
      const res = await invoke<AiResult>("ai_run", { requestId, presetId, text });
      if (seq !== aiSeq) return;
      aiRunning = false;
      paintAiResult(box, res);
    } catch (err) {
      if (seq !== aiSeq) return;
      aiRunning = false;
      const msg = String(err);
      if (msg.includes("已停止生成")) {
        // Cancelled from outside (e.g. the bar was hidden or got a new
        // selection): drop the bubble silently, and do NOT reposition —
        // repositioning would re-show the bar window.
        clearAi(false);
        return;
      }
      paintAiError(box, msg);
    }
    aiButton()?.classList.remove("busy");
    if (seq === aiSeq) reposition();
  })();
}

void listen<{ request_id: string; delta: string }>("ai-delta", (e) => {
  if (!aiBox || !aiRunning || e.payload.request_id !== aiRequestId) return;
  const body = aiBox.querySelector<HTMLDivElement>(".trans-body");
  if (!body) return;
  if (body.classList.contains("loading")) {
    body.classList.remove("loading");
    body.classList.add("stream");
    body.textContent = "";
  }
  aiText += e.payload.delta;
  body.textContent = aiText;
  body.scrollTop = body.scrollHeight;
  reposition();
});

/** Detect when an AI reply is practically the same text as the selection. */
function aiLooksUnchanged(source: string, reply: string): boolean {
  const norm = (s: string) => s.replace(/\s+/g, "").toLowerCase();
  const a = norm(source);
  const b = norm(reply);
  if (!a || !b) return false;
  if (a === b) return true;
  if (a.length < 8 || b.length < 8) return false;
  const grams = (s: string) => {
    const m = new Map<string, number>();
    for (let i = 0; i < s.length - 1; i++) {
      const g = s.slice(i, i + 2);
      m.set(g, (m.get(g) ?? 0) + 1);
    }
    return m;
  };
  const x = grams(a);
  const y = grams(b);
  let shared = 0;
  for (const [g, n] of x) shared += Math.min(n, y.get(g) ?? 0);
  return (2 * shared) / (a.length - 1 + b.length - 1) >= 0.96;
}

function paintAiResult(box: HTMLDivElement, res: AiResult) {
  box.querySelector<HTMLSpanElement>(".trans-prov")!.textContent = res.provider;
  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("loading", "error", "consent");
  body.classList.add("stream");
  aiText = res.text;
  body.textContent = res.text;
  body.scrollTop = 0;

  box.querySelector(".trans-ai-note")?.remove();
  if (aiLooksUnchanged(aiSourceText, res.text)) {
    const note = document.createElement("div");
    note.className = "trans-ai-note";
    note.textContent = "原文已较通顺，本次仅微调；可在「设置 → AI 动作」加强提示词或换用更强模型。";
    body.after(note);
  }

  const text = res.text;
  box.querySelector(".trans-foot")?.remove();
  const foot = document.createElement("div");
  foot.className = "trans-foot";
  const actions = document.createElement("div");
  actions.className = "trans-actions";
  foot.appendChild(actions);

  const copyBtn = mkAiBtn("copy", "复制", ICON_COPY);
  const replaceBtn = mkAiBtn("replace", "替换", ICON_REPLACE);
  const speakBtn = mkAiBtn("speak", "朗读", ICON_SPEAK);
  const retryBtn = mkAiBtn("retry", "重试", ICON_RETRY);
  actions.append(copyBtn, replaceBtn, speakBtn, retryBtn);

  const privacy = document.createElement("span");
  privacy.className = "trans-privacy";
  const secs = (res.elapsed_ms / 1000).toFixed(1);
  privacy.textContent = `由 ${res.provider} 生成 · ${secs} 秒 · 仅本次 · 不保存`;
  foot.appendChild(privacy);
  box.appendChild(foot);

  copyBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("copy_text", { text })
      .then(() => flashBtn(copyBtn, "ok"))
      .catch(() => flashBtn(copyBtn, "err", "失败", 1800));
  });
  replaceBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("paste_text", { text })
      .then(() => window.setTimeout(() => void invoke("hide_bar"), 200))
      .catch(() => flashBtn(replaceBtn, "err", "失败", 1800));
  });
  speakBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    void invoke("speak", { text })
      .then(() => flashBtn(speakBtn, "ok", undefined, 900))
      .catch(() => flashBtn(speakBtn, "err", "失败", 1800));
  });
  retryBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    requestAi(box, aiPresetId);
  });

  recordHistory("ai", text);
}

function paintAiError(box: HTMLDivElement, message: string) {
  box.classList.add("failed");
  box.querySelector<HTMLSpanElement>(".trans-prov")!.textContent = "失败";
  const body = box.querySelector<HTMLDivElement>(".trans-body")!;
  body.classList.remove("loading", "consent", "stream");
  body.classList.add("error");
  body.textContent = message;

  box.querySelector(".trans-foot")?.remove();
  const foot = document.createElement("div");
  foot.className = "trans-foot";
  const actions = document.createElement("div");
  actions.className = "trans-actions";
  foot.appendChild(actions);

  const retry = mkAiBtn("retry", "重试", ICON_RETRY);
  retry.addEventListener("click", (e) => {
    e.stopPropagation();
    if (aiBox === box) requestAi(box, aiPresetId);
  });
  const settings = mkAiBtn("settings", "AI 设置", ICON_SETTINGS);
  settings.addEventListener("click", (e) => {
    e.stopPropagation();
    void Promise.resolve(invoke("show_settings")).catch(() => {});
  });
  actions.append(retry, settings);
  box.appendChild(foot);
}

async function onAction(def: ActionDef, btn: HTMLButtonElement) {
  if (btn.classList.contains("busy")) return;
  btn.classList.add("busy");
  if (def.id !== "translate" && def.group !== "ai") clearTranslation();
  try {
    const outcome = await def.run(currentText, config);
    if (outcome && outcome.kind === "info") {
      showInfo(outcome.message, outcome.swatch);
      return;
    }
    if (outcome && outcome.kind === "translate") {
      startTranslation();
      return;
    }
    if (outcome && outcome.kind === "ai") {
      startAi(outcome.presetId);
      return;
    }
    btn.classList.remove("busy");
    btn.classList.add("done");
    window.setTimeout(() => {
      void invoke("hide_bar");
    }, 160);
  } catch (err) {
    console.error(err);
    btn.classList.remove("busy");
    showInfo(`操作失败：${String(err)}`);
  }
}

void listen<{ text: string; keyboard?: boolean }>("selection", (e) => {
  currentText = e.payload.text;
  kbMode = !!e.payload.keyboard;
  dlog(`selection event received: ${currentText.length} chars, keyboard=${kbMode}`);
  applyTheme();
  applyAppearance();
  renderBar(currentText);
});

void listen<number>("kb-nav", (e) => {
  handleNav(e.payload);
});

void listen("config-changed", () => {
  void refreshConfig();
});

window
  .matchMedia("(prefers-color-scheme: dark)")
  .addEventListener("change", () => {
    if (config.theme === "auto") applyTheme();
  });

// Clicking the transparent margin around the bar dismisses it.
document.addEventListener("mousedown", (e) => {
  const t = e.target as HTMLElement | null;
  if (!t || !t.closest(".bar, .trans")) {
    void invoke("hide_bar");
  }
});

document.addEventListener("contextmenu", (e) => e.preventDefault());

void refreshConfig();

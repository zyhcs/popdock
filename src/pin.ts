import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./pin.css";

const wrap = document.getElementById("wrap") as HTMLDivElement;
const head = document.getElementById("head") as HTMLDivElement;
const textEl = document.getElementById("text") as HTMLDivElement;
const countEl = document.getElementById("count") as HTMLSpanElement;
const copyBtn = document.getElementById("copy") as HTMLButtonElement;
const closeBtn = document.getElementById("close") as HTMLButtonElement;
const copyTip = document.getElementById("copy-tip") as HTMLSpanElement;
const fontDecBtn = document.getElementById("font-dec") as HTMLButtonElement;
const fontIncBtn = document.getElementById("font-inc") as HTMLButtonElement;
const opacityBtn = document.getElementById("opacity") as HTMLButtonElement;
const opacityTip = document.getElementById("opacity-tip") as HTMLSpanElement;

const label = new URLSearchParams(location.search).get("label") ?? "";

interface PinConfig {
  theme: string;
  accent_color: string;
  bar_animation: string;
  hover_animation: string;
  tooltip_animation: string;
}

interface PinMeta {
  font_size: number;
  opacity: number;
}

const BAR_ANIMS = ["pop", "fade", "slide", "zoom", "bounce", "none"];
const HOVER_ANIMS = ["highlight", "lift", "glow", "scale", "none"];
const TIP_ANIMS = ["pop", "fade", "slide", "none"];
const OPACITY_STEPS = [100, 85, 70, 55];
const FONT_MIN = 11;
const FONT_MAX = 22;

function dlog(msg: string) {
  try {
    void Promise.resolve(invoke("debug_log", { msg })).catch(() => {});
  } catch {
    // ignore
  }
}
dlog(`pin page loaded: label=${label}`);
let text = "";
let copyTimer: number | undefined;
let fontSize = 14;
let opacity = 100;
let editing = false;

function validHex(color: string): string {
  const c = (color || "").trim();
  return /^#[0-9a-fA-F]{6}$/.test(c) ? c.toLowerCase() : "";
}

function resolveTheme(mode: string): "dark" | "light" {
  if (mode === "dark" || mode === "light") return mode;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function applyConfig(cfg: Partial<PinConfig>) {
  const theme = resolveTheme(cfg.theme ?? "auto");
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.anim = BAR_ANIMS.includes(cfg.bar_animation ?? "")
    ? (cfg.bar_animation as string)
    : "pop";
  root.dataset.hover = HOVER_ANIMS.includes(cfg.hover_animation ?? "")
    ? (cfg.hover_animation as string)
    : "highlight";
  root.dataset.tipAnim = TIP_ANIMS.includes(cfg.tooltip_animation ?? "")
    ? (cfg.tooltip_animation as string)
    : "pop";
  const accent = validHex(cfg.accent_color ?? "") || (theme === "dark" ? "#8b93ff" : "#5b63f0");
  root.style.setProperty("--accent", accent);
}

async function applyThemeFromConfig() {
  try {
    const cfg = await invoke<PinConfig>("get_config");
    applyConfig(cfg);
  } catch {
    applyConfig({});
  }
}

function applyStyle(persist: boolean) {
  const root = document.documentElement;
  root.style.setProperty("--pin-font", `${fontSize}px`);
  root.style.setProperty("--pin-opacity", String(opacity / 100));
  opacityTip.textContent = `不透明度 ${opacity}%`;
  fontDecBtn.disabled = fontSize <= FONT_MIN;
  fontIncBtn.disabled = fontSize >= FONT_MAX;
  if (persist) {
    void invoke("update_pin_style", { label, fontSize, opacity }).catch((err) =>
      dlog(`update_pin_style failed: ${String(err)}`),
    );
  }
}

/** Ask Rust to fit the window to the rendered card. */
function resizeToContent() {
  requestAnimationFrame(() => {
    const r = wrap.getBoundingClientRect();
    void invoke("resize_pin", {
      label,
      width: Math.ceil(r.width),
      height: Math.ceil(r.height),
    }).catch((err) => dlog(`resize_pin failed: ${String(err)}`));
  });
}

function close() {
  void invoke("close_pin", { label }).catch(() => {});
}

function resetCopyState() {
  copyBtn.classList.remove("done");
  copyTip.textContent = "复制文字";
}

// Drag the card by its header.
head.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  if ((e.target as HTMLElement).closest("button")) return;
  e.preventDefault();
  void invoke("start_pin_drag", { label }).catch(() => {});
});

copyBtn.addEventListener("click", async () => {
  if (!text) return;
  try {
    await invoke("copy_text", { text });
    copyBtn.classList.add("done");
    copyTip.textContent = "已复制";
    window.clearTimeout(copyTimer);
    copyTimer = window.setTimeout(resetCopyState, 1500);
  } catch {
    // ignore
  }
});

closeBtn.addEventListener("click", close);

fontDecBtn.addEventListener("click", () => {
  if (fontSize <= FONT_MIN) return;
  fontSize -= 1;
  applyStyle(true);
  window.requestAnimationFrame(() => resizeToContent());
});

fontIncBtn.addEventListener("click", () => {
  if (fontSize >= FONT_MAX) return;
  fontSize += 1;
  applyStyle(true);
  window.requestAnimationFrame(() => resizeToContent());
});

opacityBtn.addEventListener("click", () => {
  const idx = OPACITY_STEPS.indexOf(opacity);
  opacity = OPACITY_STEPS[(idx + 1) % OPACITY_STEPS.length];
  applyStyle(true);
});

// --- inline editing (double click the text) --------------------------------

function startEdit() {
  if (editing || !text) return;
  editing = true;
  textEl.contentEditable = "true";
  textEl.classList.add("editing");
  textEl.focus();
  const range = document.createRange();
  range.selectNodeContents(textEl);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

async function finishEdit(commit: boolean) {
  if (!editing) return;
  editing = false;
  textEl.contentEditable = "false";
  textEl.classList.remove("editing");
  window.getSelection()?.removeAllRanges();
  const raw = (textEl.innerText || textEl.textContent || "")
    .replace(/\r\n/g, "\n")
    .replace(/\n+$/, "");
  if (commit && raw.trim() && raw !== text) {
    text = raw;
    try {
      await invoke("update_pin_text", { label, text });
    } catch (err) {
      dlog(`update_pin_text failed: ${String(err)}`);
    }
  }
  renderText();
  resizeToContent();
}

textEl.addEventListener("dblclick", startEdit);
textEl.addEventListener("blur", () => {
  if (editing) void finishEdit(true);
});
textEl.addEventListener("keydown", (e) => {
  if (!editing) return;
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    void finishEdit(false);
    return;
  }
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    e.stopPropagation();
    void finishEdit(true);
    return;
  }
  e.stopPropagation();
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !editing) close();
});

void listen("config-changed", () => {
  void applyThemeFromConfig();
});

window
  .matchMedia("(prefers-color-scheme: dark)")
  .addEventListener("change", () => {
    void applyThemeFromConfig();
  });

function renderText() {
  const empty = !text;
  textEl.classList.toggle("empty", empty);
  textEl.textContent = empty ? "（内容为空）" : text;
  countEl.textContent = empty ? "0 字" : `${Array.from(text).length} 字`;
  copyBtn.disabled = empty;
}

async function init() {
  await applyThemeFromConfig();
  try {
    text = await invoke<string>("get_pin_text", { label });
  } catch (err) {
    dlog(`get_pin_text failed: ${String(err)}`);
    text = "";
  }
  try {
    const meta = await invoke<PinMeta>("get_pin_meta", { label });
    fontSize = Math.min(FONT_MAX, Math.max(FONT_MIN, Math.round(meta.font_size || 14)));
    opacity = OPACITY_STEPS.includes(meta.opacity) ? meta.opacity : 100;
  } catch (err) {
    dlog(`get_pin_meta failed: ${String(err)}`);
  }
  applyStyle(false);
  renderText();
  resizeToContent();
}

void init();

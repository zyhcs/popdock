import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./copied.css";

interface PendingView {
  state: string;
  kind: string;
  chars: number;
  preview: string;
}

interface CopiedConfig {
  theme: string;
  accent_color: string;
}

const chip = document.getElementById("chip") as HTMLDivElement;
const labelEl = document.getElementById("label") as HTMLSpanElement;
const charsEl = document.getElementById("chars") as HTMLSpanElement;
const previewEl = document.getElementById("preview") as HTMLSpanElement;
const statusEl = document.getElementById("status") as HTMLSpanElement;
const closeBtn = document.getElementById("close") as HTMLButtonElement;

const STATUS_TEXT: Record<string, string> = {
  pending: "待粘贴",
  repeat: "已在剪贴板 · 尚未粘贴",
  recopied: "已重新复制 · 待粘贴",
  pasted: "已粘贴 ✓",
  replaced: "剪贴板已更新",
  timeout: "提示已超时",
};

const TERMINAL_STATES = new Set(["pasted", "replaced", "timeout"]);

function validHex(color: string): string {
  const c = (color || "").trim();
  return /^#[0-9a-fA-F]{6}$/.test(c) ? c.toLowerCase() : "";
}

function applyTheme(mode: string, accentColor: string) {
  const root = document.documentElement;
  const theme =
    mode === "dark" || mode === "light"
      ? mode
      : window.matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light";
  root.dataset.theme = theme;
  const accent = validHex(accentColor);
  if (accent) root.style.setProperty("--accent", accent);
  else root.style.removeProperty("--accent");
}

async function loadConfig() {
  try {
    const cfg = await invoke<CopiedConfig>("get_config");
    applyTheme(cfg.theme, cfg.accent_color);
  } catch {
    // keep defaults
  }
}

function render(v: PendingView) {
  const state = STATUS_TEXT[v.state] ? v.state : "pending";
  chip.dataset.state = state;
  chip.dataset.kind = v.kind;
  labelEl.textContent = v.kind === "cut" ? "已剪切" : "已复制";
  charsEl.textContent = `${v.chars} 字`;
  previewEl.textContent = v.preview ? `「${v.preview}」` : "";
  previewEl.hidden = !v.preview || state === "replaced" || state === "timeout";
  statusEl.textContent = STATUS_TEXT[state];
  // Restart the pulse animation for repeated copies.
  if (state === "repeat" || state === "recopied") {
    chip.style.animation = "none";
    void chip.offsetWidth;
    chip.style.animation = "";
  }
}

void listen<PendingView>("pending-state", (e) => {
  render(e.payload);
});

void listen("config-changed", () => {
  void loadConfig();
});

closeBtn.addEventListener("click", (e) => {
  e.stopPropagation();
  void invoke("pending_dismiss").catch(() => {});
});

chip.addEventListener("click", () => {
  if (TERMINAL_STATES.has(chip.dataset.state || "")) return;
  void invoke("pending_recopy").catch(() => {});
});

window.addEventListener("contextmenu", (e) => e.preventDefault());

void loadConfig();

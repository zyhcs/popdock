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
  chip_size?: string;
  chip_show_label?: boolean;
  chip_show_chars?: boolean;
  chip_show_preview?: boolean;
  chip_show_status?: boolean;
  chip_show_close?: boolean;
}

const chip = document.getElementById("chip") as HTMLDivElement;
const iconEl = document.getElementById("icon") as HTMLSpanElement;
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

const ICONS: Record<string, string> = {
  copy: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2.5" /><path d="M5 15V6a2.5 2.5 0 0 1 2.5-2.5H16" /></svg>',
  check:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.4 4.4L19 7.2" /></svg>',
  swap: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 8h14l-3.2-3.2" /><path d="M20 16H6l3.2 3.2" /></svg>',
  clock:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.5" /><path d="M12 7.5V12l3 2.1" /></svg>',
};

const STATE_ICON: Record<string, string> = {
  pending: "copy",
  repeat: "copy",
  recopied: "copy",
  pasted: "check",
  replaced: "swap",
  timeout: "clock",
};

let show = {
  label: true,
  chars: true,
  preview: true,
  status: true,
  close: true,
};
let last: PendingView | null = null;
let lastState = "";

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

function applyChipConfig(cfg: CopiedConfig) {
  applyTheme(cfg.theme, cfg.accent_color);
  chip.classList.toggle("compact", cfg.chip_size === "compact");
  show = {
    label: cfg.chip_show_label !== false,
    chars: cfg.chip_show_chars !== false,
    preview: cfg.chip_show_preview !== false,
    status: cfg.chip_show_status !== false,
    close: cfg.chip_show_close !== false,
  };
  labelEl.hidden = !show.label;
  charsEl.hidden = !show.chars;
  statusEl.hidden = !show.status;
  closeBtn.hidden = !show.close;
  const hasText = show.label || show.chars || show.preview || show.status;
  chip.classList.toggle("icon-only", !hasText);
  chip.classList.toggle("with-close", show.close);
  if (last) paint(last);
}

async function loadConfig() {
  try {
    const cfg = await invoke<CopiedConfig>("get_config");
    applyChipConfig(cfg);
  } catch {
    // keep defaults
  }
}

function paint(v: PendingView) {
  last = v;
  const state = STATUS_TEXT[v.state] ? v.state : "pending";
  chip.dataset.state = state;
  chip.dataset.kind = v.kind;
  labelEl.textContent = v.kind === "cut" ? "已剪切" : "已复制";
  charsEl.textContent = `${v.chars} 字`;
  previewEl.textContent = v.preview ? `「${v.preview}」` : "";
  previewEl.hidden =
    !show.preview || !v.preview || state === "replaced" || state === "timeout";
  statusEl.textContent = STATUS_TEXT[state];
  iconEl.innerHTML = ICONS[STATE_ICON[state] ?? "copy"];
  chip.title = TERMINAL_STATES.has(state)
    ? STATUS_TEXT[state]
    : `${STATUS_TEXT[state]} · 点击重新复制`;
  if (state === lastState && state === "repeat") return;
  lastState = state;
  // Restart the pulse animation for repeated copies.
  if (state === "repeat" || state === "recopied") {
    chip.style.animation = "none";
    void chip.offsetWidth;
    chip.style.animation = "";
  }
}

void listen<PendingView>("pending-state", (e) => {
  paint(e.payload);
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

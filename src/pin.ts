import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./pin.css";

const wrap = document.getElementById("wrap") as HTMLDivElement;
const head = document.getElementById("head") as HTMLDivElement;
const textEl = document.getElementById("text") as HTMLDivElement;
const copyBtn = document.getElementById("copy") as HTMLButtonElement;
const closeBtn = document.getElementById("close") as HTMLButtonElement;

const label = new URLSearchParams(location.search).get("label") ?? "";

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

function resolveTheme(mode: string): "dark" | "light" {
  if (mode === "dark" || mode === "light") return mode;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

async function applyThemeFromConfig() {
  try {
    const cfg = await invoke<{ theme: string }>("get_config");
    document.documentElement.dataset.theme = resolveTheme(cfg.theme);
  } catch {
    document.documentElement.dataset.theme = "dark";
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
    copyBtn.title = "已复制";
    window.clearTimeout(copyTimer);
    copyTimer = window.setTimeout(() => {
      copyBtn.classList.remove("done");
      copyBtn.title = "复制文字";
    }, 1400);
  } catch {
    // ignore
  }
});

closeBtn.addEventListener("click", close);

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") close();
});

void listen("config-changed", () => {
  void applyThemeFromConfig();
});

window
  .matchMedia("(prefers-color-scheme: dark)")
  .addEventListener("change", () => {
    void applyThemeFromConfig();
  });

async function init() {
  await applyThemeFromConfig();
  try {
    text = await invoke<string>("get_pin_text", { label });
  } catch (err) {
    dlog(`get_pin_text failed: ${String(err)}`);
    text = "";
  }
  textEl.textContent = text;
  if (!text) {
    textEl.textContent = "（内容为空）";
  }
  resizeToContent();
}

void init();

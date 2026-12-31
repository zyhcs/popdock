import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";
import { getAction, type ActionDef } from "./actions";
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
    const width = Math.ceil(r.width);
    const height = Math.ceil(r.height);
    dlog(`reposition: measured ${width}x${height}`);
    void invoke("position_bar", { width, height })
      .then(() => dlog("position_bar ok"))
      .catch((err) => dlog(`position_bar failed: ${String(err)}`));
  });
}

function renderBar(text: string) {
  window.clearTimeout(hideTimer);
  bar.innerHTML = "";
  bar.classList.remove("info-mode");
  rendered = [];
  kbIndex = kbMode ? 0 : -1;

  const defs = config.enabled_actions
    .map(getAction)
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

async function onAction(def: ActionDef, btn: HTMLButtonElement) {
  if (btn.classList.contains("busy")) return;
  btn.classList.add("busy");
  try {
    const outcome = await def.run(currentText, config);
    if (outcome && outcome.kind === "info") {
      showInfo(outcome.message, outcome.swatch);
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
  if (!t || !t.closest(".bar")) {
    void invoke("hide_bar");
  }
});

document.addEventListener("contextmenu", (e) => e.preventDefault());

void refreshConfig();

import { invoke } from "@tauri-apps/api/core";
import "./settings.css";
import { ACTIONS, getAction, type ActionDef } from "./actions";
import { DEFAULT_CONFIG, type Config, type SearchEngine, type ThemeMode, type TranslateEngine } from "./types";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const themeSeg = $<HTMLDivElement>("theme-seg");
const trigDrag = $<HTMLInputElement>("trig-drag");
const trigDbl = $<HTMLInputElement>("trig-dbl");
const delayInput = $<HTMLInputElement>("delay");
const delayVal = $<HTMLSpanElement>("delay-val");
const maxlenInput = $<HTMLInputElement>("maxlen");
const maxlenVal = $<HTMLSpanElement>("maxlen-val");
const searchSelect = $<HTMLSelectElement>("search-engine");
const translateSelect = $<HTMLSelectElement>("translate-engine");
const actionsEl = $<HTMLDivElement>("actions");
const statusEl = $<HTMLSpanElement>("status");
const saveBtn = $<HTMLButtonElement>("save");

let config: Config = structuredClone(DEFAULT_CONFIG);
/** Display order of all actions (enabled + disabled). */
let order: string[] = ACTIONS.map((a) => a.id);

const enabledSet = () => new Set(config.enabled_actions);

function normalizeOrder(cfg: Config): string[] {
  const known = new Set(ACTIONS.map((a) => a.id));
  const enabled = cfg.enabled_actions.filter((id) => known.has(id));
  const rest = ACTIONS.map((a) => a.id).filter((id) => !enabled.includes(id));
  return [...enabled, ...rest];
}

function setStatus(text: string, kind: "" | "saved" | "dirty" = "") {
  statusEl.textContent = text;
  statusEl.className = "status" + (kind ? " " + kind : "");
}

function markDirty() {
  setStatus("有未保存的更改", "dirty");
}

function renderTheme() {
  for (const btn of themeSeg.querySelectorAll<HTMLButtonElement>("button")) {
    btn.classList.toggle("active", btn.dataset.value === config.theme);
    btn.setAttribute("aria-checked", String(btn.dataset.value === config.theme));
  }
}

function renderTriggers() {
  trigDrag.checked = config.trigger_on_drag;
  trigDbl.checked = config.trigger_on_double_click;
  delayInput.value = String(config.trigger_delay_ms);
  delayVal.textContent = `${config.trigger_delay_ms} ms`;
  maxlenInput.value = String(config.max_text_length);
  maxlenVal.textContent = String(config.max_text_length);
  searchSelect.value = config.search_engine;
  translateSelect.value = config.translate_engine;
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

function renderActions() {
  actionsEl.innerHTML = "";
  const enabled = enabledSet();

  order.forEach((id, index) => {
    const def = getAction(id);
    if (!def) return;
    const on = enabled.has(id);

    const row = document.createElement("div");
    row.className = "action-row" + (on ? "" : " off");

    row.appendChild(iconNode(def));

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
    }
    const hint = document.createElement("div");
    hint.className = "a-hint";
    hint.textContent = def.hint;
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

    const sw = document.createElement("label");
    sw.className = "switch";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = on;
    input.addEventListener("change", () => {
      if (input.checked) {
        if (!config.enabled_actions.includes(id)) config.enabled_actions.push(id);
      } else {
        config.enabled_actions = config.enabled_actions.filter((x) => x !== id);
      }
      row.classList.toggle("off", !input.checked);
      markDirty();
    });
    const track = document.createElement("span");
    track.className = "track";
    sw.append(input, track);
    row.appendChild(sw);

    actionsEl.appendChild(row);
  });
}

function renderAll() {
  renderTheme();
  renderTriggers();
  renderActions();
}

// --- event bindings -------------------------------------------------------

themeSeg.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-value]");
  if (!btn) return;
  config.theme = btn.dataset.value as ThemeMode;
  renderTheme();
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
  config.search_engine = searchSelect.value as SearchEngine;
  markDirty();
});

translateSelect.addEventListener("change", () => {
  config.translate_engine = translateSelect.value as TranslateEngine;
  markDirty();
});

saveBtn.addEventListener("click", async () => {
  saveBtn.disabled = true;
  try {
    config.enabled_actions = order.filter((id) => enabledSet().has(id));
    await invoke("save_config", { config });
    setStatus("已保存", "saved");
    window.setTimeout(() => {
      if (statusEl.textContent === "已保存") setStatus("");
    }, 2500);
  } catch (err) {
    console.error(err);
    setStatus(`保存失败：${String(err)}`, "dirty");
  } finally {
    saveBtn.disabled = false;
  }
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
  renderAll();
  setStatus("");
  void invoke("debug_log", { msg: "settings page loaded" }).catch(() => {});
}

void init();

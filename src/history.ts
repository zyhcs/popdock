import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./history.css";
import { DEFAULT_CONFIG, type Config } from "./types";

interface Entry {
  id: number;
  ts: number;
  kind: string;
  text: string;
  url?: string | null;
}

type GroupId = "copy" | "paste" | "link" | "edit" | "other";

interface KindMeta {
  label: string;
  group: GroupId;
  color: string;
}

const KIND_META: Record<string, KindMeta> = {
  copy: { label: "复制", group: "copy", color: "#5b63f0" },
  cut: { label: "剪切", group: "copy", color: "#8b5cf6" },
  paste: { label: "粘贴", group: "paste", color: "#10b981" },
  link: { label: "链接", group: "link", color: "#0ea5e9" },
  search: { label: "搜索", group: "link", color: "#0284c7" },
  translate: { label: "翻译", group: "link", color: "#f59e0b" },
  ai: { label: "AI", group: "other", color: "#a78bfa" },
  edit: { label: "编辑", group: "edit", color: "#14b8a6" },
  pin: { label: "贴纸", group: "other", color: "#ec4899" },
  speak: { label: "朗读", group: "other", color: "#f97316" },
};

function metaOf(kind: string): KindMeta {
  return KIND_META[kind] ?? { label: kind || "其他", group: "other", color: "#6b7280" };
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const listEl = $<HTMLElement>("list");
const searchEl = $<HTMLInputElement>("search");
const filtersEl = $<HTMLDivElement>("filters");
const statsEl = $<HTMLSpanElement>("stats");
const subEl = $<HTMLParagraphElement>("sub");
const openDirBtn = $<HTMLButtonElement>("open-dir");
const clearBtn = $<HTMLButtonElement>("clear-all");

let entries: Entry[] = [];
let config: Config = structuredClone(DEFAULT_CONFIG);
let query = "";
let group: GroupId | "all" = "all";
let clearArmed = false;
let clearTimer: number | undefined;
let statsTimer: number | undefined;
let baseStats = "";
let dirPath = "";

function matches(e: Entry): boolean {
  if (group !== "all" && metaOf(e.kind).group !== group) return false;
  const q = query.trim().toLowerCase();
  if (!q) return true;
  if (e.text.toLowerCase().includes(q)) return true;
  if (e.url && e.url.toLowerCase().includes(q)) return true;
  return false;
}

function startOfDay(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

function dayKey(ts: number): string {
  const d = new Date(ts);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function dayLabel(ts: number): string {
  const today = startOfDay(Date.now());
  const day = startOfDay(ts);
  const diff = Math.round((today - day) / 86_400_000);
  if (diff === 0) return "今天";
  if (diff === 1) return "昨天";
  const d = new Date(ts);
  const now = new Date();
  const md = `${d.getMonth() + 1}月${d.getDate()}日`;
  if (d.getFullYear() !== now.getFullYear()) return `${d.getFullYear()}年${md}`;
  return md;
}

function timeLabel(ts: number): string {
  const d = new Date(ts);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function fullTime(ts: number): string {
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(
    d.getMinutes(),
  )}:${p(d.getSeconds())}`;
}

/** Flash a temporary message in the footer, then restore the stats line. */
function flash(message: string, kind: "" | "err" | "ok" = "") {
  window.clearTimeout(statsTimer);
  statsEl.textContent = message;
  statsEl.className = kind;
  statsTimer = window.setTimeout(() => {
    statsEl.textContent = baseStats;
    statsEl.className = "";
  }, 2200);
}

function updateStats() {
  const shown = entries.filter(matches).length;
  const total = entries.length;
  const parts = [`共 ${total} 条`];
  if (query.trim() || group !== "all") parts.push(`当前显示 ${shown} 条`);
  parts.push(`保留 ${config.history_retention_days} 天`);
  parts.push(`最多 ${config.history_max_entries} 条`);
  baseStats = parts.join(" · ");
  if (!statsTimer) statsEl.textContent = baseStats;
  clearBtn.disabled = total === 0;
  openDirBtn.disabled = !dirPath;
}

function updateSub() {
  if (!dirPath) {
    subEl.textContent = "存储位置加载中…";
    return;
  }
  subEl.textContent = `存储位置：${dirPath}`;
  subEl.title = dirPath;
}

function svgIcon(paths: string, cls = ""): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  if (cls) svg.setAttribute("class", cls);
  svg.innerHTML = paths;
  return svg;
}

function emptyState(big: string, small: string): HTMLElement {
  const box = document.createElement("div");
  box.className = "empty";
  box.appendChild(
    svgIcon(
      `<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3 2"/>`,
    ),
  );
  const b = document.createElement("div");
  b.className = "big";
  b.textContent = big;
  const s = document.createElement("div");
  s.className = "small";
  s.textContent = small;
  box.append(b, s);
  return box;
}

async function copyEntry(e: Entry, btn: HTMLButtonElement) {
  try {
    await invoke("copy_text", { text: e.text });
    // Re-copying moves the entry back to the top of the list.
    void invoke("history_add", { kind: "copy", text: e.text }).catch(() => {});
    const old = btn.textContent;
    btn.textContent = "已复制";
    btn.classList.add("ok");
    window.setTimeout(() => {
      btn.textContent = old;
      btn.classList.remove("ok");
    }, 1200);
  } catch (err) {
    flash(`复制失败：${String(err)}`, "err");
  }
}

function buildItem(e: Entry): HTMLElement {
  const meta = metaOf(e.kind);
  const item = document.createElement("article");
  item.className = "item";
  item.dataset.id = String(e.id);

  const head = document.createElement("div");
  head.className = "item-head";

  const badge = document.createElement("span");
  badge.className = "badge";
  badge.style.setProperty("--c", meta.color);
  badge.textContent = meta.label;

  const time = document.createElement("span");
  time.className = "time";
  time.textContent = timeLabel(e.ts);
  time.title = fullTime(e.ts);

  const actions = document.createElement("div");
  actions.className = "item-actions";

  const copyBtn = document.createElement("button");
  copyBtn.type = "button";
  copyBtn.className = "mini";
  copyBtn.textContent = "复制";
  copyBtn.title = "复制到剪贴板";
  copyBtn.addEventListener("click", (ev) => {
    ev.stopPropagation();
    void copyEntry(e, copyBtn);
  });
  actions.appendChild(copyBtn);

  if (e.url) {
    const openBtn = document.createElement("button");
    openBtn.type = "button";
    openBtn.className = "mini";
    openBtn.textContent = "打开";
    openBtn.title = "在默认浏览器中打开链接";
    openBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      void invoke("open_url", { url: e.url as string }).catch((err) =>
        flash(`打开失败：${String(err)}`, "err"),
      );
    });
    actions.appendChild(openBtn);
  }

  const delBtn = document.createElement("button");
  delBtn.type = "button";
  delBtn.className = "mini del";
  delBtn.textContent = "删除";
  delBtn.title = "删除这条记录";
  delBtn.addEventListener("click", (ev) => {
    ev.stopPropagation();
    void invoke("history_delete", { id: e.id }).catch((err) =>
      flash(`删除失败：${String(err)}`, "err"),
    );
  });
  actions.appendChild(delBtn);

  head.append(badge, time, actions);

  const text = document.createElement("div");
  text.className = "text";
  text.textContent = e.text;
  text.title = "点击复制";
  text.addEventListener("click", () => {
    void copyEntry(e, copyBtn);
  });

  // Collapse very long entries behind an explicit toggle.
  const lineCount = e.text.split(/\r?\n/).length;
  const needsToggle = e.text.length > 180 || lineCount > 3;
  let toggle: HTMLButtonElement | null = null;
  if (needsToggle) {
    toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "mini toggle";
    toggle.textContent = "展开全文";
    toggle.addEventListener("click", (ev) => {
      ev.stopPropagation();
      const open = text.classList.toggle("expanded");
      toggle!.textContent = open ? "收起" : "展开全文";
    });
    actions.insertBefore(toggle, copyBtn);
  }

  item.append(head, text);

  if (e.url) {
    const url = document.createElement("div");
    url.className = "url";
    url.textContent = e.url;
    url.title = e.url;
    url.addEventListener("click", () => {
      void invoke("open_url", { url: e.url as string }).catch((err) =>
        flash(`打开失败：${String(err)}`, "err"),
      );
    });
    item.appendChild(url);
  }

  return item;
}

function render() {
  updateStats();
  listEl.innerHTML = "";

  const visible = entries
    .slice()
    .sort((a, b) => b.ts - a.ts)
    .filter(matches);

  if (entries.length === 0) {
    listEl.appendChild(
      emptyState(
        "还没有历史记录",
        "复制、剪切、粘贴、打开链接或编辑文本后，记录会自动保存在这里，方便随时回看与再次复制。",
      ),
    );
    return;
  }

  if (visible.length === 0) {
    listEl.appendChild(emptyState("没有匹配的记录", "试试更换关键词，或切换到「全部」分类查看。"));
    return;
  }

  let currentDay = "";
  for (const e of visible) {
    const key = dayKey(e.ts);
    if (key !== currentDay) {
      currentDay = key;
      const label = document.createElement("div");
      label.className = "group-label";
      label.textContent = dayLabel(e.ts);
      listEl.appendChild(label);
    }
    listEl.appendChild(buildItem(e));
  }
}

async function loadEntries() {
  try {
    entries = await invoke<Entry[]>("history_list");
  } catch (err) {
    entries = [];
    flash(`读取历史记录失败：${String(err)}`, "err");
  }
  render();
}

async function loadMeta() {
  try {
    dirPath = await invoke<string>("history_dir");
  } catch {
    dirPath = "";
  }
  try {
    const loaded = await invoke<Config>("get_config");
    config = { ...structuredClone(DEFAULT_CONFIG), ...loaded };
  } catch {
    config = structuredClone(DEFAULT_CONFIG);
  }
  updateSub();
  updateStats();
}

function disarmClear() {
  clearArmed = false;
  window.clearTimeout(clearTimer);
  clearBtn.classList.remove("armed");
  clearBtn.textContent = "清空全部";
}

function resetClearOnBlur() {
  if (clearArmed) disarmClear();
}

searchEl.addEventListener("input", () => {
  query = searchEl.value;
  render();
});

filtersEl.addEventListener("click", (ev) => {
  const btn = (ev.target as HTMLElement).closest<HTMLButtonElement>("button[data-group]");
  if (!btn) return;
  group = (btn.dataset.group as GroupId | "all") || "all";
  for (const b of filtersEl.querySelectorAll<HTMLButtonElement>("button[data-group]")) {
    b.classList.toggle("active", b === btn);
  }
  render();
});

openDirBtn.addEventListener("click", () => {
  void invoke("history_open_dir").catch((err) => flash(`无法打开目录：${String(err)}`, "err"));
});

clearBtn.addEventListener("click", () => {
  if (!clearArmed) {
    if (entries.length === 0) return;
    clearArmed = true;
    clearBtn.classList.add("armed");
    clearBtn.textContent = "再次点击确认清空";
    window.clearTimeout(clearTimer);
    clearTimer = window.setTimeout(disarmClear, 3500);
    return;
  }
  disarmClear();
  void invoke("history_clear")
    .then(() => flash("已清空全部历史记录", "ok"))
    .catch((err) => flash(`清空失败：${String(err)}`, "err"));
});

clearBtn.addEventListener("blur", resetClearOnBlur);

document.addEventListener("keydown", (ev) => {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "f") {
    ev.preventDefault();
    searchEl.focus();
    searchEl.select();
  } else if (ev.key === "Escape" && document.activeElement === searchEl) {
    searchEl.value = "";
    query = "";
    searchEl.blur();
    render();
  }
});

void listen("history-changed", () => {
  void loadEntries();
});

void listen("config-changed", () => {
  void loadMeta().then(() => render());
});

async function init() {
  await loadMeta();
  await loadEntries();
  searchEl.focus();
  void invoke("debug_log", { msg: "history page loaded" }).catch(() => {});
}

void init();

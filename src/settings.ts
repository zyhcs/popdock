import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./settings.css";
import { ACTIONS, getAction, type ActionDef } from "./actions";
import { DEFAULT_CONFIG, type BarPosition, type Config, type SearchEngine, type ThemeMode, type TooltipPosition, type TranslateEngine } from "./types";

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
const actionsEl = $<HTMLDivElement>("actions");
const statusEl = $<HTMLSpanElement>("status");
const saveBtn = $<HTMLButtonElement>("save");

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
  const margin = 72;
  const h = window.innerHeight;
  if (drag.lastY < margin) {
    window.scrollBy(0, -Math.ceil((margin - drag.lastY) / 4));
    updateDropTarget(drag.lastY);
  } else if (drag.lastY > h - margin) {
    window.scrollBy(0, Math.ceil((drag.lastY - (h - margin)) / 4));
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

function renderActions() {
  actionsEl.innerHTML = "";
  const enabled = enabledSet();

  order.forEach((id, index) => {
    const def = getAction(id);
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
  renderPositions();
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
    } else {
      updatePhase = "uptodate";
      setUpdateStatus(`已是最新版本（v${cached.current_version}）`, "ok");
    }
  } else if (config.auto_check_update) {
    void checkForUpdate(false);
  }
}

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
  renderAll();
  setStatus("");
  void invoke("debug_log", { msg: "settings page loaded" }).catch(() => {});
  void initUpdate();
}

void init();

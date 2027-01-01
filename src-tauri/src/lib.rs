mod ai;
mod autostart;
mod config;
mod history;
mod hook;
mod log;
mod secret;
mod translate;
mod update;
mod win;

use config::Config;
use hook::Shared;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

fn default_pin_font() -> u32 {
    14
}

fn default_pin_opacity() -> u32 {
    100
}

/// One persistent sticky note (saved in `<config dir>/pins.json`).
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PinRecord {
    pub id: u64,
    pub text: String,
    pub x: i32,
    pub y: i32,
    #[serde(default = "default_pin_font")]
    pub font_size: u32,
    #[serde(default = "default_pin_opacity")]
    pub opacity: u32,
}

pub struct AppState {
    pub config: Mutex<Config>,
    pub shared: Arc<Shared>,
    /// Text shown by each pinned "sticky" window, keyed by window label.
    pub pins: Mutex<HashMap<String, String>>,
    /// Persistent metadata for sticky notes.
    pub pin_records: Mutex<Vec<PinRecord>>,
    pub pin_seq: AtomicU64,
    /// Runtime "pause triggering" switch (toggled from the tray menu).
    pub suspended: AtomicBool,
    /// Persistent action history.
    pub history: Mutex<history::HistoryStore>,
    /// Clipboard text copied by PopDock that has not been pasted yet.
    pub pending: Mutex<Option<PendingClip>>,
    /// Bumped on every pending-clipboard change so stale hide timers abort.
    pub pending_gen: AtomicU64,
}

#[derive(Clone, Serialize)]
pub struct SelectionPayload {
    pub text: String,
    /// True when the bar was opened via the global hotkey and should accept
    /// keyboard navigation.
    pub keyboard: bool,
}

/// Clipboard content placed by PopDock's copy / cut action and not yet pasted.
#[derive(Clone, Debug)]
pub struct PendingClip {
    pub text: String,
    pub chars: usize,
    /// "copy" | "cut"
    pub kind: String,
    /// Clipboard sequence number observed right after our copy.
    pub seq: u32,
    pub at: Instant,
    /// A sequence number whose clipboard text did not match yet; confirmed on
    /// the next poll before declaring the clipboard replaced.
    pub mismatch_seq: u32,
}

/// Payload emitted to the "copied" chip window.
#[derive(Clone, Serialize)]
pub struct PendingView {
    /// "pending" | "repeat" | "recopied" | "pasted" | "replaced" | "timeout"
    pub state: String,
    pub kind: String,
    pub chars: usize,
    pub preview: String,
}

const PENDING_TIMEOUT: Duration = Duration::from_secs(600);
const COPIED_W: f64 = 392.0;
const COPIED_H: f64 = 60.0;
/// Transparent shadow margin around the chip (8px on each side).
const COPIED_PAD_W: f64 = 16.0;

static SETUP_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<'_, AppState>, config: Config) -> Result<(), String> {
    autostart::apply(config.autostart).map_err(|e| format!("无法设置开机自启：{e}"))?;
    config::save(&app, &config)?;
    *state.config.lock().unwrap() = config.clone();
    hook::reregister_hotkey();
    if !config.pending_hint {
        let had = state.pending.lock().unwrap().take().is_some();
        state.pending_gen.fetch_add(1, Ordering::SeqCst);
        if had {
            hide_copied_chip(&app);
            refresh_tray_pending(&app);
        }
    } else {
        // Re-render the chip with the (possibly changed) size / content options.
        let view = state
            .pending
            .lock()
            .unwrap()
            .as_ref()
            .map(|p| pending_view("pending", p));
        if let Some(view) = view {
            update_copied_chip(&app, &view);
        }
    }
    refresh_tray_menu(&app);
    let _ = app.emit("config-changed", ());
    // Pick up a changed history directory / retention rule immediately.
    let _ = history::sync(&app, &config);
    log::log("config saved");
    Ok(())
}

/// Leave keyboard-navigation mode (called by the bar after executing an action).
#[tauri::command]
fn kb_nav_off() {
    hook::set_kb_nav(false);
}

#[tauri::command]
fn debug_log(msg: String) {
    log::log(format!("[web] {msg}"));
}

/// Resize + place the bar window near the last selection cursor position.
/// `width` / `height` are logical CSS pixels reported by the webview.
#[tauri::command]
fn position_bar(
    app: AppHandle,
    state: State<'_, AppState>,
    width: f64,
    height: f64,
    bar_height: Option<f64>,
) -> Result<(), String> {
    let bar = app
        .get_webview_window("bar")
        .ok_or_else(|| "bar window not found".to_string())?;
    let scale = bar.scale_factor().map_err(|e| e.to_string())?;

    let w = (width * scale).round().max(1.0) as i32;
    let h = (height * scale).round().max(1.0) as i32;

    let cx = state.shared.cursor_x.load(Ordering::SeqCst);
    let cy = state.shared.cursor_y.load(Ordering::SeqCst);
    let work = win::work_area_for_point(cx, cy);

    // The webview wrap has transparent margins: 14px left/right, 16px on the
    // shadow side and 52px on the tooltip side (room for the hover bubble).
    // Keep in sync with #wrap padding in src/styles.css.
    let (bar_pos, tip_pos) = {
        let cfg = state.config.lock().unwrap();
        (cfg.bar_position.clone(), cfg.tooltip_position.clone())
    };
    let (pad_top_css, pad_bottom_css) = if tip_pos == "below" {
        (16.0, 52.0)
    } else {
        (52.0, 16.0)
    };
    let pad_top = (pad_top_css * scale).round() as i32;
    let pad_bottom = (pad_bottom_css * scale).round() as i32;
    let gap = (10.0 * scale).round() as i32;
    // `height` is the whole window (bar + optional translation bubble); the
    // bar itself is anchored to the cursor, so its own height is passed in
    // separately and the window simply grows downward for the bubble.
    let bar_h = match bar_height {
        Some(bh) => (bh * scale).round().max(1.0) as i32,
        None => (h - pad_top - pad_bottom).max(1),
    };

    // Bar placement relative to the cursor: below / above / auto (below, or
    // above when it would overflow the bottom of the work area).
    let below_y = cy + gap - pad_top;
    let above_y = cy - gap - bar_h - pad_top;
    let mut y = match bar_pos.as_str() {
        "above" => above_y,
        "below" => below_y,
        _ => {
            if cy + gap + bar_h > work.bottom {
                above_y
            } else {
                below_y
            }
        }
    };
    let mut x = cx - w / 2;

    let min_x = work.left;
    let max_x = (work.right - w).max(min_x);
    x = x.clamp(min_x, max_x);
    let min_y = work.top;
    let max_y = (work.bottom - h).max(min_y);
    y = y.clamp(min_y, max_y);

    // Re-assert the non-activating styles right before showing: some window
    // managers reset extended styles after creation.
    win::make_bar_window(state.shared.hwnd);
    let ok = win::show_bar(state.shared.hwnd, x, y, w, h);
    state.shared.set_rect(x, y, w, h);
    state.shared.visible.store(true, Ordering::SeqCst);
    log::log(format!(
        "position_bar: css={width}x{height} scale={scale} -> phys=({x},{y},{w},{h}) cursor=({cx},{cy}) work=({},{},{},{}) show_ok={ok} ex=0x{:X} err={}",
        work.left, work.top, work.right, work.bottom,
        win::ex_style(state.shared.hwnd),
        unsafe { win::GetLastError() }
    ));
    Ok(())
}

#[tauri::command]
fn hide_bar(state: State<'_, AppState>) {
    state.shared.hide(); // also cancels any AI generation still streaming
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Pending clipboard ("copied, not yet pasted") hint
// ---------------------------------------------------------------------------

fn pending_preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, ch) in flat.chars().enumerate() {
        if i >= 16 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn pending_view(state: &str, cur: &PendingClip) -> PendingView {
    PendingView {
        state: state.into(),
        kind: cur.kind.clone(),
        chars: cur.chars,
        preview: pending_preview(&cur.text),
    }
}

/// Visible elements of the copied chip, mirroring the settings switches.
#[derive(Clone, Copy, Debug)]
struct ChipLayout {
    compact: bool,
    show_label: bool,
    show_chars: bool,
    show_preview: bool,
    show_status: bool,
    show_close: bool,
}

impl ChipLayout {
    fn from_config(cfg: &Config) -> Self {
        Self {
            compact: cfg.chip_size == "compact",
            show_label: cfg.chip_show_label,
            show_chars: cfg.chip_show_chars,
            show_preview: cfg.chip_show_preview,
            show_status: cfg.chip_show_status,
            show_close: cfg.chip_show_close,
        }
    }

    fn has_text(&self) -> bool {
        self.show_label || self.show_chars || self.show_preview || self.show_status
    }
}

/// Status badge texts; kept in sync with `STATUS_TEXT` in src/copied.ts.
fn chip_status_text(state: &str) -> &'static str {
    match state {
        "repeat" => "已在剪贴板 · 尚未粘贴",
        "recopied" => "已重新复制 · 待粘贴",
        "pasted" => "已粘贴 ✓",
        "replaced" => "剪贴板已更新",
        "timeout" => "提示已超时",
        _ => "待粘贴",
    }
}

/// Rough rendered width of a single-line string in CSS pixels.
fn chip_text_px(s: &str, font: f64) -> f64 {
    s.chars()
        .map(|c| match c {
            ' ' => font * 0.3,
            '·' | '…' | '✓' => font * 0.75,
            c if c.is_ascii() => font * 0.58,
            _ => font,
        })
        .sum()
}

/// Window size (logical px) for the chip in a given state, honouring the
/// "size" and "show …" options. The full default chip measures 392×60 — the
/// widest it gets; hiding every element collapses it to a single icon.
fn copied_chip_size(cfg: &Config, view: &PendingView) -> (f64, f64) {
    let l = ChipLayout::from_config(cfg);
    let compact = l.compact;
    let h = if compact { 52.0 } else { 60.0 };
    let font = if compact { 11.5 } else { 12.5 };
    let gap = if compact { 6.0 } else { 7.0 };
    let pad_l = if compact { 11.0 } else { 13.0 };
    let pad_r = if compact { 7.0 } else { 8.0 };
    let icon = if compact { 16.0 } else { 18.0 };
    let close = if compact { 18.0 } else { 20.0 };
    let max_w = if compact { 344.0 } else { COPIED_W };

    if !l.has_text() {
        // Minimal form: just the status-coloured icon, optionally with a ×.
        if l.show_close {
            let w = COPIED_PAD_W + pad_l + icon + gap + close + pad_r;
            return (w, h);
        }
        return (h, h);
    }

    let mut items: Vec<f64> = vec![icon];
    if l.show_label {
        items.push(chip_text_px("已复制", font) + 1.0);
    }
    if l.show_chars {
        items.push(chip_text_px("99999 字", font));
    }
    if l.show_preview && view.state != "replaced" && view.state != "timeout" {
        let text = format!("「{}」", view.preview);
        let max_preview = if compact { 112.0 } else { 134.0 };
        items.push(chip_text_px(&text, font).min(max_preview));
    }
    if l.show_status {
        let sfont = if compact { 10.5 } else { 11.5 };
        // badge padding 8+8, 6px dot + 5px gap
        items.push(27.0 + chip_text_px(chip_status_text(&view.state), sfont));
    }
    if l.show_close {
        items.push(close);
    }
    let gaps = gap * (items.len().saturating_sub(1)) as f64;
    let used: f64 = items.iter().sum();
    let w = (COPIED_PAD_W + pad_l + pad_r + used + gaps + 4.0).min(max_w);
    (w.ceil(), h)
}

fn clipboard_text_matches(expected: &str) -> bool {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
        .map(|t| t == expected)
        .unwrap_or(false)
}

fn hide_copied_chip(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("copied") {
        if let Ok(h) = w.hwnd() {
            win::hide_window(h.0 as win::HWND);
        }
    }
}

/// Show the chip at the bottom-right of the monitor where the cursor is.
fn show_copied_chip(app: &AppHandle, view: &PendingView) {
    show_copied_chip_impl(app, view, true);
}

/// Update an already visible chip, keeping its current right / bottom edge so
/// it does not jump to another monitor while showing a state change.
fn update_copied_chip(app: &AppHandle, view: &PendingView) {
    show_copied_chip_impl(app, view, false);
}

fn show_copied_chip_impl(app: &AppHandle, view: &PendingView, anchor_cursor: bool) {
    let Some(w) = app.get_webview_window("copied") else {
        log::log("copied window missing");
        return;
    };
    let _ = app.emit_to("copied", "pending-state", view.clone());
    let (lw, lh) = {
        let st = app.state::<AppState>();
        let cfg = st.config.lock().unwrap().clone();
        copied_chip_size(&cfg, view)
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let cw = (lw * scale).round() as i32;
    let ch = (lh * scale).round() as i32;
    let mut anchored = false;
    let (mut x, mut y) = (0i32, 0i32);
    if !anchor_cursor {
        if let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) {
            x = pos.x + size.width as i32 - cw;
            y = pos.y + size.height as i32 - ch;
            anchored = true;
        }
    }
    if !anchored {
        let (cx, cy) = win::cursor_pos();
        let work = win::work_area_for_point(cx, cy);
        let margin_r = (12.0 * scale).round() as i32;
        let margin_b = (10.0 * scale).round() as i32;
        x = (work.right - cw - margin_r).max(work.left);
        y = (work.bottom - ch - margin_b).max(work.top);
    }
    if let Ok(h) = w.hwnd() {
        let hwnd = h.0 as win::HWND;
        win::make_bar_window(hwnd);
        let ok = win::show_bar(hwnd, x, y, cw, ch);
        log::log(format!(
            "copied chip: state={} chars={} at ({x},{y},{cw},{ch}) ok={ok}",
            view.state, view.chars
        ));
    }
}

/// Hide the chip after `ms` unless the pending state changed in between.
fn hide_copied_chip_after(app: &AppHandle, ms: u64, gen: u64) {
    let app = app.clone();
    let _ = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let st = app.state::<AppState>();
        if st.pending_gen.load(Ordering::SeqCst) != gen {
            return;
        }
        hide_copied_chip(&app);
    });
}

/// Called by the action bar right after it copied / cut text to the clipboard.
#[tauri::command]
fn clipboard_pending(app: AppHandle, text: String, kind: Option<String>) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let st = app.state::<AppState>();
    if !st.config.lock().unwrap().pending_hint {
        return Ok(());
    }
    let kind = match kind.as_deref() {
        Some("cut") => "cut",
        _ => "copy",
    };
    let chars = text.chars().count();
    let seq = win::clipboard_seq();
    let view = {
        let mut guard = st.pending.lock().unwrap();
        let repeated = guard.as_ref().map(|p| p.text == text).unwrap_or(false);
        *guard = Some(PendingClip {
            text,
            chars,
            kind: kind.to_string(),
            seq,
            at: Instant::now(),
            mismatch_seq: 0,
        });
        let view = pending_view(if repeated { "repeat" } else { "pending" }, guard.as_ref().unwrap());
        st.pending_gen.fetch_add(1, Ordering::SeqCst);
        view
    };
    log::log(format!(
        "pending clipboard set: {chars} chars kind={kind} state={} seq={seq}",
        view.state
    ));
    show_copied_chip(&app, &view);
    refresh_tray_pending(&app);
    Ok(())
}

/// Clicking the chip body copies the pending text again so it stays current.
#[tauri::command]
fn pending_recopy(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let text = state
        .pending
        .lock()
        .unwrap()
        .as_ref()
        .map(|p| p.text.clone())
        .ok_or_else(|| "没有待粘贴的内容".to_string())?;
    {
        let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(&text).map_err(|e| e.to_string())?;
    }
    let seq = win::clipboard_seq();
    let view = {
        let mut guard = state.pending.lock().unwrap();
        let Some(cur) = guard.as_mut() else {
            return Ok(());
        };
        cur.seq = seq;
        cur.mismatch_seq = 0;
        cur.at = Instant::now();
        let view = pending_view("recopied", cur);
        state.pending_gen.fetch_add(1, Ordering::SeqCst);
        view
    };
    log::log(format!("pending clipboard recopied: {} chars", view.chars));
    show_copied_chip(&app, &view);
    refresh_tray_pending(&app);
    Ok(())
}

/// Close button on the chip: forget the pending hint immediately.
#[tauri::command]
fn pending_dismiss(app: AppHandle, state: State<'_, AppState>) {
    let had = state.pending.lock().unwrap().take().is_some();
    state.pending_gen.fetch_add(1, Ordering::SeqCst);
    if had {
        log::log("pending clipboard dismissed");
        hide_copied_chip(&app);
        refresh_tray_pending(&app);
    }
}

/// Hook callback: a paste gesture (Ctrl+V / Shift+Insert) was pressed anywhere.
pub(crate) fn on_paste_detected(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (view, gen) = {
        let mut guard = st.pending.lock().unwrap();
        let Some(cur) = guard.take() else {
            return;
        };
        let view = pending_view("pasted", &cur);
        let gen = st.pending_gen.fetch_add(1, Ordering::SeqCst) + 1;
        log::log(format!("pending clipboard pasted: {} chars", cur.chars));
        (view, gen)
    };
    update_copied_chip(app, &view);
    refresh_tray_pending(app);
    hide_copied_chip_after(app, 900, gen);
}

/// Watcher thread: clears the pending hint when the clipboard is replaced by
/// something else, or when the hint has been waiting for too long.
fn start_pending_watcher(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("popdock-pending".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            let st = app.state::<AppState>();
            let evt = {
                let mut guard = st.pending.lock().unwrap();
                let mut expired: Option<&'static str> = None;
                if let Some(cur) = guard.as_mut() {
                    let seq = win::clipboard_seq();
                    if seq != cur.seq {
                        if clipboard_text_matches(&cur.text) {
                            // e.g. PopDock's own selection capture restored the
                            // clipboard: same text, new sequence number.
                            cur.seq = seq;
                            cur.mismatch_seq = 0;
                        } else if cur.mismatch_seq != seq {
                            // Confirm on the next poll that the change is not a
                            // transient state of the selection capture.
                            cur.mismatch_seq = seq;
                        } else {
                            expired = Some("replaced");
                        }
                    } else if cur.at.elapsed() >= PENDING_TIMEOUT {
                        expired = Some("timeout");
                    }
                }
                expired.map(|s| (s, guard.take().unwrap()))
            };
            let Some((state, cur)) = evt else {
                continue;
            };
            let gen = st.pending_gen.fetch_add(1, Ordering::SeqCst) + 1;
            log::log(format!(
                "pending clipboard cleared: {state} ({} chars)",
                cur.chars
            ));
            let view = pending_view(state, &cur);
            update_copied_chip(&app, &view);
            refresh_tray_pending(&app);
            hide_copied_chip_after(&app, if state == "replaced" { 1100 } else { 500 }, gen);
        });
}

#[tauri::command]
fn send_combo(kind: String) -> Result<(), String> {
    let vk = match kind.as_str() {
        "copy" => win::VK_C,
        "cut" => win::VK_X,
        "paste" => win::VK_V,
        "select_all" => win::VK_A,
        _ => return Err(format!("unknown combo: {kind}")),
    };
    win::send_ctrl(vk);
    Ok(())
}

#[tauri::command]
fn paste_text(text: String) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(25));
    win::send_ctrl(win::VK_V);
    Ok(())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:")) {
        return Err("unsupported url scheme".into());
    }
    open::that(url).map_err(|e| e.to_string())
}

/// Windows Credential Manager entry for the custom translation API key.
const TRANSLATE_KEY_CRED: &str = "PopDock:translate_api_key";

/// Store (or clear, with an empty string) the custom translation API key in
/// Windows Credential Manager. Returns whether a key is stored afterwards.
#[tauri::command]
fn set_translate_key(key: String) -> Result<bool, String> {
    let k = key.trim();
    if k.is_empty() {
        secret::delete(TRANSLATE_KEY_CRED)?;
        log::log("translate: api key cleared");
        return Ok(false);
    }
    secret::set(TRANSLATE_KEY_CRED, k)?;
    log::log("translate: api key saved to credential manager");
    Ok(true)
}

#[tauri::command]
fn has_translate_key() -> bool {
    secret::get(TRANSLATE_KEY_CRED).is_some()
}

/// Translate the selection for the in-place bubble. Runs the HTTP request on
/// a blocking thread so the UI stays responsive; the text is only sent to
/// the configured provider for this single request.
#[tauri::command]
async fn translate_selection(
    app: AppHandle,
    text: String,
) -> Result<translate::TranslateResult, String> {
    let cfg = {
        let st = app.state::<AppState>();
        let c = st.config.lock().unwrap().clone();
        c
    };
    let key = if cfg.translate_provider == "auto" {
        None
    } else {
        secret::get(TRANSLATE_KEY_CRED)
    };
    log::log(format!(
        "translate_selection: {} chars provider={} target={}",
        text.chars().count(),
        cfg.translate_provider,
        cfg.translate_target
    ));
    let res = tauri::async_runtime::spawn_blocking(move || {
        translate::translate(&cfg, &text, key.as_deref())
    })
    .await
    .map_err(|e| format!("翻译线程异常：{e}"))?;
    match &res {
        Ok(r) => log::log(format!(
            "translate ok: provider={} {} -> {} ({} chars)",
            r.provider_id,
            r.source,
            r.target_lang,
            r.text.chars().count()
        )),
        Err(e) => log::log(format!("translate failed: {e}")),
    }
    res
}

// ---------------------------------------------------------------------------
// AI actions (OpenAI-compatible API / local CLI / ACP agent)
// ---------------------------------------------------------------------------

/// Windows Credential Manager entry for the AI API key.
const AI_KEY_CRED: &str = "PopDock:ai_api_key";
/// The AI request currently in flight (request id + cancel flag).
static AI_ACTIVE: Mutex<Option<(String, Arc<AtomicBool>)>> = Mutex::new(None);

/// Store (or clear, with an empty string) the AI API key in Windows
/// Credential Manager. Returns whether a key is stored afterwards.
#[tauri::command]
fn set_ai_key(key: String) -> Result<bool, String> {
    let k = key.trim();
    if k.is_empty() {
        secret::delete(AI_KEY_CRED)?;
        log::log("ai: api key cleared");
        return Ok(false);
    }
    secret::set(AI_KEY_CRED, k)?;
    log::log("ai: api key saved to credential manager");
    Ok(true)
}

#[tauri::command]
fn has_ai_key() -> bool {
    secret::get(AI_KEY_CRED).is_some()
}

/// Run an AI action for the selection. Streams deltas to the bar window via
/// the `ai-delta` event; the selected text is only sent to the configured
/// provider for this single request.
#[tauri::command]
async fn ai_run(
    app: AppHandle,
    request_id: String,
    preset_id: String,
    text: String,
) -> Result<ai::AiResult, String> {
    let cfg = {
        let st = app.state::<AppState>();
        let c = st.config.lock().unwrap().clone();
        c
    };
    let preset = cfg
        .ai_presets
        .iter()
        .find(|p| p.id == preset_id)
        .cloned()
        .ok_or_else(|| "未找到对应的 AI 动作，可能已在设置中删除".to_string())?;
    let key = secret::get(AI_KEY_CRED);
    let cancel = Arc::new(AtomicBool::new(false));
    *AI_ACTIVE.lock().unwrap() = Some((request_id.clone(), cancel.clone()));
    log::log(format!(
        "ai_run: req={request_id} preset={} ({}) provider={} text={} chars",
        preset.id,
        preset.name,
        cfg.ai_provider,
        text.chars().count()
    ));
    let bar_app = app.clone();
    let delta_req = request_id.clone();
    let cancel_thread = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |d: &str| {
            let _ = bar_app.emit_to(
                "bar",
                "ai-delta",
                ai::AiDelta {
                    request_id: delta_req.clone(),
                    delta: d.to_string(),
                },
            );
        };
        ai::run(ai::RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: &text,
            key: key.as_deref(),
            cancel: &cancel_thread,
            on_delta: &mut emit,
        })
    })
    .await
    .map_err(|e| format!("AI 线程异常：{e}"))?;
    {
        let mut g = AI_ACTIVE.lock().unwrap();
        if g.as_ref().map(|(id, _)| id == &request_id).unwrap_or(false) {
            *g = None;
        }
    }
    match &res {
        Ok(r) => log::log(format!(
            "ai ok: provider={} preset={} ({} chars, {} ms)",
            r.provider_id,
            r.preset_id,
            r.text.chars().count(),
            r.elapsed_ms
        )),
        Err(e) => log::log(format!("ai failed: {e}")),
    }
    res
}

/// Signal the running AI request (when its id matches, or any request when
/// `request_id` is None) to stop. Returns whether a request was flagged.
pub(crate) fn cancel_active_ai(request_id: Option<&str>) -> bool {
    let g = AI_ACTIVE.lock().unwrap();
    if let Some((id, flag)) = g.as_ref() {
        if request_id.map(|r| r == id).unwrap_or(true) {
            flag.store(true, Ordering::SeqCst);
            log::log(format!("ai_cancel requested for {id}"));
            return true;
        }
    }
    false
}

#[tauri::command]
fn ai_cancel(request_id: Option<String>) {
    cancel_active_ai(request_id.as_deref());
}

/// Settings "测试连接": sends a tiny prompt with the given (possibly unsaved)
/// configuration and API key, falling back to the saved ones when omitted.
#[tauri::command]
async fn ai_test(
    app: AppHandle,
    config: Option<Config>,
    key: Option<String>,
) -> Result<String, String> {
    let cfg = match config {
        Some(c) => c,
        None => {
            let st = app.state::<AppState>();
            let c = st.config.lock().unwrap().clone();
            c
        }
    };
    let typed = key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string);
    let effective_key = typed.or_else(|| secret::get(AI_KEY_CRED));
    log::log(format!(
        "ai_test: provider={} model={} key={}",
        cfg.ai_provider,
        cfg.ai_model,
        if effective_key.is_some() { "yes" } else { "no" }
    ));
    let res = tauri::async_runtime::spawn_blocking(move || ai::test(&cfg, effective_key.as_deref()))
        .await
        .map_err(|e| format!("AI 线程异常：{e}"))?;
    match &res {
        Ok(t) => log::log(format!("ai_test ok: {t}")),
        Err(e) => log::log(format!("ai_test failed: {e}")),
    }
    res
}

/// Settings page "本机检测": scan PATH for known AI CLI / ACP tools so the
/// user can fill the command with one click instead of typing it.
#[tauri::command]
fn ai_detect_tools() -> Vec<ai::DetectedTool> {
    let tools = ai::detect_installed_tools();
    log::log(format!(
        "ai_detect_tools: {} found ({})",
        tools.len(),
        tools
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    tools
}

/// Settings page "选择模型": enumerate the models offered by the executable in
/// the current CLI command (`agy models`, `ollama list`). Runs on a worker
/// thread because `agy` needs tens of seconds for its first fetch.
#[tauri::command]
async fn ai_list_models(command: String) -> Result<Vec<ai::DetectedModel>, String> {
    let exe = ai::split_command_line(&command)
        .ok()
        .and_then(|parts| parts.first().cloned())
        .filter(|e| !e.trim().is_empty())
        .ok_or_else(|| "命令还没有填写，先填好本地 CLI 命令再获取模型列表".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let models = ai::list_models_for(&exe);
        log::log(format!("ai_list_models: exe={exe} n={}", models.len()));
        models
    })
    .await
    .map_err(|e| format!("获取模型列表的线程异常：{e}"))
}

/// Expand `%VAR%` segments against the process environment.
pub(crate) fn expand_env_vars(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(val) if !val.is_empty() => out.push_str(&val),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Reveal a file / folder path in Explorer. Directories open directly; files
/// are selected inside their parent folder.
#[tauri::command]
fn open_in_folder(path: String) -> Result<(), String> {
    let expanded = expand_env_vars(path.trim()).replace('/', "\\");
    let expanded = expanded.trim().to_string();
    if expanded.is_empty() {
        return Err("路径为空".into());
    }
    let p = std::path::Path::new(&expanded);
    if !p.exists() {
        return Err(format!("路径不存在：{expanded}"));
    }
    let mut cmd = std::process::Command::new("explorer.exe");
    if p.is_file() {
        cmd.arg(format!("/select,{expanded}"));
    } else {
        cmd.arg(&expanded);
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn speak(text: String) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(());
    }
    let mut path = std::env::temp_dir();
    path.push("popdock_tts.txt");
    std::fs::write(&path, &text).map_err(|e| e.to_string())?;

    let ps_path = path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $t = Get-Content -Raw -Encoding UTF8 -LiteralPath '{ps_path}'; $s.Speak($t)"
    );

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

// --- sticky notes (pins) ----------------------------------------------------

fn pins_file(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .map(|d| d.join("pins.json"))
        .unwrap_or_else(|_| PathBuf::from("pins.json"))
}

fn load_pin_records(app: &AppHandle) -> Vec<PinRecord> {
    match std::fs::read_to_string(pins_file(app)) {
        Ok(s) => serde_json::from_str::<Vec<PinRecord>>(&s).unwrap_or_else(|e| {
            log::log(format!("pins.json parse failed: {e}"));
            Vec::new()
        }),
        Err(_) => Vec::new(),
    }
}

fn save_pin_records(app: &AppHandle, records: &[PinRecord]) {
    let path = pins_file(app);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match serde_json::to_string_pretty(records) {
        Ok(data) => {
            if let Err(e) = std::fs::write(&path, data) {
                log::log(format!("pin save failed: {e}"));
            }
        }
        Err(e) => log::log(format!("pin serialize failed: {e}")),
    }
}

fn persist_pins(app: &AppHandle) {
    let records = app.state::<AppState>().pin_records.lock().unwrap().clone();
    save_pin_records(app, &records);
}

fn label_id(label: &str) -> Option<u64> {
    label.strip_prefix("pin-")?.parse::<u64>().ok()
}

static PIN_MOVE_GEN: AtomicU64 = AtomicU64::new(0);
static PIN_SAVE_PENDING: AtomicBool = AtomicBool::new(false);

/// Debounced save while a pin is being dragged (Moved fires per frame).
fn schedule_pin_save(app: AppHandle) {
    PIN_MOVE_GEN.fetch_add(1, Ordering::SeqCst);
    if PIN_SAVE_PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::spawn(move || loop {
        let gen = PIN_MOVE_GEN.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(350));
        if PIN_MOVE_GEN.load(Ordering::SeqCst) != gen {
            continue;
        }
        persist_pins(&app);
        if PIN_MOVE_GEN.load(Ordering::SeqCst) == gen {
            PIN_SAVE_PENDING.store(false, Ordering::SeqCst);
            break;
        }
    });
}

enum PinPlacement {
    Cursor,
    Saved(i32, i32),
}

fn create_pin_window(
    app: &AppHandle,
    id: u64,
    text: String,
    placement: PinPlacement,
    focus: bool,
) -> Result<(), String> {
    let label = format!("pin-{id}");
    app.state::<AppState>()
        .pins
        .lock()
        .unwrap()
        .insert(label.clone(), text);

    let url = tauri::WebviewUrl::App(format!("pin.html?label={label}").into());
    let w = tauri::WebviewWindowBuilder::new(app, &label, url)
        .title("PopDock 贴纸")
        .inner_size(320.0, 240.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .focused(focus)
        .on_page_load(|_wv, payload| {
            log::log(format!(
                "pin page load: {:?} {}",
                payload.event(),
                payload.url()
            ));
        })
        .build()
        .map_err(|e| {
            app.state::<AppState>()
                .pins
                .lock()
                .unwrap()
                .remove(&label);
            format!("创建贴纸窗口失败：{e}")
        })?;

    let scale = w.scale_factor().unwrap_or(1.0);
    let ww = (320.0 * scale).round() as i32;
    let wh = (240.0 * scale).round() as i32;
    let (want_x, want_y) = match placement {
        PinPlacement::Cursor => {
            let st = app.state::<AppState>();
            let cx = st.shared.cursor_x.load(Ordering::SeqCst);
            let cy = st.shared.cursor_y.load(Ordering::SeqCst);
            let gap = (16.0 * scale).round() as i32;
            (cx + gap, cy + gap)
        }
        PinPlacement::Saved(x, y) => (x, y),
    };
    // Clamp into the nearest monitor's work area (also heals saved positions
    // after a monitor layout change).
    let work = win::work_area_for_point(want_x + ww / 2, want_y + wh / 2);
    let x = want_x.clamp(work.left, (work.right - ww).max(work.left));
    let y = want_y.clamp(work.top, (work.bottom - wh).max(work.top));
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    log::log(format!("pin created {label} at ({x},{y})"));
    Ok(())
}

fn update_pin_record_position(app: &AppHandle, id: u64, x: i32, y: i32) {
    let st = app.state::<AppState>();
    let mut recs = st.pin_records.lock().unwrap();
    if let Some(r) = recs.iter_mut().find(|r| r.id == id) {
        r.x = x;
        r.y = y;
    }
}

/// Pin a piece of text on screen as a small always-on-top sticky card.
#[tauri::command]
async fn pin_text(app: AppHandle, state: State<'_, AppState>, text: String) -> Result<(), String> {
    let text = text.trim_end().to_string();
    if text.is_empty() {
        return Err("没有可贴出的文字".into());
    }
    let id = state.pin_seq.fetch_add(1, Ordering::SeqCst) + 1;
    state.pin_records.lock().unwrap().push(PinRecord {
        id,
        text: text.clone(),
        x: 0,
        y: 0,
        font_size: default_pin_font(),
        opacity: default_pin_opacity(),
    });
    if let Err(e) = create_pin_window(&app, id, text, PinPlacement::Cursor, true) {
        state.pin_records.lock().unwrap().retain(|r| r.id != id);
        return Err(e);
    }
    if let Some(w) = app.get_webview_window(&format!("pin-{id}")) {
        if let Ok(pos) = w.outer_position() {
            update_pin_record_position(&app, id, pos.x, pos.y);
        }
    }
    persist_pins(&app);
    Ok(())
}

/// Restore sticky notes saved from a previous session.
fn restore_pins(app: &AppHandle) {
    let records = load_pin_records(app);
    if records.is_empty() {
        return;
    }
    {
        let st = app.state::<AppState>();
        let max_id = records.iter().map(|r| r.id).max().unwrap_or(0);
        st.pin_seq.store(max_id, Ordering::SeqCst);
        st.pin_records.lock().unwrap().extend(records.iter().cloned());
    }
    for rec in records {
        if let Err(e) = create_pin_window(
            app,
            rec.id,
            rec.text.clone(),
            PinPlacement::Saved(rec.x, rec.y),
            false,
        ) {
            log::log(format!("restore pin-{} failed: {e}", rec.id));
        }
    }
    log::log("pins restored from pins.json");
}

#[tauri::command]
fn get_pin_text(state: State<'_, AppState>, label: String) -> Result<String, String> {
    state
        .pins
        .lock()
        .unwrap()
        .get(&label)
        .cloned()
        .ok_or_else(|| "贴纸内容不存在".to_string())
}

#[derive(Serialize)]
struct PinMeta {
    font_size: u32,
    opacity: u32,
}

#[tauri::command]
fn get_pin_meta(state: State<'_, AppState>, label: String) -> PinMeta {
    let fallback = PinMeta {
        font_size: default_pin_font(),
        opacity: default_pin_opacity(),
    };
    let Some(id) = label_id(&label) else {
        return fallback;
    };
    let recs = state.pin_records.lock().unwrap();
    match recs.iter().find(|r| r.id == id) {
        Some(r) => PinMeta {
            font_size: r.font_size,
            opacity: r.opacity,
        },
        None => fallback,
    }
}

#[tauri::command]
fn update_pin_text(
    app: AppHandle,
    state: State<'_, AppState>,
    label: String,
    text: String,
) -> Result<(), String> {
    let text = text.trim_end().to_string();
    if text.trim().is_empty() {
        return Err("贴纸内容不能为空".into());
    }
    state.pins.lock().unwrap().insert(label.clone(), text.clone());
    if let Some(id) = label_id(&label) {
        let mut recs = state.pin_records.lock().unwrap();
        if let Some(r) = recs.iter_mut().find(|r| r.id == id) {
            r.text = text;
        }
    }
    persist_pins(&app);
    Ok(())
}

#[tauri::command]
fn update_pin_style(
    app: AppHandle,
    state: State<'_, AppState>,
    label: String,
    font_size: u32,
    opacity: u32,
) -> Result<(), String> {
    let font_size = font_size.clamp(11, 24);
    let opacity = opacity.clamp(50, 100);
    if let Some(id) = label_id(&label) {
        let mut recs = state.pin_records.lock().unwrap();
        if let Some(r) = recs.iter_mut().find(|r| r.id == id) {
            r.font_size = font_size;
            r.opacity = opacity;
        }
    }
    persist_pins(&app);
    Ok(())
}

#[tauri::command]
async fn close_pin(app: AppHandle, state: State<'_, AppState>, label: String) -> Result<(), String> {
    if !label.starts_with("pin-") {
        return Ok(());
    }
    state.pins.lock().unwrap().remove(&label);
    if let Some(id) = label_id(&label) {
        state.pin_records.lock().unwrap().retain(|r| r.id != id);
    }
    persist_pins(&app);
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.close();
    }
    Ok(())
}

fn close_all_pins_now(app: &AppHandle) {
    {
        let st = app.state::<AppState>();
        st.pin_records.lock().unwrap().clear();
        st.pins.lock().unwrap().clear();
    }
    persist_pins(app);
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|l| l.starts_with("pin-"))
        .cloned()
        .collect();
    for l in labels {
        if let Some(w) = app.get_webview_window(&l) {
            let _ = w.close();
        }
    }
    log::log("all pins closed");
}

#[tauri::command]
fn close_all_pins(app: AppHandle) {
    close_all_pins_now(&app);
}

#[tauri::command]
async fn resize_pin(
    app: AppHandle,
    label: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let w = app
        .get_webview_window(&label)
        .ok_or_else(|| "pin window not found".to_string())?;
    let scale = w.scale_factor().map_err(|e| e.to_string())?;
    let pw = (width * scale).round().max(1.0) as u32;
    let ph = (height * scale).round().max(1.0) as u32;
    w.set_size(tauri::PhysicalSize::new(pw, ph))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_pin_drag(app: AppHandle, label: String) -> Result<(), String> {
    let w = app
        .get_webview_window(&label)
        .ok_or_else(|| "pin window not found".to_string())?;
    w.start_dragging().map_err(|e| e.to_string())
}

// --- self update -----------------------------------------------------------

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<update::UpdateInfo, String> {
    let info = tauri::async_runtime::spawn_blocking(update::fetch_latest)
        .await
        .map_err(|e| e.to_string())??;
    let st = app.state::<update::UpdateState>();
    *st.cached.lock().unwrap() = Some(info.clone());
    log::log(format!(
        "update check: current={} latest={} has_update={}",
        info.current_version, info.latest_version, info.has_update
    ));
    Ok(info)
}

#[tauri::command]
fn get_update_status(state: State<'_, update::UpdateState>) -> Option<update::UpdateInfo> {
    state.cached.lock().unwrap().clone()
}

#[tauri::command]
async fn download_update(
    app: AppHandle,
    url: String,
    file_name: String,
) -> Result<String, String> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app2.state::<update::UpdateState>();
        update::download(&app2, &st, &url, &file_name).map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel_update(state: State<'_, update::UpdateState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn install_update(app: AppHandle, path: String) -> Result<(), String> {
    update::install(&app, &path)
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// --- history ---------------------------------------------------------------

#[tauri::command]
fn history_add(
    app: AppHandle,
    kind: String,
    text: String,
    url: Option<String>,
) -> Result<(), String> {
    history::add(&app, &kind, &text, url.as_deref())
}

#[tauri::command]
fn history_list(app: AppHandle) -> Vec<history::Entry> {
    history::list(&app)
}

#[tauri::command]
fn history_delete(app: AppHandle, id: u64) {
    history::delete(&app, id);
}

#[tauri::command]
fn history_clear(app: AppHandle) {
    history::clear(&app);
}

#[tauri::command]
fn history_dir(app: AppHandle) -> String {
    history::dir_string(&app)
}

#[tauri::command]
fn history_open_dir(app: AppHandle) -> Result<(), String> {
    history::open_dir(&app)
}

#[tauri::command]
fn read_clipboard() -> Result<String, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.get_text().map_err(|e| e.to_string())
}

#[tauri::command]
fn history_default_dir() -> String {
    let cfg = Config {
        history_dir: String::new(),
        ..Config::default()
    };
    history::resolve_dir(&cfg).to_string_lossy().to_string()
}

/// Native folder picker (PowerShell FolderBrowserDialog) used by the settings
/// page to pick a custom history directory. Returns `None` when cancelled.
#[tauri::command]
async fn pick_folder(initial: Option<String>) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let start = initial.unwrap_or_default().replace('\'', "''");
        let owner = unsafe { win::GetForegroundWindow() };
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = '选择 PopDock 历史记录存储目录'; \
             $d.ShowNewFolderButton = $true; \
             if ('{start}' -ne '' -and (Test-Path -LiteralPath '{start}')) {{ $d.SelectedPath = '{start}' }}; \
             $owner = New-Object System.Windows.Forms.NativeWindow; \
             if ({owner} -ne 0) {{ $owner.AssignHandle([IntPtr]{owner}) }}; \
             $res = if ({owner} -ne 0) {{ $d.ShowDialog($owner) }} else {{ $d.ShowDialog() }}; \
             if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
        );
        let mut cmd = std::process::Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-STA",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let out = cmd
            .output()
            .map_err(|e| format!("无法启动目录选择器：{e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "目录选择器异常退出".to_string()
            } else {
                err
            });
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Open (or lazily create) the settings window, optionally landing on a tab.
fn open_settings_tab(app: &AppHandle, tab: Option<&str>) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Some(t) = tab {
            let _ = w.emit("open-tab", t);
        }
        log::log("settings window focused");
        return;
    }
    let url = match tab {
        Some(t) => tauri::WebviewUrl::App(format!("settings.html?tab={t}").into()),
        None => tauri::WebviewUrl::App("settings.html".into()),
    };
    match tauri::WebviewWindowBuilder::new(app, "settings", url)
        .title("PopDock 设置")
        .inner_size(860.0, 760.0)
        .min_inner_size(640.0, 480.0)
        .center()
        .build()
    {
        Ok(w) => {
            let _ = w.set_focus();
            log::log("settings window created");
        }
        Err(e) => log::log(format!("failed to create settings window: {e}")),
    }
}

fn open_settings(app: &AppHandle) {
    open_settings_tab(app, None);
}

#[tauri::command]
fn show_settings(app: AppHandle) {
    open_settings(&app);
}

/// Show the first-run onboarding window (recreated each time it is opened).
fn focus_onboarding_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // The click that opened the window can re-activate the caller right
        // after creation; grab focus once that has settled.
        std::thread::sleep(std::time::Duration::from_millis(320));
        if let Some(w) = app.get_webview_window("onboarding") {
            let _ = w.set_focus();
            if let Ok(h) = w.hwnd() {
                win::force_foreground(h.0 as win::HWND);
            }
        }
    });
}

fn show_onboarding_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("onboarding") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Ok(h) = w.hwnd() {
            win::force_foreground(h.0 as win::HWND);
        }
        focus_onboarding_later(app);
        return;
    }
    match tauri::WebviewWindowBuilder::new(
        app,
        "onboarding",
        tauri::WebviewUrl::App("onboarding.html".into()),
    )
    .title("欢迎使用 PopDock")
    .inner_size(640.0, 640.0)
    .resizable(false)
    .maximizable(false)
    .always_on_top(true)
    .center()
    .build()
    {
        Ok(w) => {
            let _ = w.set_focus();
            if let Ok(h) = w.hwnd() {
                win::force_foreground(h.0 as win::HWND);
            }
            log::log("onboarding window created");
            focus_onboarding_later(app);
        }
        Err(e) => log::log(format!("failed to create onboarding window: {e}")),
    }
}

#[tauri::command]
async fn open_onboarding(app: AppHandle) {
    // Must not run on the main thread: building a WebView2 window inside a
    // synchronous command deadlocks the event loop when reopened from Settings.
    show_onboarding_window(&app);
}

#[tauri::command]
fn complete_onboarding(app: AppHandle, state: State<'_, AppState>) {
    {
        let mut cfg = state.config.lock().unwrap();
        if !cfg.onboarding_done {
            cfg.onboarding_done = true;
            if let Err(e) = config::save(&app, &cfg) {
                log::log(format!("save onboarding_done failed: {e}"));
            }
        }
    }
    if let Some(w) = app.get_webview_window("onboarding") {
        let _ = w.close();
    }
}

/// Build the tray context menu from the current state.
fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let paused = app.state::<AppState>().suspended.load(Ordering::SeqCst);
    let autostart = app.state::<AppState>().config.lock().unwrap().autostart;
    let history_item = MenuItem::with_id(app, "history", "历史记录…", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let pause_item =
        CheckMenuItem::with_id(app, "pause", "暂停划词", true, paused, None::<&str>)?;
    let autostart_item =
        CheckMenuItem::with_id(app, "autostart", "开机自启", true, autostart, None::<&str>)?;
    let close_pins_item =
        MenuItem::with_id(app, "close_pins", "关闭全部贴纸", true, None::<&str>)?;
    let check_update_item =
        MenuItem::with_id(app, "check_update", "检查更新…", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 PopDock", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[
            &history_item,
            &settings_item,
            &sep1,
            &pause_item,
            &autostart_item,
            &close_pins_item,
            &check_update_item,
            &sep2,
            &quit_item,
        ],
    )
}

fn refresh_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("popdock") else {
        return;
    };
    match build_tray_menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(e) => log::log(format!("rebuild tray menu failed: {e}")),
    }
    let tip = tray_tooltip(app);
    let _ = tray.set_tooltip(Some(tip));
}

/// Status line shown when hovering the tray icon.
fn tray_tooltip(app: &AppHandle) -> String {
    let st = app.state::<AppState>();
    if st.suspended.load(Ordering::SeqCst) {
        return "PopDock — 已暂停划词（右键恢复）".into();
    }
    let pending = st.pending.lock().unwrap().as_ref().map(|p| (p.kind.clone(), p.chars));
    if let Some((kind, chars)) = pending {
        let verb = if kind == "cut" { "已剪切" } else { "已复制" };
        return format!("PopDock — {verb} {chars} 字 · 尚未粘贴");
    }
    "PopDock — 选中文字唤出动作栏".into()
}

/// Swap the tray icon to its "pending paste" badge variant (or back).
fn set_tray_badge(app: &AppHandle, on: bool) {
    let Some(tray) = app.tray_by_id("popdock") else {
        return;
    };
    if on {
        match tauri::image::Image::from_bytes(include_bytes!("../icons/tray-copied.png")) {
            Ok(img) => {
                let _ = tray.set_icon(Some(img));
            }
            Err(e) => log::log(format!("tray badge icon failed: {e}")),
        }
    } else if let Some(icon) = app.default_window_icon().cloned() {
        let _ = tray.set_icon(Some(icon));
    }
}

/// Refresh the tray badge + tooltip after the pending clipboard state changed.
fn refresh_tray_pending(app: &AppHandle) {
    let has_pending = app.state::<AppState>().pending.lock().unwrap().is_some();
    set_tray_badge(app, has_pending);
    if let Some(tray) = app.tray_by_id("popdock") {
        let _ = tray.set_tooltip(Some(tray_tooltip(app)));
    }
}

/// Open (or lazily create) the history panel window.
fn open_history(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("history") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        log::log("history window focused");
        return;
    }
    match tauri::WebviewWindowBuilder::new(
        app,
        "history",
        tauri::WebviewUrl::App("history.html".into()),
    )
    .title("PopDock 历史记录")
    .inner_size(920.0, 720.0)
    .min_inner_size(680.0, 480.0)
    .center()
    .build()
    {
        Ok(w) => {
            let _ = w.set_focus();
            log::log("history window created");
        }
        Err(e) => log::log(format!("failed to create history window: {e}")),
    }
}

#[tauri::command]
async fn show_history(app: AppHandle) {
    open_history(&app);
}

// ---------------------------------------------------------------------------
// App entry
// ---------------------------------------------------------------------------

pub fn run() {
    log::init();
    log::log(format!("starting PopDock {}", env!("CARGO_PKG_VERSION")));

    // Watchdog: WebView2 initialization blocks on the main thread before
    // `setup` runs. If that ever takes abnormally long, leave a hint in the log.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        if !SETUP_DONE.load(Ordering::SeqCst) {
            log::log(
                "WARNING: startup still blocked after 8s — WebView2 initialization did not finish. \
                 If PopDock was started from a sandboxed/automation terminal, launch it normally from Explorer instead.",
            );
        }
    });

    tauri::Builder::default()
        // Single instance must be the first plugin registered: any further
        // launch only hands its args over and exits immediately, so
        // double-clicking the shortcut or tray icon never spawns duplicate
        // tray icons / background processes.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            log::log("second instance launched — focusing existing settings window");
            open_settings(app);
        }))
        .setup(|app| {
            log::log("setup: enter");
            let handle = app.handle().clone();
            let cfg = config::load(&handle);
            log::log("setup: config loaded");

            // Create the bar window programmatically (instead of via
            // tauri.conf.json) so we can log page loads and creation errors.
            let bar = tauri::WebviewWindowBuilder::new(
                app,
                "bar",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("PopDock Bar")
            .inner_size(520.0, 120.0)
            .visible(false)
            .focused(false)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .closable(false)
            .shadow(false)
            .on_page_load(|_wv, payload| {
                log::log(format!(
                    "bar page load: {:?} {}",
                    payload.event(),
                    payload.url()
                ));
            })
            .build()?;
            log::log("bar window built");

            let hwnd = bar.hwnd()?.0 as win::HWND;
            let before = win::ex_style(hwnd);
            win::make_bar_window(hwnd);
            log::log(format!(
                "bar hwnd=0x{hwnd:X} ex before=0x{before:X} after=0x{:X}",
                win::ex_style(hwnd)
            ));

            // Register shared state before creating more webviews: the bar
            // page loads asynchronously and calls `get_config` right away, so
            // state must be managed before it can possibly ask for it.
            let shared = Arc::new(Shared::new(hwnd));
            let auto_check_update = cfg.auto_check_update;
            let onboarding_needed = !cfg.onboarding_done;
            let autostart_enabled = cfg.autostart;
            let cfg_for_history = cfg.clone();
            app.manage(AppState {
                config: Mutex::new(cfg),
                shared: shared.clone(),
                pins: Mutex::new(HashMap::new()),
                pin_records: Mutex::new(Vec::new()),
                pin_seq: AtomicU64::new(0),
                suspended: AtomicBool::new(false),
                // Start with an unset dir so the first sync() loads the existing
                // history.json instead of overwriting it with an empty list.
                history: Mutex::new(history::HistoryStore::new(std::path::PathBuf::new())),
                pending: Mutex::new(None),
                pending_gen: AtomicU64::new(0),
            });
            app.manage(update::UpdateState::default());

            // The "copied" chip window: non-activating, borderless, created
            // once and shown at the bottom-right corner after a copy.
            let copied = tauri::WebviewWindowBuilder::new(
                app,
                "copied",
                tauri::WebviewUrl::App("copied.html".into()),
            )
            .title("PopDock Copied")
            .inner_size(COPIED_W, COPIED_H)
            .visible(false)
            .focused(false)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .closable(false)
            .shadow(false)
            .on_page_load(|_wv, payload| {
                log::log(format!(
                    "copied page load: {:?} {}",
                    payload.event(),
                    payload.url()
                ));
            })
            .build()?;
            if let Ok(h) = copied.hwnd() {
                win::make_bar_window(h.0 as win::HWND);
                log::log("copied window built");
            }

            let _ = history::sync(&handle, &cfg_for_history);
            autostart::sync(autostart_enabled);
            restore_pins(&handle);

            // Tray icon + menu
            let menu = build_tray_menu(&handle)?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("missing app icon")?;

            match TrayIconBuilder::with_id("popdock")
                .icon(icon)
                .tooltip("PopDock — 选中文字唤出动作栏")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "history" => open_history(app),
                    "settings" => open_settings(app),
                    "pause" => {
                        let st = app.state::<AppState>();
                        let now = !st.suspended.load(Ordering::SeqCst);
                        st.suspended.store(now, Ordering::SeqCst);
                        if now {
                            st.shared.hide();
                        }
                        log::log(format!("pause toggled: {now}"));
                        refresh_tray_menu(app);
                    }
                    "autostart" => {
                        let new_val = {
                            let st = app.state::<AppState>();
                            let mut cfg = st.config.lock().unwrap();
                            let v = !cfg.autostart;
                            cfg.autostart = v;
                            if let Err(e) = config::save(app, &cfg) {
                                log::log(format!("save autostart config failed: {e}"));
                            }
                            v
                        };
                        if let Err(e) = autostart::apply(new_val) {
                            log::log(format!("autostart apply failed: {e}"));
                        }
                        let _ = app.emit("config-changed", ());
                        refresh_tray_menu(app);
                    }
                    "close_pins" => close_all_pins_now(app),
                    "check_update" => open_settings_tab(app, Some("update")),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_settings(tray.app_handle());
                    }
                })
                .build(app)
            {
                Ok(_) => log::log("tray icon built"),
                Err(e) => log::log(format!("tray icon build FAILED: {e}")),
            }

            // Background update check shortly after launch (result is cached
            // for the settings page and logged).
            if auto_check_update {
                let h = handle.clone();
                let _ = std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    match update::fetch_latest() {
                        Ok(info) => {
                            log::log(format!(
                                "auto update check: current={} latest={} has_update={}",
                                info.current_version, info.latest_version, info.has_update
                            ));
                            if info.has_update {
                                if let Some(w) = h.get_webview_window("settings") {
                                    let _ = w.emit("update-available", &info);
                                }
                                if let Some(tray) = h.tray_by_id("popdock") {
                                    let _ = tray.set_tooltip(Some(format!(
                                        "PopDock — 发现新版本 v{}，点击打开设置更新",
                                        info.latest_version
                                    )));
                                }
                            }
                            let st = h.state::<update::UpdateState>();
                            *st.cached.lock().unwrap() = Some(info);
                        }
                        Err(e) => log::log(format!("auto update check failed: {e}")),
                    }
                });
            }

            // Some window managers reset extended styles after the window is
            // first shown; verify a moment later.
            let check_shared = shared.clone();
            let _ = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                log::log(format!(
                    "bar ex after 1.5s=0x{:X}",
                    win::ex_style(check_shared.hwnd)
                ));
            });

            // Periodic history cleanup (retention days / max entries).
            {
                let h = handle.clone();
                let _ = std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(1800));
                    let cfg = {
                        let st = h.state::<AppState>();
                        let c = st.config.lock().unwrap().clone();
                        c
                    };
                    let _ = history::sync(&h, &cfg);
                });
            }

            start_pending_watcher(handle.clone());

            let open_settings_on_start = std::env::args().any(|a| a == "--settings");
            let open_history_on_start = std::env::args().any(|a| a == "--history");
            hook::start(handle.clone(), shared);
            SETUP_DONE.store(true, Ordering::SeqCst);
            log::log("setup complete");
            if open_settings_on_start {
                open_settings(&handle);
            }
            if open_history_on_start {
                open_history(&handle);
            }
            if onboarding_needed && !open_settings_on_start && !open_history_on_start {
                show_onboarding_window(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label();
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Closing the settings / history windows hides them; the app
                // lives in the tray.
                if label == "settings" || label == "history" {
                    api.prevent_close();
                    let _ = window.hide();
                }
                if label == "onboarding" {
                    let st = window.state::<AppState>();
                    let mut cfg = st.config.lock().unwrap();
                    if !cfg.onboarding_done {
                        cfg.onboarding_done = true;
                        let app = window.app_handle();
                        if let Err(e) = config::save(app, &cfg) {
                            log::log(format!("save onboarding_done failed: {e}"));
                        }
                    }
                }
            }
            if label.starts_with("pin-") {
                match event {
                    WindowEvent::Moved(pos) => {
                        if let Some(id) = label_id(label) {
                            let st = window.state::<AppState>();
                            {
                                let mut recs = st.pin_records.lock().unwrap();
                                if let Some(r) = recs.iter_mut().find(|r| r.id == id) {
                                    r.x = pos.x;
                                    r.y = pos.y;
                                }
                            }
                            schedule_pin_save(window.app_handle().clone());
                        }
                    }
                    WindowEvent::Destroyed => {
                        let st = window.state::<AppState>();
                        st.pins.lock().unwrap().remove(label);
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            debug_log,
            kb_nav_off,
            position_bar,
            hide_bar,
            copy_text,
            clipboard_pending,
            pending_recopy,
            pending_dismiss,
            send_combo,
            paste_text,
            open_url,
            open_in_folder,
            translate_selection,
            set_translate_key,
            has_translate_key,
            ai_run,
            ai_cancel,
            ai_test,
            ai_detect_tools,
            ai_list_models,
            set_ai_key,
            has_ai_key,
            speak,
            show_settings,
            show_history,
            history_add,
            history_list,
            history_delete,
            history_clear,
            history_dir,
            history_open_dir,
            history_default_dir,
            read_clipboard,
            pick_folder,
            pin_text,
            get_pin_text,
            get_pin_meta,
            update_pin_text,
            update_pin_style,
            close_pin,
            close_all_pins,
            resize_pin,
            start_pin_drag,
            open_onboarding,
            complete_onboarding,
            check_update,
            get_update_status,
            download_update,
            cancel_update,
            install_update,
            get_app_version
        ])
        .run(tauri::generate_context!())
        .expect("error while running PopDock");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(state: &str, preview: &str) -> PendingView {
        PendingView {
            state: state.into(),
            kind: "copy".into(),
            chars: 170,
            preview: preview.into(),
        }
    }

    #[test]
    fn full_chip_keeps_current_max_width() {
        let cfg = Config::default();
        let (w, h) = copied_chip_size(&cfg, &view("pending", "opDock 0.9.0 x64…"));
        assert_eq!(h, 60.0);
        assert_eq!(w, 392.0);
        // A longer status message never grows past the current maximum.
        let (w2, _) = copied_chip_size(&cfg, &view("repeat", "opDock 0.9.0 x64…"));
        assert!(w2 <= 392.0);
        // Short previews shrink the chip a little.
        let (w3, _) = copied_chip_size(&cfg, &view("pending", "hi"));
        assert!(w3 < 392.0 && w3 > 200.0);
    }

    #[test]
    fn hiding_every_element_leaves_square_icon_chip() {
        let mut cfg = Config::default();
        cfg.chip_show_label = false;
        cfg.chip_show_chars = false;
        cfg.chip_show_preview = false;
        cfg.chip_show_status = false;
        cfg.chip_show_close = false;
        let (w, h) = copied_chip_size(&cfg, &view("pending", "abc"));
        assert_eq!((w, h), (60.0, 60.0));
        cfg.chip_size = "compact".into();
        let (w, h) = copied_chip_size(&cfg, &view("pasted", "abc"));
        assert_eq!((w, h), (52.0, 52.0));
    }

    #[test]
    fn icon_with_close_is_a_small_pill() {
        let mut cfg = Config::default();
        cfg.chip_show_label = false;
        cfg.chip_show_chars = false;
        cfg.chip_show_preview = false;
        cfg.chip_show_status = false;
        let (w, h) = copied_chip_size(&cfg, &view("pending", ""));
        assert_eq!(h, 60.0);
        assert_eq!(w, 82.0);
    }

    #[test]
    fn compact_is_smaller_than_standard() {
        let mut cfg = Config::default();
        let (w1, h1) = copied_chip_size(&cfg, &view("pending", "opDock 0.9.0 x64…"));
        cfg.chip_size = "compact".into();
        let (w2, h2) = copied_chip_size(&cfg, &view("pending", "opDock 0.9.0 x64…"));
        assert_eq!(h2, 52.0);
        assert!(h2 < h1 && w2 < w1);
    }

    #[test]
    fn env_vars_expand_and_unknown_ones_stay_literal() {
        std::env::set_var("POPDOCK_TEST_DIR", "D:/demo");
        assert_eq!(
            expand_env_vars("%POPDOCK_TEST_DIR%/notes.txt"),
            "D:/demo/notes.txt"
        );
        assert_eq!(expand_env_vars("C:/a%b/c"), "C:/a%b/c");
        assert_eq!(
            expand_env_vars("%POPDOCK_MISSING_VAR_XYZ%/a"),
            "%POPDOCK_MISSING_VAR_XYZ%/a"
        );
    }
}

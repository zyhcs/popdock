mod config;
mod history;
mod hook;
mod log;
mod update;
mod win;

use config::Config;
use hook::Shared;
use serde::Serialize;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

pub struct AppState {
    pub config: Mutex<Config>,
    pub shared: Arc<Shared>,
    /// Text shown by each pinned "sticky" window, keyed by window label.
    pub pins: Mutex<HashMap<String, String>>,
    pub pin_seq: AtomicU64,
    /// Persistent action history.
    pub history: Mutex<history::HistoryStore>,
}

#[derive(Clone, Serialize)]
pub struct SelectionPayload {
    pub text: String,
}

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
    config::save(&app, &config)?;
    *state.config.lock().unwrap() = config.clone();
    let _ = app.emit("config-changed", ());
    // Pick up a changed history directory / retention rule immediately.
    let _ = history::sync(&app, &config);
    log::log("config saved");
    Ok(())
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
    let bar_h = (h - pad_top - pad_bottom).max(1);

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
    state.shared.hide();
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())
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

/// Pin a piece of text on screen as a small always-on-top sticky card.
#[tauri::command]
async fn pin_text(app: AppHandle, state: State<'_, AppState>, text: String) -> Result<(), String> {
    let text = text.trim_end().to_string();
    if text.is_empty() {
        return Err("没有可贴出的文字".into());
    }
    let id = state.pin_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let label = format!("pin-{id}");
    state.pins.lock().unwrap().insert(label.clone(), text);

    let url = tauri::WebviewUrl::App(format!("pin.html?label={label}").into());
    let w = tauri::WebviewWindowBuilder::new(&app, &label, url)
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
        .focused(true)
        .on_page_load(|_wv, payload| {
            log::log(format!(
                "pin page load: {:?} {}",
                payload.event(),
                payload.url()
            ));
        })
        .build()
        .map_err(|e| {
            state.pins.lock().unwrap().remove(&label);
            format!("创建贴纸窗口失败：{e}")
        })?;

    // Place the card near the selection cursor, clamped to the work area.
    let cx = state.shared.cursor_x.load(Ordering::SeqCst);
    let cy = state.shared.cursor_y.load(Ordering::SeqCst);
    let scale = w.scale_factor().unwrap_or(1.0);
    let ww = (320.0 * scale).round() as i32;
    let wh = (240.0 * scale).round() as i32;
    let work = win::work_area_for_point(cx, cy);
    let gap = (16.0 * scale).round() as i32;
    let x = (cx + gap).clamp(work.left, (work.right - ww).max(work.left));
    let y = (cy + gap).clamp(work.top, (work.bottom - wh).max(work.top));
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    log::log(format!("pin created {label} at ({x},{y})"));
    Ok(())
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

#[tauri::command]
async fn close_pin(app: AppHandle, state: State<'_, AppState>, label: String) -> Result<(), String> {
    if !label.starts_with("pin-") {
        return Ok(());
    }
    state.pins.lock().unwrap().remove(&label);
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.close();
    }
    Ok(())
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

/// Open (or lazily create) the settings window.
fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        log::log("settings window focused");
        return;
    }
    match tauri::WebviewWindowBuilder::new(
        app,
        "settings",
        tauri::WebviewUrl::App("settings.html".into()),
    )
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

#[tauri::command]
fn show_settings(app: AppHandle) {
    open_settings(&app);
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

            let shared = Arc::new(Shared::new(hwnd));
            let auto_check_update = cfg.auto_check_update;
            let cfg_for_history = cfg.clone();
            app.manage(AppState {
                config: Mutex::new(cfg),
                shared: shared.clone(),
                pins: Mutex::new(HashMap::new()),
                pin_seq: AtomicU64::new(0),
                // Start with an unset dir so the first sync() loads the existing
                // history.json instead of overwriting it with an empty list.
                history: Mutex::new(history::HistoryStore::new(std::path::PathBuf::new())),
            });
            app.manage(update::UpdateState::default());
            let _ = history::sync(&handle, &cfg_for_history);

            // Tray icon + menu
            let history_item = MenuItem::with_id(app, "history", "历史记录…", true, None::<&str>)?;
            let settings_item = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 PopDock", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&history_item, &settings_item, &sep, &quit_item])?;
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
            }
            if label.starts_with("pin-") && matches!(event, WindowEvent::Destroyed) {
                let st = window.state::<AppState>();
                st.pins.lock().unwrap().remove(label);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            debug_log,
            position_bar,
            hide_bar,
            copy_text,
            send_combo,
            paste_text,
            open_url,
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
            close_pin,
            resize_pin,
            start_pin_drag,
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

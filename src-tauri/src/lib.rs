mod config;
mod hook;
mod log;
mod win;

use config::Config;
use hook::Shared;
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

pub struct AppState {
    pub config: Mutex<Config>,
    pub shared: Arc<Shared>,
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
    *state.config.lock().unwrap() = config;
    let _ = app.emit("config-changed", ());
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

    // The webview wrap has transparent margins: 18px left/right, 16px on the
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
            app.manage(AppState {
                config: Mutex::new(cfg),
                shared: shared.clone(),
            });

            // Tray icon + menu
            let settings_item = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 PopDock", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&settings_item, &sep, &quit_item])?;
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

            let open_settings_on_start = std::env::args().any(|a| a == "--settings");
            hook::start(handle.clone(), shared);
            SETUP_DONE.store(true, Ordering::SeqCst);
            log::log("setup complete");
            if open_settings_on_start {
                open_settings(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Closing the settings window hides it; the app lives in the tray.
                if window.label() == "settings" {
                    api.prevent_close();
                    let _ = window.hide();
                }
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
            show_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running PopDock");
}

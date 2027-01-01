//! Global low-level mouse/keyboard hooks, hotkey and selection detection worker.

use crate::log;
use crate::win;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// State shared between the hook worker, the window commands and the tray.
pub struct Shared {
    pub hwnd: win::HWND,
    /// Physical-pixel rectangle of the bar window: (x, y, w, h).
    rect: Mutex<(i32, i32, i32, i32)>,
    pub visible: AtomicBool,
    pub cursor_x: AtomicI32,
    pub cursor_y: AtomicI32,
}

impl Shared {
    pub fn new(hwnd: win::HWND) -> Self {
        Self {
            hwnd,
            rect: Mutex::new((0, 0, 0, 0)),
            visible: AtomicBool::new(false),
            cursor_x: AtomicI32::new(0),
            cursor_y: AtomicI32::new(0),
        }
    }

    pub fn set_rect(&self, x: i32, y: i32, w: i32, h: i32) {
        *self.rect.lock().unwrap() = (x, y, w, h);
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (rx, ry, rw, rh) = *self.rect.lock().unwrap();
        rw > 0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh
    }

    pub fn hide(&self) {
        // Hiding the bar for any reason (Esc, outside click, focus loss,
        // new selection) also stops an AI generation still streaming into it.
        crate::cancel_active_ai(None);
        KB_NAV.store(false, Ordering::SeqCst);
        if self.visible.swap(false, Ordering::SeqCst) {
            win::hide_window(self.hwnd);
            log::log("bar hidden");
        }
    }
}

/// True while the bar was opened by the global hotkey and should consume
/// arrow keys / Enter / Esc for keyboard navigation.
static KB_NAV: AtomicBool = AtomicBool::new(false);

pub fn set_kb_nav(on: bool) {
    KB_NAV.store(on, Ordering::SeqCst);
}

enum HookMsg {
    Down(i32, i32),
    Up(i32, i32),
    Hotkey(u32),
    NavKey(u32),
    Paste,
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const HOTKEY_ID: i32 = 0x5044;
const WM_HOTKEY: u32 = 0x0312;
const WM_APP_REREGISTER: u32 = 0x8001;

static TX: OnceLock<mpsc::Sender<HookMsg>> = OnceLock::new();
static HOTKEY_THREAD: AtomicU32 = AtomicU32::new(0);
static HOTKEY_VK: AtomicU32 = AtomicU32::new(0);

/// Parse hotkey names such as "Ctrl+Alt+Q" / "Ctrl+Shift+Space".
/// `None` means the hotkey is disabled ("off" or unrecognised).
pub fn parse_hotkey(name: &str) -> Option<(u32, u32)> {
    let t = name.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("off") {
        return None;
    }
    let mut mods = 0u32;
    let mut vk: Option<u32> = None;
    for part in t.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "space" => vk = Some(win::VK_SPACE as u32),
            s if s.chars().count() == 1 => {
                let c = s.chars().next().unwrap().to_ascii_uppercase();
                if c.is_ascii_alphanumeric() {
                    vk = Some(c as u32);
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let vk = vk?;
    if mods == 0 {
        return None;
    }
    Some((mods | MOD_NOREPEAT, vk))
}

/// Ask the hook thread to re-register the global hotkey after a config change.
pub fn reregister_hotkey() {
    let tid = HOTKEY_THREAD.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            win::PostThreadMessageW(tid, WM_APP_REREGISTER, 0, 0);
        }
    }
}

fn apply_hotkey(app: &AppHandle) {
    unsafe {
        win::UnregisterHotKey(0, HOTKEY_ID);
    }
    let name = app
        .state::<crate::AppState>()
        .config
        .lock()
        .unwrap()
        .hotkey
        .clone();
    match parse_hotkey(&name) {
        Some((mods, vk)) => {
            let ok = unsafe { win::RegisterHotKey(0, HOTKEY_ID, mods, vk) };
            if ok != 0 {
                HOTKEY_VK.store(vk, Ordering::SeqCst);
                log::log(format!("hotkey registered: {name}"));
            } else {
                HOTKEY_VK.store(0, Ordering::SeqCst);
                log::log(format!(
                    "hotkey registration FAILED: {name} (error={})",
                    unsafe { win::GetLastError() }
                ));
            }
        }
        None => {
            HOTKEY_VK.store(0, Ordering::SeqCst);
            log::log("hotkey disabled");
        }
    }
}

unsafe extern "system" fn mouse_proc(
    code: i32,
    wparam: win::WPARAM,
    lparam: win::LPARAM,
) -> win::LRESULT {
    if code >= 0 && lparam != 0 {
        let info = &*(lparam as *const win::MSLLHOOKSTRUCT);
        let msg = match wparam as u32 {
            win::WM_LBUTTONDOWN => Some(HookMsg::Down(info.pt.x, info.pt.y)),
            win::WM_LBUTTONUP => Some(HookMsg::Up(info.pt.x, info.pt.y)),
            _ => None,
        };
        if let (Some(m), Some(tx)) = (msg, TX.get()) {
            let _ = tx.send(m);
        }
    }
    win::CallNextHookEx(0, code, wparam, lparam)
}

/// Ctrl+V / Ctrl+Shift+V / Shift+Insert — any of these means the clipboard
/// text is being pasted somewhere.
fn is_paste_gesture(vk: u32) -> bool {
    let ctrl = (unsafe { win::GetAsyncKeyState(win::VK_CONTROL as i32) } as u16) & 0x8000 != 0;
    let shift = (unsafe { win::GetAsyncKeyState(win::VK_SHIFT as i32) } as u16) & 0x8000 != 0;
    (vk == win::VK_V as u32 && ctrl) || (vk == 0x2D && shift)
}

unsafe extern "system" fn keyboard_proc(
    code: i32,
    wparam: win::WPARAM,
    lparam: win::LPARAM,
) -> win::LRESULT {
    if code >= 0 && lparam != 0 {
        let info = &*(lparam as *const win::KBDLLHOOKSTRUCT);
        let vk = info.vkCode;
        let w = wparam as u32;
        let is_down = w == win::WM_KEYDOWN || w == win::WM_SYSKEYDOWN;
        let is_up = w == win::WM_KEYUP || w == win::WM_SYSKEYUP;

        // Report paste gestures so the "pending clipboard" chip can clear itself.
        if is_down && is_paste_gesture(vk) {
            if let Some(tx) = TX.get() {
                let _ = tx.send(HookMsg::Paste);
            }
        }

        if KB_NAV.load(Ordering::SeqCst) {
            // Left / Right / Up / Down / Enter / Esc
            let handled = matches!(vk, 0x25 | 0x27 | 0x26 | 0x28 | 0x0D | 0x1B);
            if is_down {
                if handled {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(HookMsg::NavKey(vk));
                    }
                    return 1;
                }
                // Any other key leaves keyboard navigation mode and is passed through.
                KB_NAV.store(false, Ordering::SeqCst);
            } else if is_up && handled {
                return 1;
            }
        }
    }
    win::CallNextHookEx(0, code, wparam, lparam)
}

/// Install the low-level hooks + hotkey on their own thread and spawn the worker.
pub fn start(app: AppHandle, shared: Arc<Shared>) {
    let (tx, rx) = mpsc::channel::<HookMsg>();
    let _ = TX.set(tx);

    let worker_app = app.clone();
    let worker_shared = shared.clone();
    let _ = std::thread::Builder::new()
        .name("popdock-worker".into())
        .spawn(move || worker(worker_app, worker_shared, rx));

    let hook_app = app.clone();
    let _ = std::thread::Builder::new()
        .name("popdock-hooks".into())
        .spawn(move || unsafe {
            let tid = win::GetCurrentThreadId();
            HOTKEY_THREAD.store(tid, Ordering::SeqCst);
            let hmod = win::GetModuleHandleW(std::ptr::null());

            let mhook = win::SetWindowsHookExW(win::WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
            if mhook == 0 {
                log::log(format!(
                    "FATAL: mouse SetWindowsHookExW failed, GetLastError={}",
                    win::GetLastError()
                ));
            } else {
                log::log(format!("mouse hook installed: hhook=0x{mhook:X} hmod=0x{hmod:X}"));
            }

            let khook = win::SetWindowsHookExW(win::WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);
            if khook == 0 {
                log::log(format!(
                    "keyboard SetWindowsHookExW failed, GetLastError={}",
                    win::GetLastError()
                ));
            } else {
                log::log(format!("keyboard hook installed: hhook=0x{khook:X}"));
            }

            apply_hotkey(&hook_app);

            let mut msg = std::mem::zeroed::<win::MSG>();
            loop {
                let r = win::GetMessageW(&mut msg, 0, 0, 0);
                if r <= 0 {
                    log::log(format!("hook message loop ended: GetMessage={r}"));
                    break;
                }
                match msg.message {
                    WM_HOTKEY => {
                        let vk = HOTKEY_VK.load(Ordering::SeqCst);
                        if let Some(tx) = TX.get() {
                            let _ = tx.send(HookMsg::Hotkey(vk));
                        }
                        continue;
                    }
                    WM_APP_REREGISTER => {
                        apply_hotkey(&hook_app);
                        continue;
                    }
                    _ => {}
                }
                win::TranslateMessage(&msg);
                win::DispatchMessageW(&msg);
            }
            if mhook != 0 {
                win::UnhookWindowsHookEx(mhook);
            }
            if khook != 0 {
                win::UnhookWindowsHookEx(khook);
            }
        });
}

/// Wait until the hotkey modifiers and main key are physically released, so
/// the simulated Ctrl+C is not polluted by still-held keys (e.g. Ctrl+Q).
fn wait_keys_released(main_vk: u32) {
    let keys = [
        win::VK_CONTROL as i32,
        win::VK_MENU as i32,
        win::VK_SHIFT as i32,
        main_vk as i32,
    ];
    let start = Instant::now();
    loop {
        let any_down = keys.iter().any(|&vk| {
            let s = unsafe { win::GetAsyncKeyState(vk) } as u16;
            s & 0x8000 != 0
        });
        if !any_down || start.elapsed() > Duration::from_millis(900) {
            break;
        }
        unsafe { win::Sleep(10) };
    }
    unsafe { win::Sleep(20) };
}

/// Returns a short reason when the current foreground window should suppress
/// selection triggers (excluded app or fullscreen with auto-pause enabled).
fn skip_reason(cfg: &crate::config::Config) -> Option<String> {
    if !cfg.excluded_apps.is_empty() {
        if let Some(proc_name) = win::foreground_process_name() {
            let pn = win::normalize_app_name(&proc_name);
            let excluded = cfg
                .excluded_apps
                .iter()
                .any(|e| win::normalize_app_name(e) == pn);
            if excluded {
                return Some(format!("{proc_name} is in excluded_apps"));
            }
        }
    }
    if cfg.pause_on_fullscreen && win::foreground_is_fullscreen() {
        return Some("foreground window is fullscreen".into());
    }
    None
}

fn handle_hotkey(app: &AppHandle, shared: &Arc<Shared>, vk: u32) {
    {
        let st = app.state::<crate::AppState>();
        if st.suspended.load(Ordering::SeqCst) {
            log::log("hotkey ignored: paused");
            return;
        }
    }
    if vk != 0 {
        wait_keys_released(vk);
    }
    match win::capture_selection() {
        Some(text) => {
            let (cx, cy) = win::cursor_pos();
            shared.cursor_x.store(cx, Ordering::SeqCst);
            shared.cursor_y.store(cy, Ordering::SeqCst);
            KB_NAV.store(true, Ordering::SeqCst);
            let n = text.chars().count();
            log::log(format!(
                "hotkey captured {n} chars, emitting selection (keyboard mode)"
            ));
            if let Err(e) = app.emit_to(
                "bar",
                "selection",
                crate::SelectionPayload {
                    text,
                    keyboard: true,
                },
            ) {
                log::log(format!("emit_to failed: {e}"));
                KB_NAV.store(false, Ordering::SeqCst);
            }
        }
        None => {
            KB_NAV.store(false, Ordering::SeqCst);
            log::log("hotkey: capture returned None");
            shared.hide();
        }
    }
}

fn worker(app: AppHandle, shared: Arc<Shared>, rx: mpsc::Receiver<HookMsg>) {
    let mut down: Option<(i32, i32, Instant)> = None;
    let mut down_in_bar = false;
    let mut last_up: Option<(i32, i32, Instant)> = None;
    let dbl_ms = unsafe { win::GetDoubleClickTime() }.max(200) as u64;
    let dbl_time = Duration::from_millis(dbl_ms);

    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        while let Ok(m) = rx.try_recv() {
            batch.push(m);
        }

        for msg in batch {
            match msg {
                HookMsg::Hotkey(vk) => {
                    handle_hotkey(&app, &shared, vk);
                }
                HookMsg::NavKey(vk) => {
                    let _ = app.emit_to("bar", "kb-nav", vk);
                }
                HookMsg::Paste => {
                    crate::on_paste_detected(&app);
                }
                HookMsg::Down(x, y) => {
                    let visible = shared.visible.load(Ordering::SeqCst);
                    down_in_bar = visible && shared.contains(x, y);
                    if visible && !down_in_bar {
                        // Click outside the bar dismisses it.
                        shared.hide();
                    }
                    down = Some((x, y, Instant::now()));
                }
                HookMsg::Up(x, y) => {
                    let now = Instant::now();
                    let Some((dx, dy, t0)) = down.take() else {
                        continue;
                    };
                    let was_in_bar = down_in_bar;
                    down_in_bar = false;
                    if was_in_bar {
                        last_up = None;
                        continue;
                    }
                    // Clicks and drags inside PopDock's own windows (settings, etc.)
                    // must never trigger a selection capture.
                    if win::is_own_window_at(x, y) {
                        last_up = None;
                        continue;
                    }

                    let moved = (x - dx).abs() > 5 || (y - dy).abs() > 5;
                    let dragged = moved && now.duration_since(t0) < Duration::from_secs(5);
                    let double_click = match last_up {
                        Some((lx, ly, lt)) => {
                            now.duration_since(lt) <= dbl_time
                                && (x - lx).abs() <= 4
                                && (y - ly).abs() <= 4
                        }
                        None => false,
                    };
                    last_up = Some((x, y, now));

                    let suspended = app
                        .state::<crate::AppState>()
                        .suspended
                        .load(Ordering::SeqCst);
                    let cfg = {
                        app.state::<crate::AppState>()
                            .config
                            .lock()
                            .unwrap()
                            .clone()
                    };
                    if suspended {
                        continue;
                    }
                    let trigger = (dragged && cfg.trigger_on_drag)
                        || (double_click && !dragged && cfg.trigger_on_double_click);
                    if !trigger {
                        continue;
                    }
                    // Never show the bar in excluded apps / fullscreen windows.
                    if let Some(reason) = skip_reason(&cfg) {
                        log::log(format!("skip: {reason}"));
                        shared.hide();
                        continue;
                    }
                    log::log(format!(
                        "trigger: dragged={dragged} double={double_click} at ({x},{y})"
                    ));

                    if cfg.trigger_delay_ms > 0 {
                        std::thread::sleep(Duration::from_millis(cfg.trigger_delay_ms));
                    }

                    match win::capture_selection() {
                        Some(text) => {
                            shared.cursor_x.store(x, Ordering::SeqCst);
                            shared.cursor_y.store(y, Ordering::SeqCst);
                            KB_NAV.store(false, Ordering::SeqCst);
                            let n = text.chars().count();
                            log::log(format!("captured {n} chars, emitting selection to bar"));
                            if let Err(e) = app.emit_to(
                                "bar",
                                "selection",
                                crate::SelectionPayload {
                                    text,
                                    keyboard: false,
                                },
                            ) {
                                log::log(format!("emit_to failed: {e}"));
                            }
                        }
                        None => {
                            log::log("capture returned None (no text / Ctrl+C ignored)");
                            shared.hide();
                        }
                    }
                }
            }
        }
    }
}

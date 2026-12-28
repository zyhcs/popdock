//! Global low-level mouse hook + selection detection worker.

use crate::win;
use crate::log;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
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
        if self.visible.swap(false, Ordering::SeqCst) {
            win::hide_window(self.hwnd);
            log::log("bar hidden");
        }
    }
}

enum HookMsg {
    Down(i32, i32),
    Up(i32, i32),
}

static TX: OnceLock<mpsc::Sender<HookMsg>> = OnceLock::new();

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

/// Install the low-level mouse hook on its own thread and spawn the worker.
pub fn start(app: AppHandle, shared: Arc<Shared>) {
    let (tx, rx) = mpsc::channel::<HookMsg>();
    let _ = TX.set(tx);

    let worker_shared = shared.clone();
    let _ = std::thread::Builder::new()
        .name("popdock-worker".into())
        .spawn(move || worker(app, worker_shared, rx));

    let _ = std::thread::Builder::new()
        .name("popdock-mouse-hook".into())
        .spawn(|| unsafe {
            let hmod = win::GetModuleHandleW(std::ptr::null());
            let hook = win::SetWindowsHookExW(win::WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
            if hook == 0 {
                log::log(format!(
                    "FATAL: SetWindowsHookExW failed, GetLastError={}",
                    win::GetLastError()
                ));
                return;
            }
            log::log(format!("mouse hook installed: hhook=0x{hook:X} hmod=0x{hmod:X}"));
            let mut msg = std::mem::zeroed::<win::MSG>();
            loop {
                let r = win::GetMessageW(&mut msg, 0, 0, 0);
                if r <= 0 {
                    log::log(format!("hook message loop ended: GetMessage={r}"));
                    break;
                }
                win::TranslateMessage(&msg);
                win::DispatchMessageW(&msg);
            }
            win::UnhookWindowsHookEx(hook);
        });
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

                    let cfg = {
                        app.state::<crate::AppState>()
                            .config
                            .lock()
                            .unwrap()
                            .clone()
                    };
                    let trigger = (dragged && cfg.trigger_on_drag)
                        || (double_click && !dragged && cfg.trigger_on_double_click);
                    if !trigger {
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
                            let n = text.chars().count();
                            log::log(format!("captured {n} chars, emitting selection to bar"));
                            if let Err(e) =
                                app.emit_to("bar", "selection", crate::SelectionPayload { text })
                            {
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

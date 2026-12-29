//! Minimal Win32 bindings (x86_64) and helpers used by PopDock.
//!
//! Hand-written instead of pulling in the full `windows` crate: we only need a
//! dozen user32/kernel32 calls, which keeps compile time and binary size tiny.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::time::{Duration, Instant};

pub type HWND = isize;
pub type HHOOK = isize;
pub type HINSTANCE = isize;
pub type HMODULE = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouseData: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

pub type HOOKPROC = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowsHookExW(
        idhook: i32,
        lpfn: Option<HOOKPROC>,
        hmod: HINSTANCE,
        dwthreadid: u32,
    ) -> HHOOK;
    pub fn UnhookWindowsHookEx(hhk: HHOOK) -> i32;
    pub fn CallNextHookEx(hhk: HHOOK, ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn GetDoubleClickTime() -> u32;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, new: isize) -> isize;
    pub fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    pub fn MonitorFromPoint(pt: POINT, flags: u32) -> isize;
    pub fn GetMonitorInfoW(hmon: isize, lpmi: *mut MONITORINFO) -> i32;
    pub fn GetClipboardSequenceNumber() -> u32;
    pub fn WindowFromPoint(pt: POINT) -> HWND;
    pub fn GetAncestor(hwnd: HWND, flags: u32) -> HWND;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn GetForegroundWindow() -> HWND;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HMODULE;
    pub fn Sleep(ms: u32);
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcessId() -> u32;
}

pub const WH_MOUSE_LL: i32 = 14;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;

pub const GWL_EXSTYLE: i32 = -20;
pub const WS_EX_NOACTIVATE: isize = 0x0800_0000;
pub const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
pub const WS_EX_TOPMOST: isize = 0x0000_0008;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const HWND_TOPMOST: HWND = -1;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_NOOWNERZORDER: u32 = 0x0200;

pub const KEYEVENTF_KEYUP: u32 = 0x0002;
pub const VK_CONTROL: u8 = 0x11;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

pub const VK_A: u8 = 0x41;
pub const VK_C: u8 = 0x43;
pub const VK_V: u8 = 0x56;
pub const VK_X: u8 = 0x58;

/// Make the bar window non-activating, out of the taskbar/Alt-Tab and topmost.
pub fn make_bar_window(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        );
    }
}

/// Current extended window style of a window.
pub fn ex_style(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}

/// Show the bar at a physical-pixel rectangle without stealing focus.
pub fn show_bar(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) -> i32 {
    unsafe {
        let ok = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        );
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        ok
    }
}

pub fn hide_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// True if the top-level window at a screen point belongs to this process
/// (e.g. the PopDock settings window or the bar itself). WebView2 hosts its
/// content in child windows owned by msedgewebview2.exe, so walk up to the
/// root window before comparing process ids.
pub fn is_own_window_at(x: i32, y: i32) -> bool {
    const GA_ROOT: u32 = 2;
    unsafe {
        let child = WindowFromPoint(POINT { x, y });
        if child == 0 {
            return false;
        }
        let root = GetAncestor(child, GA_ROOT);
        let hwnd = if root != 0 { root } else { child };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid != 0 && pid == GetCurrentProcessId()
    }
}

/// Work area (excluding taskbar) of the monitor nearest to a screen point.
pub fn work_area_for_point(x: i32, y: i32) -> RECT {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

/// Simulate Ctrl + <vk> in the current foreground window.
pub fn send_ctrl(vk: u8) {
    unsafe {
        keybd_event(VK_CONTROL, 0, 0, 0);
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_CONTROL, 0, KEYEVENTF_KEYUP, 0);
    }
}

/// Copy the current selection by sending Ctrl+C, reading the clipboard and
/// restoring the previous clipboard text so we stay unobtrusive.
pub fn capture_selection() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let backup_text = cb.get_text().ok();

    let seq_before = unsafe { GetClipboardSequenceNumber() };
    send_ctrl(VK_C);

    // Wait until the target app updates the clipboard (or time out).
    let start = Instant::now();
    let mut changed = false;
    while start.elapsed() < Duration::from_millis(220) {
        if unsafe { GetClipboardSequenceNumber() } != seq_before {
            changed = true;
            break;
        }
        unsafe { Sleep(4) };
    }
    if !changed {
        return None;
    }

    // Give the clipboard owner a moment to finish writing, then read the text.
    let mut text: Option<String> = None;
    for _ in 0..10 {
        unsafe { Sleep(8) };
        if let Ok(t) = cb.get_text() {
            text = Some(t);
            break;
        }
    }
    let text = text?;

    // Restore the user's previous clipboard text (if there was any and it differs).
    if backup_text.as_deref() != Some(text.as_str()) {
        if let Some(prev) = backup_text {
            let _ = cb.set_text(prev);
        }
    }

    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}
